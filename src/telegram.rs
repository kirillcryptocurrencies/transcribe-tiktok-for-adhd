//! Single-user Telegram long polling. No webhook, no public registration, and
//! no outbound requests until explicitly started with the two required env vars.
//! API reference: https://core.telegram.org/bots/api
use anyhow::{anyhow, bail, ensure, Result};
use reqwest::blocking::{multipart, Client, RequestBuilder};
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::{hash_map::RandomState, VecDeque};
use std::fmt;
use std::hash::BuildHasher;
use std::io::Read;
use std::path::Path;
use std::thread::sleep;
use std::time::{Duration, Instant};

const TEXT_LIMIT: usize = 3900; // UTF-16 units, deliberately below Telegram's limit.
const CAPTION_LIMIT: usize = 1000;
const RESPONSE_BYTES: u64 = 1 << 20;
const MAX_DOCUMENT_BYTES: usize = 8 * 1024 * 1024;
const MAX_PHOTO_BYTES: u64 = 9_000_000;
const HELP: &str = "Пришли одну ссылку на TikTok до 30 минут или на фотокарусель. По умолчанию пришлю TXT на языке оригинала. Перевод, выжимку, разбор кадров и полный разбор можно запросить отдельно кнопкой.";
const ACK: &str = "Ссылка принята. Готовлю текст на языке оригинала.";
const JOB_ERROR: &str = "Не удалось получить или обработать этот TikTok. Проверь доступность ссылки и длительность до 30 минут. Если ролик подходит, проверь локальные инструменты через doctor.";
const PARTIAL_ERROR: &str = "Оригинал уже отправлен. Дополнительную обработку не удалось завершить.";
const STALE: &str = "Это меню устарело. Пришли ссылку ещё раз.";
const INVALID: &str = "Эта кнопка недоступна.";
const JOB_TTL: Duration = Duration::from_secs(60 * 60);
const MAX_JOBS: usize = 20;

/// The sole automatic action is Original; all others require a validated click.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action { Original, Translate, Summary, Visual, Full }

const OPTIONS: [(Action, &str, &str); 4] = [
    (Action::Translate, "ru", "Перевод на русский"),
    (Action::Summary, "sum", "Краткая выжимка"),
    (Action::Visual, "vis", "Кадры и визуальный разбор"),
    (Action::Full, "all", "Полный разбор"),
];

struct Job {
    id: u64,
    owner: i64,
    url: String,
    inserted: Instant,
}

// No local source media or transcript stored here. IDs are per-process and
// opaque, not encodings of profile names, links or user IDs. Authorization is
// independent of the ID. Old menus safely expire on eviction or restart.
#[derive(Default)]
struct Jobs {
    list: VecDeque<Job>,
    seq: u64,
    salt: RandomState,
}
impl Jobs {
    fn prune(&mut self, now: Instant) {
        while self.list.front().is_some_and(|j| now.saturating_duration_since(j.inserted) >= JOB_TTL) {
            self.list.pop_front();
        }
    }

    fn add(&mut self, owner: i64, url: &str, now: Instant) -> u64 {
        self.prune(now);
        if self.list.len() >= MAX_JOBS { self.list.pop_front(); }
        let id = loop {
            self.seq = self.seq.wrapping_add(1);
            let id = self.salt.hash_one(self.seq);
            if !self.list.iter().any(|j| j.id == id) { break id; }
        };
        self.list.push_back(Job { id, owner, url: url.to_owned(), inserted: now });
        id
    }

    fn get(&mut self, owner: i64, id: u64, now: Instant) -> Option<&str> {
        self.prune(now);
        self.list.iter().find(|j| j.id == id && j.owner == owner).map(|j| j.url.as_str())
    }
}

fn button_data(id: u64, code: &str) -> String { format!("tt:{id:016x}:{code}") }
fn parse_button(data: &str) -> Option<(u64, Action)> {
    let (id, code) = data.strip_prefix("tt:")?.split_once(':')?;
    if id.len() != 16 || !id.bytes().all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c)) {
        return None;
    }
    let id = u64::from_str_radix(id, 16).ok()?;
    OPTIONS.iter().find(|(_, key, _)| *key == code).map(|(action, _, _)| (id, *action))
}

