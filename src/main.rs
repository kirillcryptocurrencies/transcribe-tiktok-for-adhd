mod asr;
mod media;
mod photo;
mod telegram;
mod text_analysis;
mod vision;

use anyhow::{Context, Result, bail};
use serde_json::json;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};
use text_analysis::PreparedText;

trait Delivery {
    fn original(&mut self, text: &str) -> Result<()>;
    fn transcript(&mut self, text: &str) -> Result<()>;
    fn summary(&mut self, text: &str) -> Result<()>;
    fn scenes(&mut self, text: &str) -> Result<()>;
    fn photo(&mut self, path: &Path, caption: &str, index: usize) -> Result<()>;
    fn report(&mut self, value: &serde_json::Value) -> Result<()>;
}

struct LocalDelivery {
    dir: PathBuf,
}

impl LocalDelivery {
    fn write(&self, name: &str, contents: &str) -> Result<()> {
        fs::write(self.dir.join(name), contents).with_context(|| format!("write {name}"))
    }
}

impl Delivery for LocalDelivery {
    fn original(&mut self, text: &str) -> Result<()> {
        self.write("transcript_original.txt", text)?;
        println!("Оригинальный транскрипт сохранён первым.");
        Ok(())
    }
    fn transcript(&mut self, text: &str) -> Result<()> {
        self.write("transcript.txt", text)?;
        println!("Русский транскрипт сохранён.");
        Ok(())
    }
    fn summary(&mut self, text: &str) -> Result<()> {
        self.write("summary.txt", text)
    }
    fn scenes(&mut self, text: &str) -> Result<()> {
        self.write("scenes.txt", text)
    }
    fn photo(&mut self, path: &Path, caption: &str, index: usize) -> Result<()> {
        let frame_dir = self.dir.join("frames");
        fs::create_dir_all(&frame_dir)?;
        let ext = match path.extension().and_then(|v| v.to_str()) {
            Some("png") => "png",
            Some("webp") => "webp",
            _ => "jpg",
        };
        let stem = format!("frame-{index:03}");
        fs::copy(path, frame_dir.join(format!("{stem}.{ext}")))?;
        fs::write(frame_dir.join(format!("{stem}.txt")), caption)?;
        Ok(())
    }
    fn report(&mut self, value: &serde_json::Value) -> Result<()> {
        self.write("report.json", &serde_json::to_string_pretty(value)?)
    }
}

impl Delivery for telegram::TelegramSink<'_> {
    fn original(&mut self, text: &str) -> Result<()> {
        self.send_original(text)
    }
    fn transcript(&mut self, text: &str) -> Result<()> {
        self.send_transcript(text)
    }
    fn summary(&mut self, text: &str) -> Result<()> {
        self.send_text(&format!("Краткая выжимка\n\n{text}"))
    }
    fn scenes(&mut self, text: &str) -> Result<()> {
        self.send_text(&format!("Разбор кадров\n\n{text}"))
    }
    fn photo(&mut self, path: &Path, caption: &str, _index: usize) -> Result<()> {
        self.send_photo(path, caption)
    }
    fn report(&mut self, _value: &serde_json::Value) -> Result<()> {
        Ok(())
    }
}

fn timecode(seconds: f64) -> String {
    let ms = (seconds.max(0.0) * 1000.0).round() as u64;
    format!(
        "{:02}:{:02}:{:02}.{:03}",
        ms / 3_600_000,
        ms / 60_000 % 60,
        ms / 1000 % 60,
        ms % 1000
    )
}

fn selected_indices(length: usize, maximum: usize) -> Vec<usize> {
    if length <= maximum {
        return (0..length).collect();
    }
    if maximum <= 1 {
        return if maximum == 0 { vec![] } else { vec![0] };
    }
    (0..maximum)
        .map(|index| (index * (length - 1) + (maximum - 1) / 2) / (maximum - 1))
        .collect()
}

