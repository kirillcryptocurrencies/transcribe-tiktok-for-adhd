# Transcribe TikTok for ADHD

Turn short-form video into something you can read at your own pace.

**Status: early development.** The current repository contains the project plan and a small Rust environment-check CLI. It does not yet transcribe or summarize videos.

## Goal

Send a TikTok link (up to 30 minutes) to a Telegram bot and receive all of the following automatically, in Russian:

- The complete timestamped transcript first, as a TXT attachment, translated when necessary.
- A short, text-first summary when analysis completes.
- A detailed scene-by-scene explanation, including on-screen text, memes, charts, visible actions and representative key frames, even if nobody speaks.
- Clear indications of uncertain or missing information.

Downloaded source videos and temporary processing files are removed after the job. The initial release is a private single-user test, followed by wider access after validation. See [requirements.md](requirements.md) for the confirmed MVP requirements and acceptance checks.

The project is designed for people who prefer reading to watching videos. It is not a medical tool or a treatment for ADHD.

## Local-first development

Rust will orchestrate the workflow. FFmpeg will handle audio extraction and frame sampling. TinyASR is a candidate for speech recognition; its accuracy and speed need benchmarking before it is selected. Whisper is an alternative. A separate vision/text analysis stage will combine transcript and visual evidence. Telegram integration and hosting come after the local pipeline works.

The first version targets authorized TikTok links; local video files are used for development and testing. The project will respect platform access restrictions and avoid publishing anyone's downloaded videos, transcripts, or personal data.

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
