//! Local ASR adapters. Inference never downloads a model or sends audio out.
//! TinyASR is installed by scripts/asr_setup.py; whisper.cpp is opt-in.
use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Serialize};
use std::env;
use std::ffi::OsString;
use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Transcript {
    pub language: String,
    pub segments: Vec<Segment>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Segment {
    pub start: f64,
    pub end: f64,
    pub text: String,
}

const LIMIT_BYTES: u64 = 8 * 1024 * 1024;
const WORKER: &str = include_str!("../scripts/asr_worker.py");

fn setting(key: &str, fallback: &str) -> String {
    env::var(key).unwrap_or_else(|_| fallback.to_owned())
}

fn config_path(key: &str, fallback: PathBuf) -> PathBuf {
    env::var_os(key).map(PathBuf::from).unwrap_or(fallback)
}

fn bounded_read(path: &Path) -> Result<Vec<u8>> {
    ensure!(fs::metadata(path)?.len() <= LIMIT_BYTES, "ASR output too large");
    let mut bytes = vec![];
    File::open(path)?.take(LIMIT_BYTES + 1).read_to_end(&mut bytes)?;
    ensure!(bytes.len() as u64 <= LIMIT_BYTES, "ASR output too large");
    Ok(bytes)
}

// File-backed stdout avoids pipe deadlock on long recordings. One worker
// process only (no shell). Never forward ambient API or Telegram credentials.
fn run(mut cmd: Command, dir: &Path) -> Result<Vec<u8>> {
    let output_path = dir.join("stdout");
    let error_path = dir.join("stderr");
    cmd.env_clear();
    for var in ["PATH", "SystemRoot", "WINDIR", "HOME", "USERPROFILE", "APPDATA",
                "LOCALAPPDATA", "TMP", "TEMP", "TMPDIR", "LANG", "LC_ALL"] {
        if let Some(value) = env::var_os(var) { cmd.env(var, value); }
    }
    let mut child = cmd.stdin(Stdio::null()).stdout(File::create(&output_path)?)
        .stderr(File::create(&error_path)?).spawn()
        .context("could not launch ASR; run python scripts/asr_setup.py or configure your local provider")?;
    let started = Instant::now();
    loop {
        if let Some(code) = child.try_wait()? {
            if !code.success() {
                let mut err = vec![];
                File::open(&error_path)?.take(1024).read_to_end(&mut err)?;
                bail!("local ASR failed ({code}): {}", String::from_utf8_lossy(&err).trim());
            }
            break;
        }
        let oversized = fs::metadata(&output_path)?.len() > LIMIT_BYTES
            || fs::metadata(&error_path)?.len() > LIMIT_BYTES;
        if oversized || started.elapsed() > Duration::from_secs(60 * 60) {
            let _ = child.kill();
            let _ = child.wait();
            bail!("ASR worker exceeded time or output limit");
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    bounded_read(&output_path)
}

fn validate(t: Transcript) -> Result<Transcript> {
    ensure!(!t.language.trim().is_empty(), "invalid ASR language");
    let mut last = 0.0;
    for s in &t.segments {
        ensure!(s.start.is_finite() && s.end.is_finite() && s.start >= last &&
            s.end >= s.start && s.end <= 1801.0, "invalid ASR timestamp");
        ensure!(!s.text.trim().is_empty(), "ASR emitted an empty segment");
        last = s.start;
    }
    Ok(t)
}

#[derive(Deserialize)]
struct WhisperOutput { result: WhisperResult, transcription: Vec<WhisperSegment> }
#[derive(Deserialize)]
struct WhisperResult { language: String }
#[derive(Deserialize)]
struct WhisperSegment { offsets: WhisperOffsets, text: String }
#[derive(Deserialize)]
struct WhisperOffsets { from: u64, to: u64 }

fn parse_whisper(data: &[u8]) -> Result<Transcript> {
    let w: WhisperOutput = serde_json::from_slice(data)?;
    let segments = w.transcription.into_iter().filter_map(|s| {
        let text = s.text.trim().to_owned();
        if text.is_empty() || text.eq_ignore_ascii_case("[BLANK_AUDIO]") { return None; }
        Some(Segment { start: s.offsets.from as f64 / 1000.0,
                       end: s.offsets.to as f64 / 1000.0, text })
    }).collect();
    validate(Transcript {language: w.result.language, segments})
}

pub fn transcribe(audio: &Path) -> Result<Transcript> {
    ensure!(audio.is_file(), "expected an existing local WAV file");
    let audio = fs::canonicalize(audio)?;
    let dir = tempfile::tempdir()?;
    let language = setting("TTA_ASR_LANGUAGE", "auto");
    match setting("TTA_ASR_BACKEND", "tinyasr").as_str() {
        "tinyasr" => {
            let root = config_path("TTA_ASR_ROOT", env::current_dir()?);
            let default_python = root.join(if cfg!(windows) { "target/asr_venv/Scripts/python.exe" }
                                          else { "target/asr_venv/bin/python" });
            let python = config_path("TTA_ASR_PYTHON", default_python);
            let cache = config_path("TTA_ASR_CACHE", root.join(".cache/asr_models"));
            let mut cmd = Command::new(python);
            cmd.args(["-I", "-c", WORKER, "--audio"]).arg(audio)
                .arg("--cache").arg(cache)
                .arg("--model").arg(setting("TTA_ASR_MODEL", "en-ru-uk"))
                .arg("--language").arg(language);
            let bytes = run(cmd, dir.path())?;
            validate(serde_json::from_slice(&bytes).context("invalid TinyASR response")?)
        }
        "whisper-cpp" => {
            let model = PathBuf::from(env::var_os("TTA_WHISPER_MODEL")
                .context("TTA_WHISPER_MODEL must point to a local GGML model")?);
            ensure!(model.is_file(), "local whisper.cpp model does not exist");
            let bin = env::var_os("TTA_WHISPER_BIN").unwrap_or_else(|| OsString::from("whisper-cli"));
            let prefix = dir.path().join("result");
            let mut cmd = Command::new(bin);
            cmd.arg("-m").arg(model).arg("-f").arg(audio)
                .arg("-l").arg(language).args(["-ng", "-t", "2", "-np", "-oj", "-of"]).arg(&prefix);
            run(cmd, dir.path())?;
            parse_whisper(&bounded_read(&prefix.with_extension("json"))?)
        }
        _ => bail!("unknown ASR backend (choose tinyasr or whisper-cpp)"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn whisper_converts_millisecond_offsets() {
        let t = parse_whisper(br#"{"result":{"language":"en"},"transcription":[{"offsets":{"from":100,"to":840},"text":" speech"},{"offsets":{"from":840,"to":910},"text":"[BLANK_AUDIO]"}]}"#).unwrap();
        assert_eq!(t.language, "en");
        assert_eq!((t.segments[0].start, t.segments[0].end), (0.1, 0.84));
        assert_eq!(t.segments.len(), 1);
    }
    #[test]
    fn invalid_timestamps_are_rejected() {
        let t = Transcript { language: "en".into(), segments: vec![Segment {
            start: 5.0, end: 4.0, text: "sample".into(),
        }] };
        assert!(validate(t).is_err());
    }
    #[test]
    fn silence_is_an_empty_transcript() {
        let t: Transcript = serde_json::from_slice(br#"{"language":"und","segments":[]}"#).unwrap();
        assert!(validate(t).unwrap().segments.is_empty());
    }
}