#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
struct Options {
    translate: bool,
    summary: bool,
    visual: bool,
    report: bool,
}

impl Options {
    fn full() -> Self {
        Self { translate: true, summary: true, visual: true, report: true }
    }
    fn needs_speech(self) -> bool { self.translate || self.summary }
    fn for_action(action: telegram::Action) -> (Self, bool) {
        use telegram::Action::*;
        match action {
            Original => (Self::default(), true),
            Translate => (Self { translate: true, ..Self::default() }, false),
            Summary => (Self { summary: true, ..Self::default() }, false),
            Visual => (Self { visual: true, ..Self::default() }, false),
            Full => (Self::full(), false),
        }
    }
}

fn parse_options(args: &[String]) -> Result<(PathBuf, Options)> {
    let mut args = args.iter();
    let mut output = None;
    let mut opts = Options::default();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--output" => {
                anyhow::ensure!(output.is_none(), "Repeated --output");
                let path = args.next().filter(|v| !v.is_empty() && !v.starts_with("--"))
                    .context("--output requires a new directory")?;
                output = Some(PathBuf::from(path));
            }
            "--translate" => opts.translate = true,
            "--summary" => opts.summary = true,
            "--frames" => opts.visual = true,
            "--full" => opts = Options::full(),
            _ => bail!("Unknown analysis option"),
        }
    }
    Ok((output.context("--output requires a new directory")?, opts))
}

#[derive(Clone)]
struct Speech {
    raw: Option<asr::Transcript>,
    audio_present: bool,
    duration_s: f64,
}

impl Speech {
    fn original(&self) -> String {
        match &self.raw {
            Some(raw) => text_analysis::original_transcript(raw),
            None if !self.audio_present => "В видео нет звуковой дорожки.\n".into(),
            None => "Распознавание речи не выполнено. Это не означает, что ролик без речи.".into(),
        }
    }
    fn russian(&self) -> PreparedText {
        match &self.raw {
            Some(raw) => text_analysis::prepare_transcript(raw).unwrap_or_else(|_| PreparedText {
                txt: format!("Перевод недоступен. Ниже оригинал.\n\n{}", self.original()), is_russian: false, note: Some("Перевод недоступен: сохранён исходный текст.".into())
            }),
            None => PreparedText { txt: self.original(), is_russian: !self.audio_present,
                note: self.audio_present.then(|| "Ошибка распознавания речи.".into()) }
        }
    }
}

#[derive(Clone)]
enum Original {
    Speech(Speech),
    Slides { count: usize, ocr: vision::VisionReport },
}

// Only recognized text + scalar metadata. Never store media, paths, credentials or translations.
// The Telegram bot is restricted to one owner; a multiuser version must isolate caches by chat.
const CACHE_LIMIT: usize = 20;
const CACHE_TTL: std::time::Duration = std::time::Duration::from_secs(60 * 60);
#[derive(Default)]
struct TextCache(std::collections::VecDeque<(String, std::time::Instant, Original)>);

impl TextCache {
    fn prune(&mut self) { self.0.retain(|(_, at, _)| at.elapsed() < CACHE_TTL); }
    fn get(&mut self, key: &str) -> Option<Original> {
        self.prune();
        self.0.iter().find(|(k, _, _)| k == key).map(|(_, _, v)| v.clone())
    }
    fn put(&mut self, key: String, data: Original) {
        self.prune();
        self.0.retain(|(k, _, _)| *k != key);
        while self.0.len() >= CACHE_LIMIT { self.0.pop_front(); }
        self.0.push_back((key, std::time::Instant::now(), data));
    }
}

fn clean_link(input: &str) -> Option<String> {
    if media::validate_tiktok_url(input).is_err() { return None; }
    url::Url::parse(input).ok().map(|mut u| { u.set_query(None); u.set_fragment(None); u.to_string() })
}

