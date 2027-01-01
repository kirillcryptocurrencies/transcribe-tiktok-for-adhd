use std::process::{Command, ExitCode};

fn first_line(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes)
        .lines()
        .next()
        .unwrap_or("")
        .trim()
        .to_owned()
}

fn check_tool(name: &str, flag: &str) -> bool {
    match Command::new(name).arg(flag).output() {
        Ok(result) if result.status.success() => {
            println!("[OK] {name}: {}", first_line(&result.stdout));
            true
        }
        Ok(result) => {
            println!("[FAIL] {name}: {}", result.status);
            false
        }
        Err(_) => {
            println!("[MISSING] {name}: not available on PATH or cannot start");
            false
        }
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.as_slice() {
        [cmd] if cmd == "doctor" => {
            let ffmpeg = check_tool("ffmpeg", "-version");
            let downloader = check_tool("yt-dlp", "--version");
            if ffmpeg && downloader {
                ExitCode::SUCCESS
            } else {
                ExitCode::FAILURE
            }
        }
        [] => {
            println!("Transcribe TikTok for ADHD — early development\nUsage: transcribe-tiktok-for-adhd doctor");
            ExitCode::SUCCESS
        }
        [cmd] if cmd == "--help" || cmd == "-h" => {
            println!("Usage: transcribe-tiktok-for-adhd doctor");
            ExitCode::SUCCESS
        }
        _ => {
            eprintln!("Unknown arguments. Run with --help.");
            ExitCode::from(2)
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
}