#[derive(Deserialize)]
struct Message {
    from: Option<User>,
    chat: Chat,
    text: Option<String>,
}
#[derive(Deserialize)]
struct User {
    id: i64,
    is_bot: bool,
}
#[derive(Deserialize)]
struct Chat {
    id: i64,
    #[serde(rename = "type")]
    kind: String,
}
#[derive(Deserialize)]
struct Update {
    update_id: i64,
    message: Option<Message>,
    callback_query: Option<Callback>,
}

#[derive(Deserialize)]
struct Callback {
    id: String,
    from: User,
    message: Option<Message>,
    data: Option<String>,
}

impl Callback {
    fn authorized(&self, user: i64) -> bool {
        !self.from.is_bot && self.from.id == user
            && self.message.as_ref().is_some_and(|m| m.chat.kind == "private" && m.chat.id == user)
    }
}

impl Message {
    fn authorized(&self, user: i64) -> bool {
        self.chat.kind == "private"
            && self.chat.id == user
            && self.from.as_ref().is_some_and(|u| u.id == user && !u.is_bot)
    }
}

// Request errors from reqwest often contain the full URL; Telegram puts the
// token in that URL. Never return the raw error, response body or credentials.
#[derive(Debug)]
enum ApiError {
    Transport,
    InvalidResponse,
    Http(u16, Option<u64>),
}
impl fmt::Display for ApiError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Transport => write!(f, "Telegram API connection failed"),
            Self::InvalidResponse => write!(f, "Invalid Telegram API response"),
            Self::Http(code, _) => write!(f, "Telegram API returned status {code}"),
        }
    }
}
impl std::error::Error for ApiError {}

struct Api {
    client: Client,
    base: String, // Secret: deliberately not Debug or Display.
}
impl Api {
    fn from_env() -> Result<(Self, i64)> {
        let user: i64 = std::env::var("TELEGRAM_ALLOWED_USER_ID")
            .ok().and_then(|v| v.parse().ok()).filter(|id| *id > 0)
            .ok_or_else(|| anyhow!("Set TELEGRAM_ALLOWED_USER_ID to one positive Telegram user ID"))?;
        let token = std::env::var("TELEGRAM_BOT_TOKEN")
            .map_err(|_| anyhow!("Set TELEGRAM_BOT_TOKEN to start bot mode"))?;
        ensure!(valid_token(&token), "Invalid TELEGRAM_BOT_TOKEN format");
        let client = Client::builder()
            .connect_timeout(Duration::from_secs(10))
            .timeout(Duration::from_secs(60))
            .redirect(reqwest::redirect::Policy::none())
            .build().map_err(|_| anyhow!("Could not initialize Telegram HTTPS client"))?;
        Ok((Self { client, base: format!("https://api.telegram.org/bot{token}") }, user))
    }

    fn post(&self, method: &'static str) -> RequestBuilder {
        self.client.post(format!("{}/{method}", self.base))
    }

    fn execute(&self, req: RequestBuilder) -> std::result::Result<Value, ApiError> {
        let resp = req.send().map_err(|_| ApiError::Transport)?;
        let status = resp.status().as_u16();
        let mut bytes = Vec::new();
        resp.take(RESPONSE_BYTES + 1).read_to_end(&mut bytes).map_err(|_| ApiError::Transport)?;
        if bytes.len() as u64 > RESPONSE_BYTES {
            return Err(ApiError::InvalidResponse);
        }
        let parsed = serde_json::from_slice::<Value>(&bytes).ok();
        if !(200..300).contains(&status) {
            let after = parsed.as_ref().and_then(|v| v.pointer("/parameters/retry_after"))
                .and_then(Value::as_u64);
            return Err(ApiError::Http(status, after));
        }
        let json = parsed.ok_or(ApiError::InvalidResponse)?;
        if json.get("ok").and_then(Value::as_bool) != Some(true) {
            let code = json.get("error_code").and_then(Value::as_u64)
                .and_then(|n| u16::try_from(n).ok()).ok_or(ApiError::InvalidResponse)?;
            let after = json.pointer("/parameters/retry_after").and_then(Value::as_u64);
            return Err(ApiError::Http(code, after));
        }
        json.get("result").cloned().ok_or(ApiError::InvalidResponse)
    }