fn warnings_out(text: &mut String, warnings: &[String]) {
    if !warnings.is_empty() {
        text.push_str("Ограничения и предупреждения:\n");
        for w in warnings { text.push_str(&format!("- {w}\n")); }
    }
}

type Frames = Vec<(f64, PathBuf)>;

fn output_frames(frames: &[(f64, PathBuf)], slides: bool, out: &mut dyn Delivery) -> Result<usize> {
    let indices = selected_indices(frames.len(), 12);
    for (n, &i) in indices.iter().enumerate() {
        let (ts, path) = &frames[i];
        let caption = if slides { format!("Слайд {}", *ts as usize) } else { format!("Кадр {}", timecode(*ts)) };
        out.photo(path, &caption, n+1)?;
    }
    Ok(indices.len())
}

fn output_summary(out: &mut dyn Delivery, text: &PreparedText, evidence: &serde_json::Value,
                  warnings: &mut Vec<String>) -> Result<()> {
    let summary = text_analysis::summarize(text, evidence).unwrap_or_else(|error| {
        let notice = if error.chain().any(|e| e.to_string() == text_analysis::SUMMARY_NOT_CONFIGURED) {
            text_analysis::SUMMARY_NOT_CONFIGURED
        } else {
            "Генеративная модель недоступна или вернула неполный результат."
        };
        warnings.push(notice.into());
        format!("Выжимка не создана. {notice} Оригинальный текст сохранён.")
    });
    out.summary(&summary)
}

fn prepare_video(input: &str, workspace: &Path) -> Result<media::PreparedAudio> {
    media::prepare_audio(input, workspace).map_err(|error| {
        if error.chain().any(|cause| {
            let msg = cause.to_string(); msg.contains("30:00") || msg.contains("30 минут")
        }) {
            anyhow::anyhow!("Видео превышает лимит 30 минут или его длительность не удалось подтвердить.")
        } else {
            anyhow::anyhow!("Не удалось подготовить видео и аудио. Проверьте доступность ролика, путь к файлу и media tools через doctor.")
        }
    })
}

