//! Public TikTok photo-carousel ingestion. Only the image list is used: the
//! page's video/audio/music resources are never requested.
use anyhow::{anyhow, bail, ensure, Context, Result};
use reqwest::{
    blocking::{Client, Response},
    header::{ACCEPT, ACCEPT_ENCODING, ACCEPT_LANGUAGE, CONTENT_TYPE, REFERER, USER_AGENT},
    redirect::Policy,
};
use serde_json::Value;
use std::{
    fs::{self, OpenOptions},
    io::{Read, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};
use url::Url;

const MAX_SLIDES: usize = 40;
const MAX_HTML: usize = 4 * 1024 * 1024;
const MAX_IMAGE: usize = 8 * 1024 * 1024;
const MAX_TOTAL: usize = 64 * 1024 * 1024;
const USER_AGENT_MOBILE: &str = "Mozilla/5.0 (iPhone; CPU iPhone OS 18_0 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.0 Mobile/15E148 Safari/604.1";

fn without_controls(input: &str) -> bool {
    !input.bytes().any(|c| c <= 0x20 || c == b'\\' || c == 127)
}

fn photo_link(input: &str) -> Result<(Url, String)> {
    ensure!(input.len() <= 4096 && without_controls(input), "Некорректная ссылка");
    // Parse the raw path first; do not allow URL dot-segment normalization or
    // an escaped path to turn another URL into an apparently valid post.
    let rest = input.strip_prefix("https://www.tiktok.com/")
        .or_else(|| input.strip_prefix("https://tiktok.com/"))
        .context("Нужна прямая HTTPS-ссылка на фотопост TikTok")?;
    let path = rest.split(['?', '#']).next().unwrap_or("");
    let path = path.strip_suffix('/').unwrap_or(path);
    let parts: Vec<_> = path.split('/').collect();
    ensure!(parts.len() == 3 && parts[1] == "photo", "Нужна прямая ссылка на фотопост");
    let user = parts[0].strip_prefix('@').context("Нет имени автора")?;
    let id = parts[2];
    ensure!((1..=128).contains(&user.len()) && user.bytes().all(|c| c.is_ascii_alphanumeric() || b"._-".contains(&c)), "Некорректное имя автора");
    ensure!((1..=24).contains(&id.len()) && id.bytes().all(|c| c.is_ascii_digit()), "Некорректный ID фотопоста");
    Ok((Url::parse(&format!("https://www.tiktok.com/@{user}/photo/{id}"))?, id.to_owned()))
}

pub fn is_photo_url(input: &str) -> bool {
    photo_link(input).is_ok()
}

fn cdn_link(raw: &str) -> Result<Url> {
    ensure!(raw.len() <= 8192 && without_controls(raw), "Некорректная CDN-ссылка");
    let url = Url::parse(raw)?;
    ensure!(url.scheme() == "https" && url.username().is_empty() && url.password().is_none()
        && url.port().is_none() && url.fragment().is_none(), "Неразрешённая CDN-ссылка");
    let host = url.host_str().context("Нет CDN-хоста")?;
    let (label, suffix) = host.split_once('.').context("Нет CDN-домена")?;
    ensure!(matches!(suffix, "tiktokcdn.com" | "tiktokcdn-eu.com" | "tiktokcdn-us.com"), "Сторонний CDN");
    let label = label.strip_prefix('p').context("Неразрешённый CDN-хост")?;
    ensure!(label.split('-').next().is_some_and(|s| !s.is_empty() && s.bytes().all(|c| c.is_ascii_digit()))
        && label.bytes().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-'), "Неразрешённый CDN-хост");
    let path = url.path().to_ascii_lowercase();
    ensure!([".jpeg", ".jpg", ".png", ".webp"].iter().any(|ext| path.ends_with(ext)), "CDN-ссылка не указывает на изображение");
    Ok(url)
}

fn embedded_json(html: &str) -> Result<Value> {
    for (offset, _) in html.match_indices("<script") {
        let rest = &html[offset..];
        let Some(end) = rest.find('>') else { continue };
        let tag = &rest[..end];
        if !tag.split_ascii_whitespace().any(|part| matches!(
            part, "id=\"__UNIVERSAL_DATA_FOR_REHYDRATION__\"" | "id='__UNIVERSAL_DATA_FOR_REHYDRATION__'"
        )) {
            continue;
        }
        let body = rest[end + 1..].split_once("</script>").context("Некорректная разметка")?.0;
        return serde_json::from_str(body).context("Не удалось прочитать данные фотопоста");
    }
    bail!("Публичные данные фотопоста недоступны")
}

fn image_urls(root: &Value, id: &str) -> Result<Vec<Vec<Url>>> {
    let item = &root["__DEFAULT_SCOPE__"]["webapp.reflow.video.detail"]["itemInfo"]["itemStruct"];
    ensure!(item.is_object(), "Данные фотопоста отсутствуют");
    if let Some(value) = item.get("id") {
        let matches = value.as_str().is_some_and(|v| v == id) ||
            value.as_u64().is_some_and(|v| v.to_string() == id);
        ensure!(matches, "ID полученного поста не совпадает с запрошенным");
    }
    let slides = item["imagePost"]["images"].as_array().context("В посте нет фотокарусели")?;
    ensure!(!slides.is_empty() && slides.len() <= MAX_SLIDES, "Фотокарусель должна содержать от 1 до 40 слайдов");
    let mut result = Vec::new();
    for (index, slide) in slides.iter().enumerate() {
        let list = slide["imageURL"]["urlList"].as_array().context("Нет списка ссылок изображения")?;
        let mut candidates = Vec::new();
        for v in list.iter().take(16) {
            let Some(url) = v.as_str().and_then(|v| cdn_link(v).ok()) else { continue };
            if !candidates.contains(&url) { candidates.push(url); }
        }
        candidates.truncate(3);
        ensure!(!candidates.is_empty(), "Слайд {} недоступен на разрешённом CDN", index + 1);
        result.push(candidates);
    }
    Ok(result)
}

fn timeout(deadline: Instant) -> Result<Duration> {
    let left = deadline.saturating_duration_since(Instant::now());
    ensure!(!left.is_zero(), "Превышено время загрузки фотопоста");
    Ok(left.min(Duration::from_secs(25)))
}

fn read_body(mut response: Response, cap: usize, budget: &mut usize) -> Result<Vec<u8>> {
    let limit = cap.min(*budget);
    ensure!(response.content_length().is_none_or(|n| n <= limit as u64), "Превышен размер материала");
    let mut bytes = Vec::new();
    let mut buf = [0u8; 8192];
    loop {
        let allowed = limit.saturating_sub(bytes.len()).saturating_add(1).min(buf.len());
        let n = response.read(&mut buf[..allowed]).map_err(|_| anyhow!("Чтение материала прервано"))?;
        if n == 0 { break; }
        *budget = budget.saturating_sub(n);
        ensure!(n <= limit.saturating_sub(bytes.len()), "Превышен размер материала");
        bytes.extend_from_slice(&buf[..n]);
    }
    ensure!(!bytes.is_empty(), "Получен пустой материал");
    Ok(bytes)
}

fn get(client: &Client, url: &Url, deadline: Instant, image: bool) -> Result<Response> {
    let mut request = client.get(url.clone()).timeout(timeout(deadline)?)
        .header(USER_AGENT, USER_AGENT_MOBILE)
        .header(ACCEPT_LANGUAGE, "en-US,en;q=0.9")
        .header(ACCEPT_ENCODING, "identity");
    request = if image {
        request.header(ACCEPT, "image/jpeg,image/png,image/webp").header(REFERER, "https://www.tiktok.com/")
    } else {
        request.header(ACCEPT, "text/html")
    };
    let response = request.send().map_err(|_| anyhow!("Не удалось получить публичный материал TikTok"))?;
    ensure!(response.status().is_success(), "TikTok HTTP {}", response.status().as_u16());
    Ok(response)
}

// Use Windows' built-in public HTTP stack for HTML on Windows. Some ordinary
// HTTP stacks receive only the site's HTML shell while the native client gets
// the fully rendered public page. No browser cookies or stored credentials,
// no redirects, no challenge handling, and no retry on restricted content.
#[cfg(windows)]
fn page_bytes(_client: &Client, url: &Url, deadline: Instant) -> Result<Vec<u8>> {
    const SCRIPT: &str = r#"
$ErrorActionPreference='Stop'
try {
    [Net.ServicePointManager]::SecurityProtocol=[Net.SecurityProtocolType]::Tls12
    $uri=[Uri]([Console]::In.ReadToEnd())
    if($uri.Scheme -ne 'https' -or $uri.Host -ne 'www.tiktok.com' -or !$uri.IsDefaultPort -or $uri.UserInfo -or $uri.Query -or $uri.Fragment -or $uri.AbsolutePath -notmatch '^/@[A-Za-z0-9._-]{1,128}/photo/[0-9]{1,24}$'){ exit 1 }
    $req=[Net.HttpWebRequest][Net.WebRequest]::Create($uri)
    $req.Method='GET'; $req.AllowAutoRedirect=$false
    $req.UseDefaultCredentials=$false; $req.Credentials=$null
    $req.Timeout=15000; $req.ReadWriteTimeout=15000
    $req.MaximumResponseHeadersLength=64
    $req.UserAgent='Mozilla/5.0 (iPhone; CPU iPhone OS 18_0 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.0 Mobile/15E148 Safari/604.1'
    $req.Accept='text/html'; $req.Headers['Accept-Language']='en-US,en;q=0.9'; $req.Headers['Accept-Encoding']='identity'
    $resp=$req.GetResponse()
    try {
        $cap=4194304
        if([int]$resp.StatusCode -ne 200 -or $resp.ContentLength -gt $cap -or $resp.ContentType -notmatch '^text/html(?:;|$)'){ exit 1 }
        $stream=$resp.GetResponseStream()
        $out=[Console]::OpenStandardOutput()
        $buffer=New-Object byte[] 8192; $total=0
        while(($n=$stream.Read($buffer,0,$buffer.Length)) -gt 0){
            $total += $n
            if($total -gt $cap){ exit 1 }
            $out.Write($buffer,0,$n)
        }
        $out.Flush()
    } finally { $resp.Dispose() }
} catch { exit 1 }
"#;
    let limit = timeout(deadline)?;
    let start = Instant::now();
    let powershell = std::env::var_os("SystemRoot").map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\Windows"))
        .join(r"System32\WindowsPowerShell\v1.0\powershell.exe");
    let mut child = Command::new(powershell)
        .args(["-NoProfile", "-NonInteractive", "-Command", SCRIPT])
        .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null())
        .spawn().context("Не удалось запустить штатный Windows HTTP-клиент")?;
    let mut stdin = child.stdin.take().context("Нет входного канала HTTP-клиента")?;
    if stdin.write_all(url.as_str().as_bytes()).is_err() {
        let _ = child.kill(); let _ = child.wait();
        bail!("Запрос публичного фотопоста не выполнен");
    }
    drop(stdin);
    let stdout = child.stdout.take().context("Нет выхода HTTP-клиента")?;
    let reader = thread::spawn(move || {
        let mut bytes = Vec::new();
        stdout.take(MAX_HTML as u64 + 1).read_to_end(&mut bytes).map(|_| bytes)
    });
    let status = loop {
        if let Some(status) = child.try_wait()? { break status; }
        if start.elapsed() >= limit {
            let _ = child.kill(); let _ = child.wait();
            bail!("Превышено время получения публичного фотопоста");
        }
        thread::sleep(Duration::from_millis(50));
    };
    let bytes = reader.join().map_err(|_| anyhow!("Чтение публичного фотопоста прервано"))??;
    ensure!(status.success() && !bytes.is_empty() && bytes.len() <= MAX_HTML, "Публичная страница фотопоста недоступна");
    Ok(bytes)
}

#[cfg(not(windows))]
fn page_bytes(client: &Client, url: &Url, deadline: Instant) -> Result<Vec<u8>> {
    let response = get(client, url, deadline, false)?;
    let mut budget = MAX_HTML;
    read_body(response, MAX_HTML, &mut budget)
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum ImageKind { Jpeg, Png, Webp }

fn jpeg_dimensions(b: &[u8]) -> Option<(u32, u32)> {
    if !b.starts_with(&[0xff, 0xd8, 0xff]) || !b.ends_with(&[0xff, 0xd9]) { return None; }
    let mut i = 2usize;
    while i < b.len() {
        if *b.get(i)? != 0xff { return None; }
        while b.get(i) == Some(&0xff) { i += 1; }
        let marker = *b.get(i)?;
        i += 1;
        if marker == 0xda || marker == 0xd9 { return None; }
        if matches!(marker, 0xd0..=0xd7 | 0x01) { continue; }
        let len = u16::from_be_bytes(b.get(i..i+2)?.try_into().ok()?) as usize;
        if len < 2 || i.checked_add(len)? > b.len() { return None; }
        if matches!(marker, 0xc0..=0xc3 | 0xc5..=0xc7 | 0xc9..=0xcb | 0xcd..=0xcf) {
            if len < 8 { return None; }
            let h = u16::from_be_bytes(b.get(i+3..i+5)?.try_into().ok()?) as u32;
            let w = u16::from_be_bytes(b.get(i+5..i+7)?.try_into().ok()?) as u32;
            return Some((w,h));
        }
        i += len;
    }
    None
}

fn png_dimensions(b: &[u8]) -> Option<(u32, u32)> {
    if !b.starts_with(b"\x89PNG\r\n\x1a\n\x00\x00\x00\x0dIHDR") || b.len() < 45 ||
        b.get(b.len()-12..b.len()-4)? != b"\x00\x00\x00\x00IEND" { return None }
    let w = u32::from_be_bytes(b.get(16..20)?.try_into().ok()?);
    let h = u32::from_be_bytes(b.get(20..24)?.try_into().ok()?);
    Some((w,h))
}

fn le24(b: &[u8]) -> Option<u32> {
    Some(u32::from_le_bytes([*b.first()?, *b.get(1)?, *b.get(2)?, 0]))
}

fn webp_dimensions(b: &[u8]) -> Option<(u32,u32)> {
    if !b.starts_with(b"RIFF") || b.get(8..12)? != b"WEBP" { return None }
    let size = u32::from_le_bytes(b.get(4..8)?.try_into().ok()?) as usize;
    if size.checked_add(8)? != b.len() { return None }
    let chunk_size = u32::from_le_bytes(b.get(16..20)?.try_into().ok()?) as usize;
    let chunk = b.get(20..20usize.checked_add(chunk_size)?)?;
    match b.get(12..16)? {
        b"VP8X" => Some((le24(chunk.get(4..7)?)?+1, le24(chunk.get(7..10)?)?+1)),
        b"VP8L" if chunk.first() == Some(&0x2f) => {
            let n = u32::from_le_bytes(chunk.get(1..5)?.try_into().ok()?);
            Some(((n & 0x3fff)+1, ((n>>14)&0x3fff)+1))
        }
        b"VP8 " if chunk.get(3..6)? == [0x9d,0x01,0x2a] => {
            let w = u16::from_le_bytes(chunk.get(6..8)?.try_into().ok()?) & 0x3fff;
            let h = u16::from_le_bytes(chunk.get(8..10)?.try_into().ok()?) & 0x3fff;
            Some((u32::from(w), u32::from(h)))
        }
        _ => None,
    }
}

fn image_kind(bytes: &[u8]) -> Result<ImageKind> {
    ensure!(bytes.len() <= MAX_IMAGE, "Слишком большое изображение");
    let (kind, (w,h)) = if let Some(wh) = jpeg_dimensions(bytes) { (ImageKind::Jpeg, wh) }
        else if let Some(wh) = png_dimensions(bytes) { (ImageKind::Png, wh) }
        else if let Some(wh) = webp_dimensions(bytes) { (ImageKind::Webp, wh) }
        else { bail!("Полученные данные не являются поддерживаемым изображением") };
    ensure!((1..=8192).contains(&w) && (1..=8192).contains(&h) && u64::from(w)*u64::from(h) <= 33_554_432, "Недопустимый размер изображения");
    Ok(kind)
}

fn download_image(client: &Client, candidates: &[Url], deadline: Instant, budget: &mut usize) -> Result<(ImageKind, Vec<u8>)> {
    for url in candidates {
        if *budget == 0 { bail!("Превышен общий размер фотокарусели") }
        let Ok(response) = get(client, url, deadline, true) else { continue };
        let mime = response.headers().get(CONTENT_TYPE).and_then(|v| v.to_str().ok()).unwrap_or("");
        let expected = match mime.split(';').next().unwrap_or("").trim() {
            "image/jpeg" => ImageKind::Jpeg,
            "image/png" => ImageKind::Png,
            "image/webp" => ImageKind::Webp,
            _ => continue, // Never consume an audio/video/non-image response.
        };
        let Ok(bytes) = read_body(response, MAX_IMAGE, budget) else { continue };
        let Ok(kind) = image_kind(&bytes) else { continue };
        if kind == expected { return Ok((kind, bytes)); }
    }
    bail!("Не удалось получить изображение с разрешённого CDN")
}

fn write_new(path: &Path, bytes: &[u8]) -> Result<()> {
    let mut f = OpenOptions::new().write(true).create_new(true).open(path)?;
    f.write_all(bytes)?;
    Ok(())
}

fn convert_webp(raw: &Path, output: &Path, deadline: Instant) -> Result<()> {
    let limit = Duration::from_secs(15).min(timeout(deadline)?);
    let start = Instant::now();
    let mut child = Command::new(crate::media::tool_path("ffmpeg"))
        .args(["-hide_banner","-nostdin","-loglevel","error","-n","-protocol_whitelist","file",
            "-format_whitelist","webp_pipe","-f","webp_pipe","-threads","1","-i"]).arg(raw)
        .args(["-frames:v","1","-an","-sn","-dn","-vf","scale=w='min(iw,2048)':h='min(ih,2048)':force_original_aspect_ratio=decrease",
            "-c:v","mjpeg","-threads","1","-q:v","3","-fs","8388608","-f","image2"]).arg(output)
        .stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null())
        .spawn().context("Не удалось запустить FFmpeg для WebP")?;
    loop {
        if let Some(status) = child.try_wait()? {
            ensure!(status.success(), "Не удалось преобразовать WebP");
            break;
        }
        if start.elapsed() >= limit || output.metadata().is_ok_and(|m| m.len() > MAX_IMAGE as u64) {
            let _ = child.kill();
            let _ = child.wait();
            bail!("Превышен лимит преобразования WebP");
        }
        thread::sleep(Duration::from_millis(50));
    }
    let metadata = output.metadata()?;
    ensure!(metadata.is_file() && metadata.len() <= MAX_IMAGE as u64, "Недопустимый результат WebP");
    ensure!(image_kind(&fs::read(output)?)? == ImageKind::Jpeg, "Недопустимый результат WebP");
    fs::remove_file(raw)?;
    Ok(())
}

/// Fetch the public page and only its ordered imagePost assets. Work must be
/// a fresh job-owned directory (typically a TempDir). Caller removes it.
pub fn prepare_photo(input: &str, work: &Path) -> Result<Vec<(f64, PathBuf)>> {
    let (url, id) = photo_link(input)?;
    ensure!(work.is_dir() && work.read_dir()?.next().is_none(), "Нужна пустая рабочая папка");
    let client = Client::builder().connect_timeout(Duration::from_secs(10))
        .redirect(Policy::none()).build()?;
    let deadline = Instant::now() + Duration::from_secs(150);
    let body = page_bytes(&client, &url, deadline)?;
    let data = embedded_json(std::str::from_utf8(&body)?)?;
    let slides = image_urls(&data, &id)?;
    let mut budget = MAX_TOTAL;
    let mut stored = 0usize;
    let mut output = Vec::new();
    for (index, candidates) in slides.iter().enumerate() {
        let (kind, bytes) = download_image(&client, candidates, deadline, &mut budget)
            .with_context(|| format!("Слайд {}", index+1))?;
        let path = work.join(format!("slide-{:03}.{}", index+1, if kind == ImageKind::Png { "png" } else { "jpg" }));
        if kind == ImageKind::Webp {
            let raw = work.join(format!("slide-{:03}.webp", index+1));
            write_new(&raw, &bytes)?;
            convert_webp(&raw, &path, deadline)?;
        } else {
            write_new(&path, &bytes)?;
        }
        stored += path.metadata()?.len() as usize;
        ensure!(stored <= MAX_TOTAL, "Превышен общий размер изображений");
        output.push(((index+1) as f64, path));
    }
    Ok(output)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn exact_photo_and_cdn_allowlists() {
        assert!(is_photo_url("https://www.tiktok.com/@friend_1/photo/123?q=x#y"));
        assert!(is_photo_url("https://tiktok.com/@friend/photo/123/"));
        for bad in [
            "http://www.tiktok.com/@friend/photo/123", "https://www.tiktok.com.evil.example/@friend/photo/123",
            "https://www.tiktok.com:443/@friend/photo/123", "https://www.tiktok.com/@friend/video/123",
            "https://www.tiktok.com/@friend/photo/x123", "https://www.tiktok.com/x/../@friend/photo/123",
            "https://www.tiktok.com/@friend/photo/123/extra", "https://www.tiktok.com/@friend/photo/%31",
            "https://user@www.tiktok.com/@friend/photo/123",
        ] { assert!(!is_photo_url(bad), "{bad}"); }
        assert!(cdn_link("https://p16-common-sign.tiktokcdn-eu.com/tos/image.jpeg?signature=abc").is_ok());
        for bad in [
            "https://evil.tiktokcdn-eu.com/image.jpg", "https://p16.tiktokcdn-eu.com.evil.test/image.jpg",
            "https://p16.tiktokcdn.com/song.mp3", "http://p16.tiktokcdn.com/image.jpg",
            "https://user@p16.tiktokcdn.com/image.jpg", "https://p16.tiktokcdn.com:999/image.jpg",
            "https://127.0.0.1/image.jpg",
        ] { assert!(cdn_link(bad).is_err(), "{bad}"); }
    }

    fn envelope(images: Vec<Value>) -> Value {
        json!({"__DEFAULT_SCOPE__":{"webapp.reflow.video.detail":{"itemInfo":{"itemStruct":{
            "id":"123", "imagePost":{"images":images}, "music":{"playUrl":"https://must-not-request.test/song.mp3"}
        }}}}})
    }

    fn slide() -> Value {
        json!({"imageURL":{"urlList":["https://bad.example/file.jpeg","https://p16-common-sign.tiktokcdn-eu.com/img.jpeg"]}})
    }

    #[test]
    fn preserves_slide_order_and_ignores_non_image_data() {
        let data = envelope(vec![slide(), slide()]);
        let html = format!("<script id=\"unused\">{{}}</script><script id=\"__UNIVERSAL_DATA_FOR_REHYDRATION__\" type=\"application/json\">{data}</script>");
        let extracted = image_urls(&embedded_json(&html).unwrap(), "123").unwrap();
        assert_eq!(extracted.len(), 2);
        assert!(extracted.iter().all(|s| s.len() == 1 && s[0].host_str() == Some("p16-common-sign.tiktokcdn-eu.com")));
        assert!(image_urls(&data, "124").is_err());
        assert!(image_urls(&envelope(vec![]), "123").is_err());
        assert!(image_urls(&envelope(vec![slide(); 41]), "123").is_err());
        assert!(image_urls(&envelope(vec![json!({"imageURL":{"urlList":["https://evil.example/x.jpeg"]}})]), "123").is_err());
    }

    #[test]
    fn rejects_fake_or_oversized_headers() {
        assert!(image_kind(b"not an image").is_err());
        assert!(image_kind(&[0xff, 0xd8, 0xff, 0xd9]).is_err());
        let jpeg = [0xff,0xd8,0xff,0xc0,0x00,0x08,0x08,0x00,0x10,0x00,0x20,0x01,0xff,0xd9];
        assert_eq!(image_kind(&jpeg).unwrap(), ImageKind::Jpeg);
        let mut oversized = jpeg;
        oversized[9] = 0xff;
        assert!(image_kind(&oversized).is_err());
        // WebP VP8X, a 1x1 canvas. The test only checks format headers; actual
        // decoding is checked by the live image run/FFmpeg separately.
        let webp = b"RIFF\x16\x00\x00\x00WEBPVP8X\x0a\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00";
        assert_eq!(image_kind(webp).unwrap(), ImageKind::Webp);
    }

    #[test]
    #[ignore = "Requires an explicitly supplied authorized public photo URL"]
    fn public_photo_smoke() {
        let input = std::env::var("TTA_PHOTO_SMOKE_URL").expect("Set TTA_PHOTO_SMOKE_URL");
        let expected: usize = std::env::var("TTA_PHOTO_SMOKE_COUNT").expect("Set TTA_PHOTO_SMOKE_COUNT").parse().unwrap();
        let workspace = tempfile::tempdir().unwrap();
        let root = workspace.path().to_owned();
        let slides = prepare_photo(&input, &root).unwrap();
        assert_eq!(slides.len(), expected);
        for (index, (n, path)) in slides.iter().enumerate() {
            assert_eq!(*n, (index+1) as f64);
            assert!(matches!(image_kind(&fs::read(path).unwrap()).unwrap(), ImageKind::Png | ImageKind::Jpeg));
        }
        eprintln!("Verified {} numbered still images; no audio/video requests", slides.len());
        drop(workspace);
        assert!(!root.exists());
    }
}