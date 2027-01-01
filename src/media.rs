//! Local media preparation. The caller owns a fresh per-job temporary directory.
//! Only private, authorized jobs should run until a network/process sandbox is deployed.
use anyhow::{anyhow, bail, ensure, Context, Result};
use serde_json::Value;
use std::fs;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};
use url::Url;

pub const MAX_DURATION_S: f64 = 1800.0;
const MAX_INPUT_BYTES: u64 = 512 * 1024 * 1024;
const MAX_FRAMES: usize = 72;
const FORMAT_LIST: &str = "mov,mp4,m4a,3gp,3g2,mj2,matroska,webm,avi";
#[allow(dead_code)]
#[derive(Debug)]
pub struct Prepared {
    pub duration_s: f64,
    pub audio: Option<PathBuf>,
    /// Seconds relative to the beginning of the video stream and the matching image.
    pub frames: Vec<(f64, PathBuf)>,
}

/// Override an executable with FFMPEG_BIN / FFPROBE_BIN / YTDLP_BIN.
/// Next try the project-local installation, then the operator's PATH.
pub fn tool_path(name: &str) -> PathBuf {
    let key = match name {
        "ffmpeg" => "FFMPEG_BIN",
        "ffprobe" => "FFPROBE_BIN",
        "yt-dlp" => "YTDLP_BIN",
        _ => return name.into(),
    };
    if let Some(p) = std::env::var_os(key).filter(|p| !p.is_empty()) {
        return PathBuf::from(p);
    }
    let file = format!("{name}{}", std::env::consts::EXE_SUFFIX);
    let local = Path::new(env!("CARGO_MANIFEST_DIR")).join("tools/media_bin").join(file);
    if local.is_file() { local } else { PathBuf::from(name) }
}

fn clean_link(input: &str) -> Result<String> {
    ensure!(input.len() <= 4096 && !input.bytes().any(|c| c <= 0x20 || c == b'\\' || c == 127), "Некорректная ссылка");
    let mut u = Url::parse(input).context("Нужна полная HTTPS-ссылка TikTok")?;
    ensure!(u.scheme() == "https" && u.username().is_empty() && u.password().is_none() && u.port().is_none(), "Разрешены только HTTPS-ссылки TikTok без логина и нестандартного порта");
    let bare = u.host_str() == Some("tiktok.com");
    let host = u.host_str().unwrap_or("");
    let path: Vec<_> = u.path().trim_end_matches('/').split('/').skip(1).collect();
    let code = |s: &str| (3..=128).contains(&s.len()) && s.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_');
    let ok = match (host, path.as_slice()) {
        ("vt.tiktok.com" | "vm.tiktok.com", [s]) => code(s),
        ("www.tiktok.com" | "tiktok.com", ["t", s]) => code(s),
        ("www.tiktok.com" | "tiktok.com", [user, "video", id]) =>
            user.starts_with('@') && user.len() > 1 && user.len() <= 129 &&
            user[1..].bytes().all(|c| c.is_ascii_alphanumeric() || b"._-".contains(&c)) &&
            (1..=24).contains(&id.len()) && id.bytes().all(|c| c.is_ascii_digit()),
        _ => false,
    };
    ensure!(ok, "Нужна ссылка на один ролик TikTok (не профиль, плейлист или эфир)");
    // Strip referral/tracking parameters, and do not forward arbitrary query strings.
    u.set_query(None);
    u.set_fragment(None);
    if bare { u.set_host(Some("www.tiktok.com"))?; }
    Ok(u.to_string())
}

pub fn validate_tiktok_url(input: &str) -> Result<()> {
    if crate::photo::is_photo_url(input) { Ok(()) } else { clean_link(input).map(drop) }
}

// Drain both pipes concurrently. Never buffer arbitrarily large logs in memory.
fn capture(mut pipe: impl Read + Send + 'static) -> thread::JoinHandle<io::Result<Vec<u8>>> {
    thread::spawn(move || {
        let mut saved = Vec::new();
        let mut buf = [0; 8192];
        loop {
            let n = pipe.read(&mut buf)?;
            if n == 0 { break; }
            let keep = n.min((1024usize * 1024).saturating_sub(saved.len()));
            saved.extend_from_slice(&buf[..keep]);
        }
        Ok(saved)
    })
}