fn run_video(input: &str, opts: Options, send_original: bool, cached: Option<Original>,
             out: &mut dyn Delivery) -> Result<Option<Original>> {
    let known = match cached { Some(Original::Speech(s)) => Some(s), _ => None };
    let need_speech = send_original || opts.needs_speech();
    let work = tempfile::Builder::new().prefix("tta-job-").tempdir()?;
    // A cached translation/summary never touches the downloader, FFmpeg or ASR.
    let video = if opts.visual || known.is_none() {
        Some(prepare_video(input, work.path())?)
    } else { None };
    let fresh = known.is_none() && need_speech;
    let speech = match known {
        Some(s) => s,
        None => {
            let video = video.as_ref().context("missing media")?;
            let raw = if need_speech { video.audio.as_ref().and_then(|audio| asr::transcribe(audio).ok()) } else { None };
            Speech { raw, audio_present: video.audio.is_some(), duration_s: video.duration_s }
        }
    };
    if send_original { out.original(&speech.original())?; }

    let mut warnings = Vec::new();
    if need_speech && speech.audio_present && speech.raw.is_none() {
        warnings.push("Распознавание речи недоступно или завершилось ошибкой.".into());
    }
    let text = if opts.translate {
        let t = speech.russian();
        if let Some(ref note) = t.note { warnings.push(note.clone()); }
        if opts.translate { out.transcript(&t.txt)?; }
        Some(t)
    } else { None };

    let (frames, report) = if opts.visual {
        let frames = media::frames_for(video.as_ref().context("missing visual input")?, work.path())
            .unwrap_or_else(|_| { warnings.push("Не удалось извлечь кадры.".into()); vec![] });
        let report = vision::analyze(&frames).unwrap_or_else(|_| vision::VisionReport {
            frames: vec![], warnings: vec!["Автоматический разбор кадров не выполнен.".into()]
        });
        warnings.extend(report.warnings.iter().cloned());
        (frames, report)
    } else { (vec![], vision::VisionReport::default()) };
    let evidence = serde_json::to_value(&report)?;
    if opts.summary {
        // Summarize the original speech directly, not the machine translation.
        let source = PreparedText { txt: speech.original(), is_russian: false, note: None };
        output_summary(out, &source, &evidence, &mut warnings)?;
    }
    let delivered = if opts.visual {
        let mut scenes = format!("Длительность: {}\nИсследовано кадров: {}\n\n", timecode(speech.duration_s), report.frames.len());
        for f in &report.frames {
            scenes.push_str(&format!("[{}]\n", timecode(f.timestamp_s)));
            for (label, txt) in [("Текст в кадре (OCR)", &f.ocr_text), ("Наблюдение", &f.observation_ru), ("Интерпретация", &f.interpretation_ru)] {
                if let Some(t) = txt { scenes.push_str(&format!("{label}: {t}\n")); }
            }
            if f.ocr_text.is_none() && f.observation_ru.is_none() && f.interpretation_ru.is_none() { scenes.push_str("Описание недоступно.\n"); }
            scenes.push('\n');
        }
        warnings_out(&mut scenes, &warnings);
        out.scenes(&scenes)?;
        output_frames(&frames, false, out)?
    } else { 0 };
    if opts.report {
        out.report(&json!({
            "source_link": clean_link(input), "source_kind": "video", "duration_seconds": speech.duration_s,
            "audio_present": speech.audio_present, "detected_source_language": speech.raw.as_ref().map(|t| &t.language),
            "russian_transcript_available": text.as_ref().is_some_and(|t| t.is_russian),
            "status": if warnings.is_empty() { "completed" } else { "partial" },
            "warnings": warnings, "vision": evidence, "delivered_keyframes": delivered
        }))?;
    }
    work.close().context("удаление временных файлов")?;
    // An ASR error is not silence. Don't cache a failure or video-only placeholders.
    Ok((fresh && (!speech.audio_present || speech.raw.is_some())).then_some(Original::Speech(speech)))
}

// A photo carousel has no speech track here. The original document contains only on-slide text.
fn slide_document(ocr: &serde_json::Value, count: usize, translated: bool) -> String {
    let title = if translated { "Русская версия надписей (машинный перевод явно английского текста)" }
                else { "Оригинальные надписи со слайдов (OCR)" };
    let mut txt = format!("Это фотокарусель; аудиодорожка не загружалась. {title}:\n\n");
    let rows = ocr["frames"].as_array();
    for n in 1..=count {
        let row = rows.and_then(|rows| rows.iter().find(|f| f["timestamp_s"].as_f64() == Some(n as f64)));
        let original = row.and_then(|f| f["ocr_text"].as_str());
        let ru = if translated { row.and_then(|f| f["ocr_translation_ru"].as_str()) } else { None };
        let label = if !translated { "" } else if ru.is_some() { ": Машинный перевод" } else { ": Оригинал OCR / без перевода" };
        let line = ru.or(original).unwrap_or("Текст не распознан.");
        txt.push_str(&format!("[Слайд {n}{label}]\n{line}\n\n"));
    }
    if let Some(warnings) = ocr["warnings"].as_array() {
        for warning in warnings.iter().filter_map(|v| v.as_str()) {
            txt.push_str(&format!("Предупреждение OCR: {warning}\n"));
        }
    }
    txt
}