    fn send<F>(&self, build: F) -> Result<()>
    where F: Fn() -> RequestBuilder {
        // Retry only explicit rate-limit rejections. Never replay a send after
        // a timeout or 5xx: the message may already be visible in chat.
        for attempt in 0..3 {
            match self.execute(build()) {
                Ok(_) => return Ok(()),
                Err(ApiError::Http(429, Some(n))) if attempt < 2 && n <= 120 =>
                    sleep(Duration::from_secs(n.max(1))),
                Err(e) => return Err(e.into()),
            }
        }
        unreachable!()
    }

    fn poll(&self, offset: Option<i64>) -> Result<Vec<Update>> {
        let mut data = json!({"limit": 1, "timeout": 25, "allowed_updates": ["message", "callback_query"]});
        if let Some(id) = offset { data["offset"] = json!(id); }
        for attempt in 0..6 {
            match self.execute(self.post("getUpdates").json(&data)) {
                Ok(v) => return serde_json::from_value(v).map_err(|_| ApiError::InvalidResponse.into()),
                Err(e) => {
                    let delay = match &e {
                        ApiError::Transport | ApiError::Http(500..=599, _) => 1u64 << attempt,
                        ApiError::Http(429, Some(n)) if *n <= 120 => (*n).max(1),
                        _ => return Err(e.into()),
                    };
                    if attempt == 5 { return Err(e.into()); }
                    sleep(Duration::from_secs(delay));
                }
            }
        }
        unreachable!()
    }

    fn message(&self, chat: i64, text: &str) -> Result<()> {
        self.send(|| self.post("sendMessage").json(&json!({
            "chat_id": chat, "text": text, "link_preview_options": {"is_disabled": true}
        })))
    }

    fn menu(&self, chat: i64, job: u64) -> Result<()> {
        let buttons: Vec<_> = OPTIONS.iter().map(|(_, code, label)| {
            json!({"text": label, "callback_data": button_data(job, code)})
        }).collect();
        self.send(|| self.post("sendMessage").json(&json!({
            "chat_id": chat, "text": "Если нужно, выбери дополнение. Кнопки действуют до часа.",
            "reply_markup": {"inline_keyboard": [&buttons[..2], &buttons[2..]]}
        })))
    }

    fn answer_button(&self, id: &str, text: &str) -> Result<()> {
        match self.send(|| self.post("answerCallbackQuery").json(&json!({
            "callback_query_id": id, "text": text
        }))) {
            // Callback acknowledgments expire quickly, especially while a long
            // job monopolizes the single worker. This isn't a polling failure.
            Err(e) if matches!(e.downcast_ref::<ApiError>(), Some(ApiError::Http(400, _))) => Ok(()),
            other => other,
        }
    }

    fn file(&self, chat: i64, text: &str, name: &'static str, caption: &'static str) -> Result<()> {
        ensure!(text.len() <= MAX_DOCUMENT_BYTES, "Document exceeded the local output limit");
        self.send(|| {
            let part = multipart::Part::bytes(text.as_bytes().to_owned()).file_name(name);
            self.post("sendDocument").multipart(multipart::Form::new()
                .text("chat_id", chat.to_string()).text("caption", caption).part("document", part))
        })
    }
}

fn valid_token(s: &str) -> bool {
    let Some((id, secret)) = s.split_once(':') else { return false };
    s.len() <= 256 && !id.is_empty() && id.bytes().all(|c| c.is_ascii_digit())
        && !secret.is_empty()
        && secret.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_' || c == b'-')
}

// Split at a line or word boundary where possible. Using UTF-16 units is
// conservative for astral-plane characters and never splits a Unicode scalar.
fn chunks(mut s: &str, max: usize) -> Vec<&str> {
    let mut out = Vec::new();
    debug_assert!(max >= 2);
    while !s.is_empty() {
        let mut units = 0;
        let mut end = 0;
        let mut line = 0;
        let mut space = 0;
        for (i, c) in s.char_indices() {
            if units + c.len_utf16() > max { break; }
            units += c.len_utf16();
            end = i + c.len_utf8();
            if units >= max / 2 {
                if c == '\n' { line = end; }
                if c.is_whitespace() { space = end; }
            }
        }
        let cut = if end == s.len() { end } else if line > 0 { line }
            else if space > 0 { space } else { end };
        out.push(&s[..cut]);
        s = &s[cut..];
    }
    out
}