fn run(name: &str, cmd: &mut Command, seconds: u64, watch: Option<&Path>) -> Result<(Vec<u8>, Vec<u8>)> {
    let start = Instant::now();
    let mut child = cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped())
        .spawn().with_context(|| format!("Не удалось запустить {name}. Проверьте установку программы"))?;
    let out = capture(child.stdout.take().unwrap());
    let err = capture(child.stderr.take().unwrap());
    let status = loop {
        if let Some(exit) = child.try_wait()? { break exit; }
        let oversized = watch.is_some_and(|p| fs::read_dir(p).into_iter().flatten().flatten()
            .filter_map(|e| e.metadata().ok()).map(|m| m.len()).sum::<u64>() > MAX_INPUT_BYTES);
        if start.elapsed() >= Duration::from_secs(seconds) || oversized {
            let _ = child.kill();
            let _ = child.wait();
            bail!("{name}: превышено ограничение времени или размера");
        }
        thread::sleep(Duration::from_millis(100));
    };
    let stdout = out.join().map_err(|_| anyhow!("stdout reader failed"))??;
    let stderr = err.join().map_err(|_| anyhow!("stderr reader failed"))??;
    ensure!(status.success(), "{name}: обработка не удалась ({status}); проверьте доступность ролика и формат файла");
    Ok((stdout, stderr))
}

fn check_duration(n: f64) -> Result<f64> {
    ensure!(n.is_finite() && n > 0.0 && n <= MAX_DURATION_S, "Длительность должна быть известна и не превышать 30:00");
    Ok(n)
}

fn download(input: &str, work: &Path) -> Result<PathBuf> {
    let link = clean_link(input)?;
    let mut cmd = Command::new(tool_path("yt-dlp"));
    cmd.current_dir(work).args(["--ignore-config", "--no-plugin-dirs", "--no-cache-dir",
        "--no-playlist", "--no-progress", "--no-warnings", "--use-extractors", "^tiktok$,^vm[.]tiktok$",
        "--socket-timeout", "15", "--retries", "1", "--extractor-retries", "1",
        // No HLS, manifests, external downloaders or stream merging; request one self-contained file.
        "--format", "best[protocol=https][vcodec!=none]/bestvideo[protocol=https]",
        "--fixup", "never", "--max-filesize", "512M", "--match-filters", "!is_live & duration<=1800",
        "--output", "source.media", "--", &link]);
    run("yt-dlp", &mut cmd, 300, Some(work))?;
    let p = work.join("source.media");
    ensure!(p.is_file(), "Видео недоступно либо превышает лимит 30 минут / 512 МиБ");
    Ok(p)
}

#[derive(Debug)]
struct Info { duration: f64, has_audio: bool }
fn finite_number(v: &Value) -> Option<f64> {
    v.as_f64().or_else(|| v.as_str()?.parse().ok()).filter(|n: &f64| n.is_finite())
}

fn info(v: &Value) -> Result<Info> {
    let streams = v["streams"].as_array().context("Нет информации о потоках")?;
    let video = streams.iter().find(|s| s["codec_type"] == "video").context("Видеопоток не найден")?;
    let (w,h) = (video["width"].as_u64().unwrap_or(0), video["height"].as_u64().unwrap_or(0));
    ensure!((1..=8192).contains(&w) && (1..=8192).contains(&h) && w*h <= 33_554_432, "Недопустимый размер кадра");
    let mut durations: Vec<f64> = streams.iter().filter(|s| s["codec_type"] == "video" || s["codec_type"] == "audio")
        .filter_map(|s| finite_number(&s["duration"])).collect();
    durations.extend(finite_number(&v["format"]["duration"]));
    let duration = durations.into_iter().reduce(f64::max).context("Длительность неизвестна")?;
    Ok(Info { duration: check_duration(duration)?, has_audio: streams.iter().any(|s| s["codec_type"] == "audio") })
}

fn ff_input(c: &mut Command, path: &Path) {
    c.args(["-protocol_whitelist", "file", "-format_whitelist", FORMAT_LIST, "-threads", "2", "-i"]).arg(path);
}