fn run_slides(input: &str, opts: Options, send_original: bool, cached: Option<Original>,
              out: &mut dyn Delivery) -> Result<Option<Original>> {
    let work = tempfile::Builder::new().prefix("tta-job-").tempdir()?;
    let known = match cached { Some(Original::Slides {count, ocr}) => Some((count, ocr)), _ => None };
    let slides: Frames = if known.is_none() || opts.visual {
        photo::prepare_photo(input, work.path())
            .map_err(|_| anyhow::anyhow!("Не удалось получить общедоступные изображения карусели TikTok."))?
    } else { vec![] };
    // Refresh OCR alongside freshly fetched visual evidence, even if the linked carousel changed.
    // Text-only actions instead reuse cached original OCR without accessing slides.
    let fresh = known.is_none() || opts.visual;
    let (count, ocr, paths) = if fresh {
        let (r, p) = vision::ocr_stage(&slides).unwrap_or_else(|_| (vision::VisionReport {
            frames: vec![], warnings: vec!["OCR слайдов не выполнен.".into()]
        }, vec![]));
        (slides.len(), r, p)
    } else {
        let (count, r) = known.context("missing carousel evidence")?;
        (count, r, vec![])
    };
    let mut evidence = serde_json::to_value(&ocr)?;
    if send_original { out.original(&slide_document(&evidence, count, false))?; }
    let mut warnings = ocr.warnings.clone();
    if opts.translate && text_analysis::translate_english_ocr(&mut evidence).is_err() {
        warnings.push("Локальный перевод английских надписей не выполнен; сохранён оригинал OCR.".into());
    }
    if opts.translate { out.transcript(&slide_document(&evidence, count, true))?; }
    if opts.visual {
        match vision::describe_stage(ocr.clone(), paths) {
            Ok(r) => {
                for w in &r.warnings {
                    if !warnings.contains(w) { warnings.push(w.clone()); }
                }
                // Add only the observations; original OCR and opt-in translations stay intact.
                if let Some(rows) = evidence["frames"].as_array_mut() {
                    for row in rows {
                        if let Some(f) = r.frames.iter().find(|f| Some(f.timestamp_s) == row["timestamp_s"].as_f64()) {
                            row["observation_ru"] = json!(f.observation_ru);
                            row["interpretation_ru"] = json!(f.interpretation_ru);
                        }
                    }
                }
            }
            Err(_) => warnings.push("Автоматический разбор слайдов недоступен.".into()),
        }
    }
    // Slide numbers are not video timecodes. Use their own key in summaries, reports and captions.
    if let Some(rows) = evidence["frames"].as_array_mut() {
        for row in rows {
            let n = row["timestamp_s"].as_f64().unwrap_or(0.0) as usize;
            if let Some(obj) = row.as_object_mut() { obj.remove("timestamp_s"); obj.insert("slide_number".into(), json!(n)); }
        }
    }
    evidence["warnings"] = json!(warnings);
    if opts.summary {
        // For full analysis, the separate translated OCR document still exists.
        // The summary consumes original slide text + optional visual observations.
        let mut original_evidence = evidence.clone();
        if let Some(rows) = original_evidence["frames"].as_array_mut() {
            for row in rows {
                if let Some(obj) = row.as_object_mut() { obj.remove("ocr_translation_ru"); }
            }
        }
        output_summary(out, &PreparedText { txt: String::new(), is_russian: false, note: None }, &original_evidence, &mut warnings)?;
    }
    let delivered = if opts.visual {
        let mut scenes = format!("Фотокарусель TikTok. Слайдов: {count}.\n\n");
        if let Some(rows) = evidence["frames"].as_array() {
            for f in rows {
                scenes.push_str(&format!("[Слайд {}]\n", f["slide_number"]));
                let mut empty = true;
                for (key, label) in [("ocr_text", "Текст на слайде (OCR)"), ("ocr_translation_ru", "Машинный перевод надписи"),
                                     ("observation_ru", "Наблюдение"), ("interpretation_ru", "Интерпретация")] {
                    if let Some(t) = f[key].as_str() { scenes.push_str(&format!("{label}: {t}\n")); empty = false; }
                }
                if empty { scenes.push_str("Описание недоступно.\n"); }
                scenes.push('\n');
            }
        }
        warnings_out(&mut scenes, &warnings);
        out.scenes(&scenes)?;
        output_frames(&slides, true, out)?
    } else { 0 };
    if opts.report {
        let rows = evidence["frames"].as_array();
        let ct = |k: &str| rows.map_or(0, |v| v.iter().filter(|f| f[k].is_string()).count());
        out.report(&json!({
            "source_kind": "photo_carousel", "source_link": clean_link(input), "duration_seconds": null,
            "slide_count": count, "audio_requested": false, "speech_transcript_applicable": false,
            "russian_transcript_available": null, "slides_with_ocr": ct("ocr_text"),
            "slides_with_machine_translation": ct("ocr_translation_ru"),
            "status": if warnings.is_empty() { "completed" } else { "partial" },
            "warnings": warnings, "vision": evidence, "delivered_keyframes": delivered
        }))?;
    }
    work.close().context("удаление временных изображений")?;
    Ok(fresh.then_some(Original::Slides { count, ocr }))
}

