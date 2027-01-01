# Development progress

## 2027-01-01 — Project initialized

- [x] Public project structure and product scope.
- [x] Rust CLI environment check and unit tests.
- [ ] Local video ingestion and input validation.
- [ ] Audio extraction and key-frame sampling with FFmpeg.
- [ ] Benchmark TinyASR and alternative speech recognition on consented test clips (including Russian).
- [ ] Timestamped transcript and scene analysis with text/visual evidence.
- [ ] Text-first summary, full transcript and key-frame report.
- [ ] Telegram bot interface and secure token storage.
- [ ] End-to-end local test and measurement of CPU, memory, latency and quality.
- [ ] Deployment on an appropriate server after local validation.

## Decisions

- Local prototype first; lack of a cloud server must not block development.
- Rust is the orchestration language.
- Transcription and visual analysis are separate stages.
- Summaries must distinguish observed evidence from inference; no fabricated transcript or visual details.
- Keep secrets, recordings and outputs out of the public repository.
- No working video-processing pipeline or Telegram bot yet.

## Local verification

- Rust compilation and both unit tests passed.
- CLI help works. Environment check reports FFmpeg and yt-dlp are not available on PATH.
- rustfmt is not installed; formatting checks were not run.

## MVP requirements confirmed

TikTok only at first; automatic Russian transcript first, then summary, visual breakdown and key frames. Visual analysis must also work without speech. Private test first, public access later. See [requirements.md](requirements.md). The implementation is still pending.

## Additional MVP decisions

30-minute maximum video duration; UTF-8 TXT transcript delivery; clean up downloaded source video and temporary processing files after each job. Consider external text-service integration later. Performance at 30 minutes is not yet verified.

## 2027-01-01 — Local MVP implementation

- [x] Rust orchestration: isolated job workspace, audio/transcript first, then frames, summary and scene evidence.
- [x] Authorized TikTok URL validation, yt-dlp adapter and local file ingestion; FFmpeg/ffprobe portable tools installed and verified. Actual live URL download remains untested.
- [x] Local TinyASR recognition; English/Russian synthetic speech and silence tested. Optional whisper.cpp adapter is not live-tested.
- [x] Offline English-to-Russian translation with pinned OPUS-MT/CTranslate2; timestamped output. Other foreign languages depend on a compatible configured provider.
- [x] Windows native OCR, sampled visual frames, evidence timestamps; text/vision API adapters tested with loopback mocks; honest limited local extractive summary. Semantic video analysis still requires a compatible vision model or endpoint.
- [x] Telegram private single-user polling and ordered TXT/text/image delivery implemented and tested with mocked Telegram API. Real token and allowlisted user ID are not configured.
- [x] Local synthetic video acceptance checks: 12-second RU, EN and silent clips; transcript preserves the 2/5/3 chart facts, English is translated into Russian, silent clip has a no-audio notice. OCR observes both chart states across the 6-second change. Original SHA-256 hashes preserved; delivered sample frames and report JSON checked.
- [x] 1800-second silent clip accepted, 1801-second clip rejected. Separate genuine 30-minute sparse speech test finds the final phrase near 29:59. This is not a continuous-speech performance benchmark.
- [x] Ordinary Rust tests: 29 passed. Two opt-in real local FFmpeg and translation tests also passed when run explicitly.

Remaining: real authorized TikTok URL smoke test; compare real noisy multilingual speech; semantic visual and generative text quality; real Telegram bot end-to-end using credentials supplied later; public deployment, resource quotas and privacy/security review.