fn probe(path: &Path) -> Result<Info> {
    let mut cmd = Command::new(tool_path("ffprobe"));
    cmd.args(["-v","error","-show_entries","format=duration:stream=codec_type,width,height,duration","-of","json"]);
    ff_input(&mut cmd, path);
    let (out, _) = run("ffprobe", &mut cmd, 25, None)?;
    info(&serde_json::from_slice(&out).context("Некорректный ответ ffprobe")?)
}

fn ffmpeg(path: &Path, log: &str) -> Command {
    let mut c = Command::new(tool_path("ffmpeg"));
    c.args(["-hide_banner", "-nostdin", "-nostats", "-n", "-loglevel", log, "-filter_threads", "2"]);
    ff_input(&mut c, path);
    c
}

fn extract_frames(path: &Path, work: &Path, duration: f64) -> Result<Vec<(f64,PathBuf)>> {
    // At least one representative every gap seconds, with an earlier one on
    // scene change. The half-gap lower bound prevents a flashing clip creating
    // an unbounded number of frames. showinfo supplies actual selected PTS.
    let gap = (duration / 34.0).max(1.0);
    let min_gap = gap / 2.0;
    let filter = format!(
        "setpts=PTS-STARTPTS,scale=w='min(iw,768)':h='min(ih,768)':force_original_aspect_ratio=decrease,select='isnan(prev_selected_t)+gte(t-prev_selected_t,{gap:.7})+gte(t-prev_selected_t,{min_gap:.7})*gt(scene,0.28)',showinfo=checksum=0");
    let mut c = ffmpeg(path, "info");
    c.current_dir(work).args(["-map","0:v:0","-an","-sn","-dn","-vf",&filter,
        "-fps_mode","vfr","-t","1800","-frames:v",&MAX_FRAMES.to_string(),"-threads","2","-q:v","4","frame-%03d.jpg"]);
    let (_, err) = run("ffmpeg (кадры)", &mut c, 600, None)?;
    let lines = String::from_utf8_lossy(&err);
    let times = lines.lines().filter(|line| line.contains("Parsed_showinfo"))
        .filter_map(|line| line.split_once("pts_time:")?.1.split_whitespace().next()?.parse::<f64>().ok())
        .filter(|t| t.is_finite() && *t >= 0.0);
    let mut frames = Vec::new();
    for (i,t) in times.enumerate().take(MAX_FRAMES) {
        let frame = work.join(format!("frame-{:03}.jpg",i+1));
        if frame.is_file() { frames.push((t, frame)); }
    }
    ensure!(!frames.is_empty(), "Не удалось извлечь кадры с таймкодами");
    Ok(frames)
}

#[derive(Debug)]
pub struct PreparedAudio {
    pub duration_s: f64,
    pub audio: Option<PathBuf>,
    source: PathBuf,
}

/// Complete only ingestion and the audio stage. The caller can send the
/// transcript before spending CPU on frame extraction.
pub fn prepare_audio(input: &str, work: &Path) -> Result<PreparedAudio> {
    let work = work.canonicalize().context("Нужна существующая временная папка")?;
    ensure!(fs::read_dir(&work)?.next().is_none(), "Нужна пустая папка для новой задачи");
    let source = if input.contains("://") { download(input, &work)? } else { PathBuf::from(input) };
    let source = source.canonicalize().context("Входной файл не найден")?;
    let meta = fs::metadata(&source)?;
    ensure!(meta.is_file() && (1..=MAX_INPUT_BYTES).contains(&meta.len()), "Входной файл пуст или превышает 512 МиБ");
    let info = probe(&source)?;
    let audio = if info.has_audio {
        let path = work.join("speech.wav");
        let mut c = ffmpeg(&source, "error");
        c.args(["-map","0:a:0","-vn","-sn","-dn","-ar","16000","-ac","1","-c:a","pcm_s16le","-t","1800","-f","wav"]).arg(&path);
        run("ffmpeg (аудио)", &mut c, 300, None)?;
        ensure!(path.is_file(), "Аудиофайл не создан");
        Some(path)
    } else { None };
    Ok(PreparedAudio { duration_s: info.duration, audio, source })
}

pub fn frames_for(input: &PreparedAudio, work: &Path) -> Result<Vec<(f64, PathBuf)>> {
    extract_frames(&input.source, &work.canonicalize()?, input.duration_s)
}