fn run_analysis(input: &str, opts: Options, original: bool, cached: Option<Original>,
                out: &mut dyn Delivery) -> Result<Option<Original>> {
    if photo::is_photo_url(input) { run_slides(input, opts, original, cached, out) }
    else { run_video(input, opts, original, cached, out) }
}

fn run_telegram() -> Result<()> {
    use std::sync::{Arc, Mutex};
    let cache = Arc::new(Mutex::new(TextCache::default()));
    let weak = Arc::downgrade(&cache);
    // Expire idle entries too; no timer per link and no long-held mutex during I/O.
    std::thread::spawn(move || loop {
        std::thread::sleep(std::time::Duration::from_secs(60));
        let Some(cache) = weak.upgrade() else { break };
        let Ok(mut cache) = cache.lock() else { break };
        cache.prune();
    });
    telegram::run_bot(move |input, action, sink| {
        let key = clean_link(input).context("invalid public link")?;
        let (opts, original) = Options::for_action(action);
        let cached = cache.lock().map_err(|_| anyhow::anyhow!("cache unavailable"))?.get(&key);
        if let Some(data) = run_analysis(input, opts, original, cached, sink)? {
            cache.lock().map_err(|_| anyhow::anyhow!("cache unavailable"))?.put(key, data);
        }
        Ok(())
    })
}

fn first_line(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes)
        .lines()
        .next()
        .unwrap_or("")
        .trim()
        .to_owned()
}

fn check_tool(name: &str, flag: &str) -> bool {
    let executable = media::tool_path(name);
    match Command::new(executable).arg(flag).output() {
        Ok(result) if result.status.success() => {
            println!("[OK] {name}: {}", first_line(&result.stdout));
            true
        }
        Ok(result) => {
            println!("[FAIL] {name}: {}", result.status);
            false
        }
        Err(_) => {
            println!("[MISSING] {name}: not available or cannot start");
            false
        }
    }
}

fn help() {
    println!("Transcribe TikTok for ADHD\nUsage:\n  transcribe-tiktok-for-adhd doctor\n  transcribe-tiktok-for-adhd analyze <file-or-tiktok-url> --output <new-dir> [--translate] [--summary] [--frames] [--full]\n  transcribe-tiktok-for-adhd bot");
}

fn main_result() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.as_slice() {
        [] => { help(); Ok(()) }
        [cmd] if cmd == "--help" || cmd == "-h" => { help(); Ok(()) }
        [cmd] if cmd == "--version" || cmd == "-V" => { println!("transcribe-tiktok-for-adhd {}", env!("CARGO_PKG_VERSION")); Ok(()) }
        [cmd] if cmd == "doctor" => {
            let ffmpeg = check_tool("ffmpeg", "-version");
            let ffprobe = check_tool("ffprobe", "-version");
            let downloader = check_tool("yt-dlp", "--version");
            if ffmpeg && ffprobe && downloader { Ok(()) } else { bail!("Missing media tools") }
        }
        [cmd, input, rest @ ..] if cmd == "analyze" => {
            let (path, opts) = parse_options(rest)?;
            fs::create_dir(&path).context("output directory must be new (parent must exist)")?;
            let mut delivery = LocalDelivery { dir: path };
            run_analysis(input, opts, true, None, &mut delivery).map(drop)
        }
        [cmd] if cmd == "bot" => run_telegram(),

        _ => { help(); bail!("Invalid arguments") }
    }
}