/// A private delivery target bound to the validated input chat. It cannot
/// change recipients. The first result must be the complete TXT transcript.
pub struct TelegramSink<'a> {
    api: &'a Api,
    chat: i64,
    action: Action,
    original_sent: bool,
    transcript_sent: bool,
}
impl TelegramSink<'_> {
    pub fn send_original(&mut self, text: &str) -> Result<()> {
        ensure!(self.action == Action::Original && !self.original_sent, "Original transcript was already sent");
        let text = if text.trim().is_empty() { "Речь не обнаружена." } else { text };
        self.api.file(self.chat, text, "transcript_original.txt", "Оригинальный транскрипт")?;
        self.original_sent = true;
        Ok(())
    }

    pub fn send_transcript(&mut self, text: &str) -> Result<()> {
        ensure!(self.original_sent && matches!(self.action, Action::Translate | Action::Full), "Translation not requested");
        ensure!(!self.transcript_sent, "Transcript was already sent");
        let text = if text.trim().is_empty() { "Речь не обнаружена." } else { text };
        self.api.file(self.chat, text, "transcript_ru.txt", "Русская версия транскрипта")?;
        self.transcript_sent = true;
        Ok(())
    }

    pub fn send_text(&mut self, text: &str) -> Result<()> {
        ensure!(self.original_sent && self.action != Action::Original, "Analysis not requested");
        ensure!(!text.trim().is_empty(), "Empty analysis");
        ensure!(text.len() <= MAX_DOCUMENT_BYTES, "Report exceeded the local output limit");
        if text.encode_utf16().count() > 3 * TEXT_LIMIT {
            return self.api.file(self.chat, text, "analysis_ru.txt", "Подробный разбор");
        }
        for part in chunks(text, TEXT_LIMIT) {
            if !part.trim().is_empty() { self.api.message(self.chat, part)?; }
        }
        Ok(())
    }

    pub fn send_photo(&mut self, path: &Path, caption: &str) -> Result<()> {
        ensure!(self.original_sent && matches!(self.action, Action::Visual | Action::Full), "Key frames not requested");
        let file = std::fs::File::open(path).map_err(|_| anyhow!("Cannot open key frame"))?;
        let mut bytes = Vec::new();
        file.take(MAX_PHOTO_BYTES + 1).read_to_end(&mut bytes)
            .map_err(|_| anyhow!("Cannot read key frame"))?;
        ensure!(!bytes.is_empty() && bytes.len() as u64 <= MAX_PHOTO_BYTES,
            "Key frame is empty or too large");
        let name = if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
            "frame.jpg"
        } else if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
            "frame.png"
        } else {
            bail!("Expected a JPEG or PNG key frame");
        };
        let short = chunks(caption, CAPTION_LIMIT).first().copied().unwrap_or("");
        self.api.send(|| {
            let part = multipart::Part::bytes(bytes.clone()).file_name(name);
            self.api.post("sendPhoto").multipart(multipart::Form::new()
                .text("chat_id", self.chat.to_string()).text("caption", short.to_owned())
                .part("photo", part))
        })
    }
}

fn handle<F>(api: &Api, user: i64, msg: &Message, jobs: &mut Jobs, handler: &mut F) -> Result<()>
where F: FnMut(&str, Action, &mut TelegramSink<'_>) -> Result<()> {
    if !msg.authorized(user) { return Ok(()); }
    let text = msg.text.as_deref().unwrap_or("").trim();
    if matches!(text, "/start" | "/help") { return api.message(user, HELP); }
    if text.len() > 4096 || crate::media::validate_tiktok_url(text).is_err() {
        return api.message(user, "Нужна одна HTTPS-ссылка на ролик или фотокарусель TikTok. Другие платформы, произвольные адреса и файлы в этом режиме не принимаются.");
    }
    api.message(user, ACK)?;
    let mut sink = TelegramSink { api, chat: user, action: Action::Original, original_sent: false, transcript_sent: false };
    match handler(text, Action::Original, &mut sink) {
        Ok(()) if sink.original_sent => {
            let id = jobs.add(user, text, Instant::now());
            api.menu(user, id)
        }
        // Never leak pipeline diagnostics containing file paths or credentials.
        _ => api.message(user, if sink.original_sent { PARTIAL_ERROR } else { JOB_ERROR }),
    }
}

