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

## Optional local visual model

- Qwen3.5-0.8B Q4 + Q8 vision projector on portable CPU llama.cpp, pinned setup downloads with checksums (~707 MB), all excluded from Git.
- Real integrated 12-second silent video: transcript/no-audio notice produced before inference; all 12 sampled frames had OCR and 8 had real Russian model observations. The model identified the first basket's 2 apples and second basket's 5 apples with chart/bar text; fine chart details are imperfect. It is not a full motion understanding or meme explanation benchmark.
- Explicit loopback setup/launcher, limited frame samples, no cloud API, no persistent service; text and vision loopback HTTP calls bypass system proxy. The pilot uses extractive text summaries unless a separate text provider is configured. A real Qwen text-summary test hallucinated basketball games from basket-of-apples labels, so it was deliberately not enabled for text generation. Hardened launcher smoke on a separate 0.4-second original shape clip succeeded (circle and square recognized); server exited on completion.
- Real TikTok link and real Telegram bot remain pending, as do measurements on longer, noisy, multilingual clips and a higher-quality generative summary.

## First real TikTok test and transcript delivery revision

- A user-supplied accessible 74.7-second English speech video completed the full local pipeline: Russian TXT after 12.5 seconds from analysis directory creation, full visual/summary output after ~161 seconds wall time including startup/build. 12 key frames and 8 model observations were delivered; downloaded source and temporary files were removed.
- ASR was useful, but colloquial English-to-Russian translation and some visual labels were inaccurate; the summary is extractive, not a fully reliable generative recap. Real-world quality and vision speed need improvement.
- Requirement updated: original-language TXT first, separate Russian TXT second, then analysis. On a repeat of the same video without expensive vision inference, original TXT was available ~11 seconds after analysis start and translation ~2 seconds afterward; full OCR-only run took ~24 seconds including build. Both TXT outputs preserved all segment timestamps.
- Updated Telegram mock verifies acknowledgments, original document, Russian document, then analysis; no live bot credentials used. Test sample link and generated outputs remain private and untracked.