fn main() -> ExitCode {
    match main_result() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            // Do not echo low-level remote response bodies or credentials.
            eprintln!("Ошибка: {error}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn version_output() {
        assert_eq!(first_line(b"  ffmpeg version demo\r\nmore details"), "ffmpeg version demo");
    }
    #[test]
    fn empty_output() {
        assert_eq!(first_line(b""), "");
    }
    #[test]
    fn timestamps() {
        assert_eq!(timecode(60.125), "00:01:00.125");
    }
    #[test]
    fn frame_selection() {
        assert_eq!(selected_indices(0, 12), Vec::<usize>::new());
        assert_eq!(selected_indices(4, 12), vec![0, 1, 2, 3]);
        let result = selected_indices(100, 12);
        assert_eq!(result.len(), 12);
        assert_eq!(result[0], 0);
        assert_eq!(result[11], 99);
        assert!(result.windows(2).all(|pair| pair[0] < pair[1]));
    }
    #[test]
    fn only_requested_outputs() {
        let args = |s: &str| s.split_whitespace().map(str::to_owned).collect::<Vec<_>>();
        let (_, d) = parse_options(&args("--output new")).unwrap();
        assert_eq!(d, Options::default());
        let (_, s) = parse_options(&args("--summary --output new --frames")).unwrap();
        assert!(s.summary && s.visual && !s.translate && !s.report);
        let (_, full) = parse_options(&args("--output new --full")).unwrap();
        assert_eq!(full, Options::full());
        for a in ["--frames", "--output --frames", "--output x --output y", "--output x --video"] {
            assert!(parse_options(&args(a)).is_err());
        }
    }
    #[test]
    fn cache_drops_expired_and_oldest() {
        let mut c = TextCache::default();
        for n in 0..=CACHE_LIMIT {
            c.put(n.to_string(), Original::Slides { count: n, ocr: Default::default() });
        }
        assert_eq!(c.0.len(), CACHE_LIMIT);
        assert!(c.get("0").is_none());
        assert!(c.get("1").is_some());
        // Construct an expired entry without relying on process uptime.
        if let Some(at) = std::time::Instant::now().checked_sub(CACHE_TTL) {
            c.0.front_mut().unwrap().1 = at;
            assert!(c.get("1").is_none());
        }
    }
    #[test]
    fn front_to_back_cached_summary_only_never_downloads_or_sends_original() {
        struct Sink(Vec<&'static str>);
        impl Delivery for Sink {
            fn original(&mut self, _: &str) -> Result<()> { panic!("unexpected original") }
            fn transcript(&mut self, _: &str) -> Result<()> { panic!("unexpected translation") }
            fn summary(&mut self, _: &str) -> Result<()> { self.0.push("summary"); Ok(()) }
            fn scenes(&mut self, _: &str) -> Result<()> { panic!("unexpected scenes") }
            fn photo(&mut self, _: &Path, _: &str, _: usize) -> Result<()> { panic!("unexpected media") }
            fn report(&mut self, _: &serde_json::Value) -> Result<()> { panic!("unexpected report") }
        }
        let cached = Original::Speech(Speech { raw: None, duration_s: 2., audio_present: false });
        let (opts, original) = Options::for_action(telegram::Action::Summary);
        let mut sink = Sink(vec![]);
        assert!(run_analysis("does-not-exist.mp4", opts, original, Some(cached), &mut sink).unwrap().is_none());
        assert_eq!(sink.0, ["summary"]);
    }

}
