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
