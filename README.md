# Transcribe TikTok for ADHD

Turn short-form video into something you can read at your own pace.

**Status: early development.** The current repository contains the project plan and a small Rust environment-check CLI. It does not yet transcribe or summarize videos.

## Goal

Send a TikTok link (or a video file) to a Telegram bot and receive:

- A short, text-first summary.
- The full transcript with timestamps.
- A scene-by-scene explanation, including important on-screen text and key frames.
- Clear indications of uncertain or missing information.
- Eventually, follow-up questions about the video.

The project is designed for people who prefer reading to watching videos. It is not a medical tool or a treatment for ADHD.

## Local-first development

Rust will orchestrate the workflow. FFmpeg will handle audio extraction and frame sampling. TinyASR is a candidate for speech recognition; its accuracy and speed need benchmarking before it is selected. Whisper is an alternative. A separate vision/text analysis stage will combine transcript and visual evidence. Telegram integration and hosting come after the local pipeline works.

The first version will support ordinary video files and authorized links. The project will respect platform access restrictions and avoid publishing anyone's downloaded videos, transcripts, or personal data.

## Start here

Install Rust, FFmpeg and yt-dlp from their official sources. The current CLI checks whether tools are available on PATH:

```sh
cargo run -- doctor
cargo test
```

The check reports missing tools; it does not install anything or download videos.

See [progress.md](progress.md) for milestones and current limitations. Tokens, keys, local recordings and generated outputs belong outside Git.

## License

A license has not yet been selected.
