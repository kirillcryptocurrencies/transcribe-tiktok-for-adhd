# Changelog

All notable released changes are recorded here. Versions follow semantic versioning during the 0.x development phase. Patch releases are fixes; minor releases introduce features or behavior changes. Git tags mark the exact source snapshots. See progress.md for detailed test evidence.

## v0.3.0 — 2027-01-01 — Transcript-first MVP preview

- Original-language TXT (original numbered OCR for photo posts) is now the sole default result.
- Russian translation, text summary, visual/scene analysis, and full analysis are available through optional CLI flags and four private Telegram menu buttons.
- Short TikTok video links and direct photo carousels are supported; ordered still images are processed without requesting the soundtrack.
- Optional local Qwen image descriptions, automatic English/Russian Windows OCR, independent original/Russian transcripts and an offline English-to-Russian translation path.
- Bounded in-memory text cache for the private bot; no persistent source media cache.
- Added user-facing version command, opt-in mode tests, and regression tests for translations and image handling.

Validation: 40 ordinary Rust tests and five independent CLI delivery modes passed; real video and photo inputs tested. The Telegram interface was tested with mock requests, not a live token. This remains a development preview; generative summary quality, public deployment, and actual Telegram delivery are not yet certified.

## v0.2.0 — 2027-01-01 — Local processing prototype

- Rust media ingestion and audio/visual extraction, with 30-minute cap.
- Local TinyASR transcription and English-to-Russian translation.
- OCR, extractive summary, scene report and sampled keyframes.
- Private Telegram polling and mocked delivery, plus offline QA fixtures.
- Temporary source media cleaned up after processing.

## v0.1.0 — 2027-01-01 — Project initialized

- Public repository, initial product scope and progress log.
- Rust CLI environment-check command and two initial tests.
- No video processing or live Telegram bot in this initial snapshot.
