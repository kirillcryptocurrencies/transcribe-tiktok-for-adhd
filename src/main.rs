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

/// Photo posts are not videos: slide numbers are never represented as timecodes.
/// Only the public image assets are fetched; no accompanying audio is requested.
fn run_photo_analysis(input: &str, delivery: &mut dyn Delivery) -> Result<()> {
    let workspace = tempfile::Builder::new().prefix("tta-job-").tempdir()?;
    let slides = photo::prepare_photo(input, workspace.path())
        .map_err(|_| anyhow::anyhow!("Не удалось получить общедоступные изображения карусели TikTok."))?;
    let notice = "Это фотокарусель; аудиодорожка не загружалась.";
    let (ocr, paths) = match vision::ocr_stage(&slides) {
        Ok(v) => v,
        Err(_) => (vision::VisionReport {
            frames: vec![],
            warnings: vec!["OCR слайдов не выполнен.".into()],
        }, vec![]),
    };
    let mut original_evidence=serde_json::to_value(&ocr)?;
    // The first user-visible document is the original OCR, not a fictional speech transcript.
    let mut original_text=format!("{notice} Оригинальные надписи со слайдов (OCR):\n\n");
    if let Some(frames) = original_evidence["frames"].as_array() {
        for frame in frames {
            let number=frame["timestamp_s"].as_f64().unwrap_or(0.0) as usize;
            original_text.push_str(&format!("[Слайд {number}]\n{}\n\n", frame["ocr_text"].as_str().unwrap_or("Текст не распознан.")));
        }
    }
    delivery.original(&original_text)?;
    let mut warnings = Vec::new();
    if text_analysis::translate_english_ocr(&mut original_evidence).is_err() {
        warnings.push("Локальный перевод английских надписей не выполнен; сохранён оригинал OCR.".into());
    }
    let mut russian_text=format!("{notice} Русская версия надписей (машинный перевод явно английского текста, оригинал OCR сохранён отдельно):\n\n");
    if let Some(frames) = original_evidence["frames"].as_array() {
        for frame in frames {
            let number=frame["timestamp_s"].as_f64().unwrap_or(0.0) as usize;
            let text = frame["ocr_translation_ru"].as_str().or_else(|| frame["ocr_text"].as_str()).unwrap_or("Текст не распознан.");
            let label=if frame["ocr_translation_ru"].is_string() { "Машинный перевод" } else { "Оригинал OCR / без перевода" };
            russian_text.push_str(&format!("[Слайд {number}: {label}]\n{text}\n\n"));
        }
    }
    delivery.transcript(&russian_text)?;
    let transcript = PreparedText { txt: "".into(), is_russian: true, note: None };
    let vision = match vision::describe_stage(ocr, paths) {
        Ok(v) => v,
        Err(_) => vision::VisionReport {
            frames: vec![],
            warnings: vec!["Автоматический разбор слайдов недоступен.".into()],
        }
    };
    for warning in &vision.warnings {
        if warning.contains("Описания модели относятся только") {
            warnings.push("Модель описывает до 8 выбранных слайдов; детали и числа могут быть ошибочны.".into());
        } else {
            warnings.push(warning.clone());
        }
    }
    let mut evidence = serde_json::to_value(&vision)?;
    // Join the independently delivered OCR translations by exact slide number.
    if let (Some(new),Some(old)) = (evidence["frames"].as_array_mut(), original_evidence["frames"].as_array()) {
        for frame in new {
            if let Some(value) = old.iter().find(|f| f["timestamp_s"] == frame["timestamp_s"]).and_then(|f|f["ocr_translation_ru"].as_str()) {
                frame["ocr_translation_ru"] = json!(value);
            }
        }
    }
    let mut scenes = format!("Фотокарусель TikTok. Слайдов: {}.\n\n", slides.len());
    if let Some(frames) = evidence["frames"].as_array_mut() {
        for frame in frames {
            let number = frame.get("timestamp_s").and_then(|v| v.as_f64()).unwrap_or(0.0) as usize;
            if let Some(obj) = frame.as_object_mut() {
                obj.remove("timestamp_s");
                obj.insert("slide_number".into(), json!(number));
            }
            scenes.push_str(&format!("[Слайд {number}]\n"));
            for (key, label) in [
                ("ocr_text", "Текст на слайде (OCR)"),
                ("ocr_translation_ru", "Машинный перевод надписи"),
                ("observation_ru", "Наблюдение"),
                ("interpretation_ru", "Интерпретация")
            ] {
                if let Some(t) = frame[key].as_str() {
                    scenes.push_str(&format!("{label}: {t}\n"));
                }
            }
            if frame["ocr_text"].is_null() && frame["observation_ru"].is_null() && frame["interpretation_ru"].is_null() {
                scenes.push_str("Описание недоступно.\n");
            }
            scenes.push('\n');
        }
    }
    if !warnings.is_empty() {
        scenes.push_str("Ограничения и предупреждения:\n");
        for warning in &warnings { scenes.push_str(&format!("- {warning}\n")); }
    }
    evidence["warnings"] = json!(warnings);
    let summary = text_analysis::summarize(&transcript, &evidence)
        .unwrap_or_else(|_| "Автоматическая выжимка недоступна. Смотрите разбор слайдов.".into());
    delivery.summary(&summary)?;
    delivery.scenes(&scenes)?;
    let indices = selected_indices(slides.len(), 12);
    for (number, index) in indices.iter().enumerate() {
        let (slide, path) = &slides[*index];
        delivery.photo(path, &format!("Слайд {}", *slide as usize), number + 1)?;
    }
    let source_link = url::Url::parse(input).ok().map(|mut link| {
        link.set_query(None); link.set_fragment(None); link.to_string()
    });
    let ocr_count=evidence["frames"].as_array().map(|frames|frames.iter().filter(|f| f["ocr_text"].is_string()).count()).unwrap_or(0);
    let translated_count=evidence["frames"].as_array().map(|frames|frames.iter().filter(|f| f["ocr_translation_ru"].is_string()).count()).unwrap_or(0);
    delivery.report(&json!({
        "source_kind": "photo_carousel",
        "source_link": source_link,
        "duration_seconds": null,
        "slide_count": slides.len(),
        "audio_requested": false,
        "speech_transcript_applicable": false,
        "russian_transcript_available": null,
        "slides_with_ocr": ocr_count,
        "slides_with_machine_translation": translated_count,
        "status": if warnings.is_empty() { "completed" } else { "partial" },
        "warnings": warnings,
        "vision": evidence,
        "delivered_keyframes": indices.len(),
    }))?;
    workspace.close().context("удаление временных изображений")?;
    Ok(())
}