fn handle_button<F>(api: &Api, user: i64, cb: &Callback, jobs: &mut Jobs, handler: &mut F) -> Result<()>
where F: FnMut(&str, Action, &mut TelegramSink<'_>) -> Result<()> {
    if cb.id.is_empty() || cb.id.len() > 256 { return Ok(()); }
    if !cb.authorized(user) { return api.answer_button(&cb.id, INVALID); }
    let Some((id, action)) = cb.data.as_deref().and_then(parse_button) else {
        return api.answer_button(&cb.id, INVALID);
    };
    let Some(url) = jobs.get(user, id, Instant::now()) else {
        return api.answer_button(&cb.id, STALE);
    };
    api.answer_button(&cb.id, "Готовлю выбранное дополнение.")?;
    let mut sink = TelegramSink { api, chat: user, action, original_sent: true, transcript_sent: false };
    if handler(url, action, &mut sink).is_err() { api.message(user, PARTIAL_ERROR)?; }
    Ok(())
}

/// Runs one job at a time; Telegram queues later updates while it processes a
/// clip. A crash before the next poll may replay the last update on restart.
pub fn run_bot<F>(mut handler: F) -> Result<()>
where F: FnMut(&str, Action, &mut TelegramSink<'_>) -> Result<()> {
    let (api, user) = Api::from_env()?;
    let mut jobs = Jobs::default();
    let mut offset = None;
    loop {
        jobs.prune(Instant::now());
        for update in api.poll(offset)? {
            offset = Some(update.update_id.checked_add(1).ok_or_else(|| anyhow!("Invalid update ID"))?);
            let result = if let Some(cb) = update.callback_query {
                handle_button(&api, user, &cb, &mut jobs, &mut handler)
            } else if let Some(msg) = update.message {
                handle(&api, user, &msg, &mut jobs, &mut handler)
            } else { Ok(()) };
            if result.is_err() { eprintln!("Telegram delivery failed; continuing polling."); }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{io::Write, net::TcpListener, sync::mpsc, thread};

    #[test]
    fn credentials_must_be_only_one_path_component() {
        assert!(valid_token("123:fake_test-token"));
        for bad in ["", "abc", ":abc", "a:abc", "1:?", "1:/path", "1:abc:evil", " 12:abc"] {
            assert!(!valid_token(bad));
        }
    }

    fn msg(user: i64, chat: i64, kind: &str, text: &str) -> Message {
        serde_json::from_value(json!({
            "from": {"id": user, "is_bot": false}, "chat": {"id": chat, "type": kind}, "text": text
        })).unwrap()
    }

    #[test]
    fn requires_exact_owner_and_private_chat() {
        let user = 123;
        assert!(msg(user, user, "private", "").authorized(user));
        assert!(!msg(987, user, "private", "").authorized(user));
        assert!(!msg(user, 987, "private", "").authorized(user));
        assert!(!msg(user, user, "group", "").authorized(user));
        let mut bot = msg(user, user, "private", "");
        bot.from.as_mut().unwrap().is_bot = true;
        assert!(!bot.authorized(user));
        bot.from = None;
        assert!(!bot.authorized(user));
    }

    #[test]
    fn splits_unicode_without_losing_text() {
        let sample = "😀ёж 🧩 ещё несколько букв\n".repeat(900);
        let parts = chunks(&sample, TEXT_LIMIT);
        assert!(parts.len() > 1);
        assert!(parts.iter().all(|p| p.encode_utf16().count() <= TEXT_LIMIT));
        assert_eq!(parts.concat(), sample);
        assert!(chunks("", 12).is_empty());
        assert_eq!(chunks("😀😀😀", 3), vec!["😀", "😀", "😀"]);
    }

    // Local disposable loopback server only: neither a real bot token nor a
    // network Telegram endpoint is ever used in these tests.
    fn mock_api(replies: Vec<(&'static str, &'static str)>)
        -> (Api, mpsc::Receiver<Vec<u8>>, thread::JoinHandle<()>)
    {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}/bot0:fixture", listener.local_addr().unwrap());
        let (tx, rx) = mpsc::channel();
        let handle = thread::spawn(move || {
            for (status, body) in replies {
                listener.set_nonblocking(true).unwrap();
                let until = std::time::Instant::now() + Duration::from_secs(8);
                let mut stream = loop {
                    match listener.accept() {
                        Ok((stream, _)) => break stream,
                        Err(e) if e.kind() == std::io::ErrorKind::WouldBlock && std::time::Instant::now() < until => sleep(Duration::from_millis(2)),
                        other => panic!("missing expected mock request: {other:?}"),
                    }
                };
                stream.set_nonblocking(false).unwrap();
                stream.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
                let mut packet = vec![];
                let mut buf = [0; 4096];
                loop {
                    let n = stream.read(&mut buf).unwrap();
                    assert_ne!(n, 0);
                    packet.extend_from_slice(&buf[..n]);
                    if let Some(i) = packet.windows(4).position(|w| w == b"\r\n\r\n") {
                        let head = String::from_utf8_lossy(&packet[..i]);
                        let length: usize = head.lines().find_map(|s| {
                            let (k, v) = s.split_once(':')?;
                            if k.eq_ignore_ascii_case("content-length") { v.trim().parse().ok() } else { None }
                        }).unwrap_or(0);
                        if packet.len() >= i + 4 + length { break; }
                    }
                }
                tx.send(packet).unwrap();
                write!(stream, "HTTP/1.1 {status}\r\nConnection: close\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}", body.len()).unwrap();
            }
        });
        (Api { base, client: Client::builder().no_proxy().timeout(Duration::from_secs(4)).build().unwrap() }, rx, handle)
    }

    #[test]
    fn private_job_sends_only_original_then_opt_in_menu() {
        let ok = ("200 OK", r#"{"ok":true,"result":{}}"#);
        let (api, calls, server) = mock_api(vec![ok; 3]);
        let url = "https://www.tiktok.com/@demo/video/1234567890123456789";
        let m = msg(42, 42, "private", url);
        let mut jobs = Jobs::default();
        let mut actions = vec![];
        handle(&api, 42, &m, &mut jobs, &mut |link, action, sink: &mut TelegramSink<'_>| {
            actions.push(action);
            assert_eq!(link, url);
            assert!(sink.send_text("premature").is_err());
            sink.send_original("00:00 Hello")?;
            assert!(sink.send_original("duplicate").is_err());
            assert!(sink.send_transcript("unrequested").is_err());
            assert!(sink.send_text("unrequested").is_err());
            assert!(sink.send_photo(Path::new("not-a-frame"), "unrequested").is_err());
            Ok(())
        }).unwrap();
        server.join().unwrap();
        assert_eq!(actions, [Action::Original]);
        let bodies: Vec<_> = calls.iter().map(|b| String::from_utf8_lossy(&b).into_owned()).collect();
        assert_eq!(bodies.len(), 3);
        assert!(bodies[0].starts_with("POST /bot0:fixture/sendMessage "));
        assert!(bodies[1].starts_with("POST /bot0:fixture/sendDocument "));
        assert!(bodies[1].contains("transcript_original.txt") && bodies[1].contains("00:00 Hello"));
        assert!(bodies[2].starts_with("POST /bot0:fixture/sendMessage "));
        let menu: Value = serde_json::from_str(bodies[2].split_once("\r\n\r\n").unwrap().1).unwrap();
        let rows = menu.pointer("/reply_markup/inline_keyboard").unwrap().as_array().unwrap();
        let buttons: Vec<_> = rows.iter().flat_map(|r| r.as_array().unwrap()).collect();
        assert_eq!(buttons.len(), 4);
        for (i, button) in buttons.iter().enumerate() {
            let data = button["callback_data"].as_str().unwrap();
            assert!(data.len() < 64 && !data.contains("demo"));
            let (id, act) = parse_button(data).unwrap();
            assert_eq!(act, OPTIONS[i].0);
            assert_eq!(jobs.get(42, id, Instant::now()), Some(url));
        }
    }

    fn callback(sender: i64, chat: i64, kind: &str, data: &str) -> Callback {
        serde_json::from_value(json!({
            "id": "test-query", "from": {"id": sender, "is_bot": false},
            "message": {"chat": {"id": chat, "type": kind}}, "data": data
        })).unwrap()
    }

    #[test]
    fn each_valid_click_dispatches_only_that_action_with_no_second_original() {
        let ok = ("200 OK", r#"{"ok":true,"result":{}}"#);
        let (api, calls, server) = mock_api(vec![ok; 8]);
        let mut jobs = Jobs::default();
        let url = "https://vt.tiktok.com/fixture";
        let id = jobs.add(42, url, Instant::now());
        let mut actions = vec![];
        for (expected, code, _) in OPTIONS {
            let cb = callback(42, 42, "private", &button_data(id, code));
            handle_button(&api, 42, &cb, &mut jobs, &mut |link, action, sink| {
                assert_eq!(link, url);
                assert_eq!(action, expected);
                actions.push(action);
                assert!(sink.send_original("duplicate").is_err());
                if action == Action::Translate { sink.send_transcript("Перевод") }
                else { sink.send_text("Дополнение") }
            }).unwrap();
        }
        server.join().unwrap();
        assert_eq!(actions, [Action::Translate, Action::Summary, Action::Visual, Action::Full]);
        let bodies: Vec<_> = calls.iter().map(|b| String::from_utf8_lossy(&b).into_owned()).collect();
        assert_eq!(bodies.len(), 8);
        for (i, body) in bodies.iter().enumerate() {
            if i % 2 == 0 { assert!(body.starts_with("POST /bot0:fixture/answerCallbackQuery ")); }
            else if i == 1 { assert!(body.contains("transcript_ru.txt")); }
            else { assert!(body.contains("Дополнение")); }
            assert!(!body.contains("transcript_original.txt"));
        }
    }

    #[test]
    fn foreign_chats_senders_expired_and_malformed_buttons_never_dispatch_jobs() {
        let ok = ("200 OK", r#"{"ok":true,"result":true}"#);
        let (api, calls, server) = mock_api(vec![ok; 7]);
        let mut jobs = Jobs::default();
        let now = Instant::now();
        let expired = jobs.add(42, "old", now.checked_sub(JOB_TTL).unwrap());
        let current = jobs.add(42, "new", now);
        let foreign = jobs.add(86, "foreign", now);
        let key = button_data(current, "ru");
        let mut bot = callback(42, 42, "private", &key);
        bot.from.is_bot = true;
        for cb in [
            callback(42, 42, "group", &key), callback(87, 42, "private", &key),
            callback(42, 87, "private", &key), bot, callback(42, 42, "private", &button_data(expired, "ru")),
            callback(42, 42, "private", &button_data(foreign, "ru")), callback(42, 42, "private", &button_data(current, "unknown")),
        ] {
            handle_button(&api, 42, &cb, &mut jobs, &mut |_, _, _| panic!("unapproved")).unwrap();
        }
        server.join().unwrap();
        let bodies: Vec<_> = calls.iter().map(|b| String::from_utf8_lossy(&b).into_owned()).collect();
        assert_eq!(bodies.len(), 7);
        assert!(bodies.iter().all(|b| b.starts_with("POST /bot0:fixture/answerCallbackQuery ")));
        assert!(bodies[4].contains(STALE));
        assert!(bodies[5].contains(STALE));
        assert!(bodies[6].contains(INVALID));
        for data in ["", "tt::ru", "tt:0:sum", "tt:bad:vis", "tt:0123456789abcdef:all:false",
                     "tt:0000000000000001:original", "tt:0000000000000001:"] {
            assert!(parse_button(data).is_none());
        }
    }

    #[test]
    fn in_memory_jobs_are_bounded_by_count_and_age() {
        let mut jobs = Jobs::default();
        let now = Instant::now();
        let first = jobs.add(42, "first", now);
        for _ in 0..MAX_JOBS { jobs.add(42, "later", now); }
        assert_eq!(jobs.list.len(), MAX_JOBS);
        assert!(jobs.get(42, first, now).is_none());
        jobs.prune(now + JOB_TTL);
        assert!(jobs.list.is_empty());
    }

    #[test]
    fn poll_limits_to_messages_and_callbacks_and_invalid_token_is_redacted() {
        let (api, calls, server) = mock_api(vec![
            ("200 OK", r#"{"ok":true,"result":[{"update_id":100}]}"#),
            ("401 Unauthorized", r#"{"ok":false,"description":"secret_leak"}"#),
        ]);
        assert_eq!(api.poll(Some(2)).unwrap()[0].update_id, 100);
        let error = api.poll(Some(101)).err().unwrap().to_string();
        assert!(error.contains("401"));
        assert!(!error.contains("fixture") && !error.contains("secret_leak"));
        server.join().unwrap();
        let requests: Vec<_> = calls.iter().collect();
        assert!(String::from_utf8_lossy(&requests[0]).contains("\"allowed_updates\":[\"message\",\"callback_query\"]"));
        assert!(String::from_utf8_lossy(&requests[1]).contains("\"offset\":101"));
    }

    #[test]
    fn rejects_other_hosts_without_starting_pipeline() {
        let ok = ("200 OK", r#"{"ok":true,"result":{}}"#);
        let (api, calls, server) = mock_api(vec![ok]);
        let m = msg(42, 42, "private", "https://example.org/a-video");
        handle(&api, 42, &m, &mut Jobs::default(), &mut |_, _, _| panic!("must not process non-TikTok links")).unwrap();
        server.join().unwrap();
        let req = String::from_utf8(calls.recv().unwrap()).unwrap();
        assert!(req.contains("Нужна одна HTTPS-ссылка"));
    }

    #[test]
    fn sends_frame_as_multipart_and_caps_caption() {
        let ok = ("200 OK", r#"{"ok":true,"result":{}}"#);
        let (api, calls, server) = mock_api(vec![ok]);
        let mut frame = tempfile::NamedTempFile::new().unwrap();
        // Tiny synthetic fixture; test the wire envelope, not an image decoder.
        frame.write_all(b"\x89PNG\r\n\x1a\nexample").unwrap();
        let mut sink = TelegramSink { api: &api, chat: 42, action: Action::Visual, original_sent: true, transcript_sent: false };
        sink.send_photo(frame.path(), &"a".repeat(1400)).unwrap();
        server.join().unwrap();
        let packet = calls.recv().unwrap();
        let req = String::from_utf8_lossy(&packet);
        assert!(req.starts_with("POST /bot0:fixture/sendPhoto "));
        assert!(req.contains("name=\"photo\"") && req.contains("filename=\"frame.png\""));
        assert!(req.contains(&"a".repeat(CAPTION_LIMIT)));
        assert!(!req.contains(&"a".repeat(CAPTION_LIMIT + 1)));
    }

    #[test]
    fn errors_after_transcription_never_expose_handler_details() {
        let ok = ("200 OK", r#"{"ok":true,"result":{}}"#);
        let (api, calls, server) = mock_api(vec![ok, ok, ok]);
        let m = msg(42, 42, "private", "https://www.tiktok.com/@demo/video/1234567890123456789");
        handle(&api, 42, &m, &mut Jobs::default(), &mut |_, _, sink: &mut TelegramSink<'_>| {
            sink.send_original("")?;
            bail!("sensitive_path_and_credential")
        }).unwrap();
        server.join().unwrap();
        let requests: Vec<_> = calls.iter().map(|b| String::from_utf8_lossy(&b).into_owned()).collect();
        assert!(requests[1].contains("Речь не обнаружена."));
        assert!(requests[2].contains(PARTIAL_ERROR));
        assert!(requests.iter().all(|body| !body.contains("sensitive_path_and_credential")));
    }
}
