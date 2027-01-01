# Changelog

All notable released changes are recorded here. Versions follow semantic versioning during the 0.x development phase. Patch releases are fixes; minor releases introduce features or behavior changes. Git tags mark the exact source snapshots. See progress.md for detailed test evidence.

## v0.4.0 - 2027-01-01 - Local generative summary preview

- Replaced extractive quotation selection with a generative Russian summary: main thesis, key points and conclusion. Original speech/OCR is used directly, with ordered chunks for long sources, structured response validation, and explicit notices if the model fails.
- Added an optional, pinned Qwen3.5-4B quantized text model and a private loopback-only llama.cpp service. Original-only mode does not load the model. Added a safe Windows bot launcher with masked token entry and an optional existing local HTTP system proxy.
- Added synthetic regression fixtures, independent summary evaluation, revised Russian setup documentation and an optional pinned Vulkan backend.
- Live private Telegram test confirmed original TXT delivery and menu interaction on v0.3.0. The updated summary path needs a new bot session with its local provider configured.

Validation: 45 ordinary Rust tests passed in the final v0.4.0 check (4 real-service/media integration tests ignored in that run). A real 11:48 speech clip produced the original transcript in 59 seconds; the CPU generative summary took about 5:34 after transcription. Vulkan reduced the same long summary to 37.1 seconds on RX 6600 (about 9x faster); the short real example ran in 5.5 seconds versus 54.5 on CPU. The compact model can produce vague or awkward summaries, repeat itself or miss specific supporting details. This remains a development preview, not a fully certified public deployment.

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