fn run_analysis(input: &str, delivery: &mut dyn Delivery) -> Result<()> {
    if photo::is_photo_url(input) { return run_photo_analysis(input, delivery); }
    // All downloaded material and temporary media belong to this fresh job directory.
    // TempDir removes it even when a processing stage fails. Local caller inputs are read-only.
    let workspace = tempfile::Builder::new().prefix("tta-job-").tempdir()?;
    let prepared = media::prepare_audio(input, workspace.path()).map_err(|error| {
        if error.chain().any(|cause| {
            let message = cause.to_string();
            message.contains("30:00") || message.contains("30 минут")
        }) {
            anyhow::anyhow!("Ролик превышает лимит 30 минут или его длительность не удалось подтвердить.")
        } else {
            anyhow::anyhow!("Не удалось подготовить видео и аудио. Проверьте доступность ролика, путь к файлу и media tools через doctor.")
        }
    })?;
    let mut warnings = Vec::<String>::new();
    let mut speech_ok = true;
    let raw = if let Some(ref audio) = prepared.audio {
        match asr::transcribe(audio) {
            Ok(raw) => Some(raw),
            Err(_) => {
                speech_ok = false;
                warnings.push("Распознавание речи недоступно или завершилось ошибкой.".into());
                None
            }
        }
    } else { None };
    let original = match &raw {
        Some(raw) => text_analysis::original_transcript(raw),
        None if prepared.audio.is_none() => "В видео нет звуковой дорожки.\n".into(),
        None => "Распознавание речи не выполнено. Это не означает, что ролик без речи.".into(),
    };
    // Deliver ASR evidence immediately, before potentially slow translation.
    delivery.original(&original)?;
    let transcript = match &raw {
        Some(raw) => match text_analysis::prepare_transcript(raw) {
            Ok(text) => text,
            Err(_) => {
                speech_ok = false;
                warnings.push("Не удалось подготовить русский транскрипт.".into());
                PreparedText { txt: "Не удалось подготовить транскрипт. Результат недоступен.".into(), is_russian: false, note: Some("Ошибка подготовки текста.".into()) }
            }
        },
        None if prepared.audio.is_none() => PreparedText {
            txt: "В видео нет звуковой дорожки.\n".into(),
            is_russian: true,
            note: None,
        },
        None => PreparedText {
            txt: original,
            is_russian: false,
            note: Some("Ошибка распознавания речи.".into()),
        }
    };
    if !transcript.is_russian {
        speech_ok = false;
        warnings.push("Русский транскрипт не полностью доступен.".into());
    }
    if let Some(ref note) = transcript.note {
        warnings.push(note.clone());
    }
    // The Russian transcript is the second result, before visual analysis starts.
    delivery.transcript(&transcript.txt)?;

    // Delay the frame pass until the full transcript has already been delivered.
    let frames = match media::frames_for(&prepared, workspace.path()) {
        Ok(frames) => frames,
        Err(_) => {
            warnings.push("Не удалось извлечь кадры.".into());
            Vec::new()
        }
    };
    let vision = match vision::analyze(&frames) {
        Ok(value) => value,
        Err(_) => {
            warnings.push("Автоматический разбор кадров не выполнен.".into());
            vision::VisionReport {
                frames: vec![],
                warnings: vec!["Разбор кадров недоступен; представлены только реальные кадры.".into()],
            }
        }
    };
    warnings.extend(vision.warnings.iter().cloned());
    let visual_json = serde_json::to_value(&vision)?;
    let summary = match text_analysis::summarize(&transcript, &visual_json) {
        Ok(text) => text,
        Err(_) => {
            warnings.push("Сервис выжимки недоступен.".into());
            "Автоматическая выжимка недоступна. Смотрите транскрипт и реальные кадры.".into()
        }
    };
    delivery.summary(&summary)?;

    let mut scenes = format!(
        "Длительность: {}\nИсследовано кадров: {}\n\n",
        timecode(prepared.duration_s),
        vision.frames.len()
    );
    for frame in &vision.frames {
        scenes.push_str(&format!("[{}]\n", timecode(frame.timestamp_s)));
        if let Some(ref text) = frame.ocr_text {
            scenes.push_str(&format!("Текст в кадре (OCR): {text}\n"));
        }
        if let Some(ref observation) = frame.observation_ru {
            scenes.push_str(&format!("Наблюдение: {observation}\n"));
        }
        if let Some(ref interpretation) = frame.interpretation_ru {
            scenes.push_str(&format!("Интерпретация: {interpretation}\n"));
        }
        if frame.ocr_text.is_none() && frame.observation_ru.is_none() && frame.interpretation_ru.is_none() {
            scenes.push_str("Описание недоступно.\n");
        }
        scenes.push('\n');
    }
    if !warnings.is_empty() {
        scenes.push_str("Ограничения и предупреждения:\n");
        for warning in &warnings {
            scenes.push_str(&format!("- {warning}\n"));
        }
    }
    delivery.scenes(&scenes)?;
    let indices = selected_indices(frames.len(), 12);
    for (number, index) in indices.iter().enumerate() {
        let (timestamp, path) = &frames[*index];
        delivery.photo(path, &format!("Кадр {}", timecode(*timestamp)), number + 1)?;
    }
    let source_link = if media::validate_tiktok_url(input).is_ok() {
        url::Url::parse(input).ok().map(|mut link| {
            link.set_query(None);
            link.set_fragment(None);
            link.to_string()
        })
    } else {
        None
    };
    delivery.report(&json!({
        "source_link": source_link,
        "source_kind": "video",
        "duration_seconds": prepared.duration_s,
        "audio_present": prepared.audio.is_some(),
        "detected_source_language": raw.as_ref().map(|t| t.language.clone()),
        "russian_transcript_available": speech_ok,
        "status": if warnings.is_empty() { "completed" } else { "partial" },
        "warnings": warnings,
        "vision": visual_json,
        "delivered_keyframes": indices.len(),
    }))?;
    workspace.close().context("удаление временных файлов")?;
    Ok(())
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
    println!("Transcribe TikTok for ADHD\nUsage:\n  transcribe-tiktok-for-adhd doctor\n  transcribe-tiktok-for-adhd analyze <file-or-tiktok-url> --output <new-dir>\n  transcribe-tiktok-for-adhd bot");
}

fn main_result() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.as_slice() {
        [] => { help(); Ok(()) }
        [cmd] if cmd == "--help" || cmd == "-h" => { help(); Ok(()) }
        [cmd] if cmd == "doctor" => {
            let ffmpeg = check_tool("ffmpeg", "-version");
            let ffprobe = check_tool("ffprobe", "-version");
            let downloader = check_tool("yt-dlp", "--version");
            if ffmpeg && ffprobe && downloader { Ok(()) } else { bail!("Missing media tools") }
        }
        [cmd, input, flag, output] if cmd == "analyze" && flag == "--output" => {
            let path = PathBuf::from(output);
            fs::create_dir(&path).context("output directory must be new (parent must exist)")?;
            let mut delivery = LocalDelivery { dir: path };
            run_analysis(input, &mut delivery)
        }
        [cmd] if cmd == "bot" => telegram::run_bot(|input, sink| run_analysis(input, sink)),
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
}