#[allow(dead_code)]
pub fn prepare(input: &str, work: &Path) -> Result<Prepared> {
    let a = prepare_audio(input, work)?;
    let frames = frames_for(&a, work)?;
    Ok(Prepared { duration_s: a.duration_s, frames, audio: a.audio })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn accepts_links() {
        for s in ["https://www.tiktok.com/@demo/video/123","https://vt.tiktok.com/AbC123/",
                  "https://vm.tiktok.com/AbC123","https://www.tiktok.com/t/abc/?q=1"] {
            assert!(validate_tiktok_url(s).is_ok(), "{s}");
        }
        assert_eq!(clean_link("https://tiktok.com/@test/video/123?x=5#t").unwrap(),
                   "https://www.tiktok.com/@test/video/123");
    }
    #[test] fn rejects_non_video_sources() {
        for s in ["file:///tmp/clip", "https://example.com/@u/video/42", "https://www.tiktok.com/user",
                  "https://user@www.tiktok.com/@u/video/42", "http://www.tiktok.com/@u/video/42",
                  "https://www.tiktok.com:8443/@u/video/42", "https://www.tiktok.com.evil.example/@u/video/42"] {
            assert!(validate_tiktok_url(s).is_err(), "{s}");
        }
    }
    #[test] fn duration_boundary() {
        assert!(check_duration(1800.0).is_ok());
        for v in [0.0, -1.0, 1800.01, f64::NAN, f64::INFINITY] { assert!(check_duration(v).is_err()); }
    }
    #[test] fn silent_stream_and_bounds() {
        let mut v = serde_json::json!({"streams":[{"codec_type":"video","width":320,"height":200}],"format":{"duration":"2.75"}});
        assert!(!info(&v).unwrap().has_audio);
        v["streams"][0]["duration"] = serde_json::json!("1801");
        assert!(info(&v).is_err());
    }
}


#[cfg(test)]
mod tool_smoke {
    use super::*;
    #[test]
    #[ignore = "requires local ffmpeg and ffprobe binaries"]
    fn real_media_and_duration_boundary() -> Result<()> {
        let fixtures = tempfile::tempdir()?;
        let source = fixtures.path().join("input with spaces.mp4");
        let mut c = Command::new(tool_path("ffmpeg"));
        c.args(["-v","error","-nostdin","-f","lavfi","-i","testsrc2=s=128x72:r=5:d=3",
            "-f","lavfi","-i","anullsrc=r=16000:cl=mono","-t","3","-c:v","mpeg4","-c:a","aac"]).arg(&source);
        run("fixture generator", &mut c, 30, None)?;
        let job = tempfile::tempdir()?;
        let a = prepare_audio(source.to_str().context("test path")?, job.path())?;
        ensure!((a.duration_s-3.0).abs()<0.1, "unexpected duration");
        ensure!(a.audio.as_ref().is_some_and(|p| p.is_file()), "no audio produced");
        let frames=frames_for(&a, job.path())?;
        ensure!(frames.len()>=2 && frames.windows(2).all(|w| w[0].0<w[1].0), "invalid timeline");
        println!("3s AV fixture: {:?} frame times", frames.iter().map(|f| f.0).collect::<Vec<_>>());
        drop(job);
        ensure!(source.exists(), "original removed");

        for (length, ok) in [(1800, true), (1801, false)] {
            let video=fixtures.path().join(format!("silent-{length}.mp4"));
            let input=format!("color=c=red:s=32x32:r=1/{length}");
            let mut c=Command::new(tool_path("ffmpeg"));
            c.args(["-v","error","-nostdin","-f","lavfi","-i",&input,"-frames:v","1","-c:v","mpeg4"])
                .arg(&video);
            run("boundary fixture", &mut c, 30, None)?;
            let info=probe(&video);
            if ok {
                let info=info?;
                ensure!(info.duration==1800.0 && !info.has_audio, "30:00 boundary failed");
                let job=tempfile::tempdir()?;
                let media=prepare(video.to_str().context("path")?,job.path())?;
                ensure!(media.audio.is_none() && !media.frames.is_empty(), "silent job failed");
            } else { ensure!(info.is_err(), "30:01 accepted"); }
        }
        Ok(())
    }
}
