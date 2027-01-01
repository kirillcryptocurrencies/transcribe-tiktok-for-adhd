# Transcribe TikTok for ADHD

Turn short-form video into something you can read at your own pace.

**Status: local-first MVP under development.** The Rust CLI processes local video files, with offline speech recognition, English-to-Russian translation, and local OCR. Real public TikTok video and direct photo-carousel ingestion have passed local smoke tests; a private Telegram long-polling interface is implemented but has not yet been tested with a real bot token. Semantic image understanding also runs with an optional, verified local Qwen CPU model; without a connected vision model, the report explicitly limits itself to OCR and sampled images.

## What the bot is designed to deliver

Send a TikTok video link (up to 30 minutes) or a direct photo-carousel link to a Telegram bot and receive the following automatically (original speech plus Russian explanations):

1. Full timestamped transcript first, as a UTF-8 TXT document. Translate when necessary.
2. A short summary.
3. Timestamped scene breakdown with on-screen text, visible actions, charts, memes where the model supports them, and representative key frames. Silent clips are supported.

For photo posts, the first two documents contain original slide OCR and its Russian version where available. Slide numbers replace timestamps; the accompanying soundtrack is not requested.

The project is designed for people who prefer reading to watching videos. It is not a medical tool or treatment for ADHD. The first release is a private single-user test; public access comes after security, quality and resource limits are verified. See [requirements.md](requirements.md).

## Quick start (Windows)

Prerequisites: Rust (2024 edition/MSVC on Windows), Python 3.12+ with compatible wheels, network access for one-time setup.

```powershell
# Portable local media tools; verifies published release checksums.
powershell -NoProfile -File tools/media_setup_windows.ps1

# Local CPU speech and English-to-Russian translation models.
python scripts/asr_setup.py
python -I scripts/text_setup.py

cargo test --locked
cargo run --locked -- doctor
cargo run --locked -- analyze "C:\path\to\video.mp4" --output "data\example-result"
```

Create the output's parent directory first; the output directory itself must be new. A local input is never deleted. The analyzer generates transcript_original.txt immediately after ASR, then transcript.txt (Russian version), before starting the frame pass, followed by summary.txt, scenes.txt, report.json and sampled key frames plus timestamp captions in frames/. The per-job workspace is removed after processing, including on ordinary error paths. Outputs are local and ignored by Git.

The verified Windows setup uses locally installed FFmpeg, ffprobe and yt-dlp from pinned releases. Override their executable paths with FFMPEG_BIN, FFPROBE_BIN and YTDLP_BIN. Other operating systems can supply equivalent binaries on PATH, but are not yet fully tested.

### Optional local visual model (Windows, no API key)

Run the one-time setup, then launch the local model together with the analyzer:

```powershell
.\scripts\vision_setup_windows.ps1
.\scripts\vision_local_windows.ps1 -Mode analyze -InputFile 'C:\clips\my-clip.mp4' -OutputDir '.\data\visual-result'
```

The launcher starts Qwen3.5-0.8B via a private loopback-only llama.cpp server and stops it when the session ends. The model and runtime total about 707 MB to download. Text-heavy carousels can use the considerably faster OCR-only path without launching a vision model. On the test CPU, the integrated 12-second silent clip (8 model observations plus OCR) completed in 88 seconds including startup/build; standalone frames varied in speed. Actual OCR and approximate Russian visual descriptions are available without an external provider; fine details and numbers still require verification. See [local vision setup and limitations](scripts/vision_local.md).

### Local models and optional providers

- TinyASR is the default CPU speech recognizer. The initial local model pack recognizes English, Russian and Ukrainian (single detected language); it is not universal. Set TTA_ASR_BACKEND=whisper-cpp, TTA_WHISPER_BIN and TTA_WHISPER_MODEL to opt into a local Whisper model. That adapter's parser is tested, but the live Whisper backend has not been validated yet.
- English speech is translated using the optional local OPUS-MT/CTranslate2 backend. Russian speech needs no translation. Other languages need a compatible configured translation provider or a broader local model. Unavailable translation is labelled instead of being fabricated.
- Windows OCR automatically chooses between installed English/Russian recognition engines; set TTA_OCR_LANG=en or ru to override. It uses the built-in Windows OCR API. On Linux/macOS, the code can use Tesseract via PATH; that path is untested. OCR and extractive summaries are bounded fallbacks, not complete semantic video understanding.
- Optional text provider: TEXT_API_BASE (OpenAI-compatible base URL), TEXT_MODEL, and TEXT_API_KEY if needed. Optional vision provider: TTA_VISION_ENDPOINT (full chat-completions URL), TTA_VISION_MODEL and TTA_VISION_API_KEY if needed. Set these **only** when you authorize sending transcript/selected frame data to that service. Providers are off by default. Local loopback endpoints are supported. API requests are not enabled by merely installing the repository.

No API keys are needed for the verified local RU/EN speech path, Windows OCR and optional local vision inference. A small local generative model was tried for text summarization but failed a factuality test, so the default remains a clearly labelled extractive summary until a more reliable text provider is configured. The report lists limitations rather than inventing answers.

### Telegram (not live-tested)

After obtaining a bot token from Telegram's official BotFather, set TELEGRAM_BOT_TOKEN and TELEGRAM_ALLOWED_USER_ID in the local process environment (one positive user ID; never commit them). Then run:

```powershell
cargo run --locked -- bot
```

Only the allowlisted user's private chat is accepted. There is no public registration or webhook. The bot uses long polling and sends the original TXT, then the Russian TXT, before summary, scene analysis and images. A real-token end-to-end test is still required.

### Current limits and privacy

- TikTok video links and direct /photo carousel links only for the bot (ordinary local video files are development inputs); no playlist, profile, login or access-control workaround. Photo mode reads public image metadata and requests only images, not audio.
- Target maximum duration: 30 minutes inclusive; current input-size cap is 512 MiB. Longer clips are rejected instead of partially presented as complete.
- Representative frames are sampled across the video. This is not exhaustive frame-by-frame reasoning; timestamps and original images are preserved for review.
- No secrets, original downloads, model weights, private input media or generated results in Git. Downloads and temporary processing files are removed; local test inputs are preserved. Third-party providers receive data only if explicitly configured.

See [progress.md](progress.md) for verified milestones and remaining work. License selection is pending.
