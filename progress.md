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

## Direct TikTok photo carousel support and OCR correction

- Direct /photo URL is a separate input path. On Windows the public mobile HTML is retrieved through the built-in HTTP client without login, cookies, redirects or challenge handling. Rust verifies post ID and allowlisted HTTPS image URLs, checks image type/dimensions and size limits, and retrieves only numbered still images. Audio/video/music resources are not requested.
- Real 7-slide photo post supplied for the test: ingestion passed in 4.99 seconds, all 7 still images validated, temp files removed. Initial integrated OCR/VLM run finished in ~60 seconds, but the small VLM described only 1 slide before a failed response; OCR covered all 7. It remains optional and unreliable for fine details. Individual image failures are now isolated with bounded consecutive failure and time limits.
- OCR auto-selects installed English/Russian Windows engines, with explicit TTA_OCR_LANG override. Verified actual 7/7 English slides match the English recognizer; checked Russian and bilingual synthetic images. Normalized apostrophes/confusable OCR punctuation only for translation and split sentences. Real local translation regression now retains negation for curly apostrophe and OCR bullet contractions.
- Final real carousel run, auto OCR and local translation only: ~10.3 seconds wall including build, 7/7 OCR and 7/7 translated, source audio not requested, slide numbering preserved. Corrected previously reversed negation in a real sentence. Original OCR remains unchanged in its own TXT. Generated private outputs and source link not in Git.
- 34 regular Rust tests passed; the real photo ingestion and local translation smoke tests passed separately (alongside the previous FFmpeg duration smoke). Live Telegram still pending; semantic captions and generative text summaries need stronger models and quality testing.

## Short-link regression on a second real video

- A public short TikTok URL resolved and completed through the normal video path (41.4-second Russian-speaking video). Original ASR text was available 10.5 seconds after job output creation; Russian version required no translation.
- Complete run took 176.6 seconds including startup. OCR text was present for 34 sampled frames, 7/8 selected images received a model description, and 12 representative frames were delivered. The single model failure did not stop the rest of the report.
- Visual inference is the current latency bottleneck. Next optimization: detect near-duplicate frames and prioritize scene/text changes; keep transcript delivery early. Private source link and outputs not committed.

## Additional English speech regression

- A real 83.3-second English-speaking video passed the current pipeline: original TXT 11.5 seconds after job output creation, Russian TXT about 2.1 seconds later, complete output 156 seconds wall time. OCR text detected on 30 frames; model descriptions returned for 8/8 selected images.
- Domain-specific acronyms and brand names still require better ASR/translation handling. Keep original transcript available, and do not treat an advertisement's assertions as verified facts. Private source and outputs excluded.

## 2027-01-01 — Original-only default, optional downstream processing

- Revised product decision: default delivery is only the original-language timestamped TXT (original numbered OCR for photo posts). Translation, summary, visuals and full run are opt-in. Video-frame extraction, translation and VLM no longer run in default mode.
- CLI flags --translate / --summary / --frames are independent and combinable; --full restores the complete output. Telegram private bot sends original TXT and 4 inline action buttons. Callback jobs are owner-bound and expire; up to 20 text-only job records are retained in memory for 60 minutes. Optional translation/summary reuse cached text, and visual jobs reacquire accessible source imagery only when needed. No persistent media cache.
- 40 ordinary Rust tests passed (3 previously defined network/dependency-dependent smoke tests ignored in this run). Telegram mock verifies 11 cases including original-only delivery, menu/callback dispatch, authorization and expiry without a token. Five CLI modes passed output-isolation tests; original input SHA preserved.
- Real default-only regression: previously supplied 41-second Russian video produced exactly one original TXT in 10.69 seconds; previously supplied 7-image photo carousel produced exactly one original OCR TXT in 5.44 seconds. No translation/summary/frame outputs; remaining job temporary directories = 0.
- Full opt-in regression on RU/EN/silent synthetic clips passed with OCR and timestamps. Local visual launcher explicitly requests --frames (or -Full). Live Telegram end-to-end remains pending the token and owner ID.

## Versioning

- v0.1.0: initial repository and environment-check CLI.
- v0.2.0: first local processing MVP.
- v0.3.0: transcript-first, optional downstream analysis, photo posts and local vision integration.
- Going forward, use semantic version numbers (patch for fixes, minor for features during the 0.x MVP phase), annotate a Git tag for each public release, and maintain CHANGELOG.md alongside progress.md.

## 2027-01-01 — Local generative summary preview / live Telegram

- The private Telegram bot was exercised with a real token entered by the owner through masked local input. Original TXT and all four menu buttons were delivered. The initial Rust API transport problem was isolated to Windows system proxy settings not automatically used by the HTTP client; a per-process proxy configuration produced a real response without changing OS settings. No secret, owner ID, account information or private content is in Git.
- Replaced the low-quality extractive summary with a separate optional generative pipeline. It consumes original ASR/OCR evidence, maps and merges long inputs in sequence, validates a strict structured response, preserves introductory and closing evidence and marks the result as the author's position rather than verified facts. If the provider is unavailable, the original is still returned and the summary is explicitly unsuccessful.
- Installed pinned Qwen3.5-4B Q4_K_M (~3.03 GB) through verified checksums, using isolated loopback llama.cpp. Cold direct short generation 17.4 s, warm short 8.3 s (synthetic samples, not bot timing). The model worker unloads when idle; unauthenticated generation is rejected. Windows launch script handles process-only token and optional local proxy configuration.
- Real 11:48 speech regression: 135 timestamped segments, coverage 00:00 through 11:48, original TXT in 59 s, no remaining temporary media. CPU generative summary used three source chunks and one merge; about 333.5 s, completed without transport/length errors. The summary captured the main theme but remained too generic and repeated the thesis; short real examples also exposed some awkward Russian and insufficient emphasis on opening ideas. Keep the original independently accessible and label the feature experimental. Private test content excluded from Git.
- Work is isolated from the running bot. Updating the active bot requires a fresh session with the local summary provider; credentials are not persisted by the launcher.

- Final v0.4.0 Rust suite: 45 passed, 4 optional integration tests ignored. On the final summarizer, an independent synthetic test suite passed 50/52 checks; two subtle meaning errors remain documented as regressions. The CPU and Vulkan runtimes are isolated and can be selected independently.

- Optional Vulkan acceleration: pinned llama.cpp Vulkan runtime (same model, no system driver changes). On RX 6600, a warm short synthetic request took 1.18 s vs 8.34 s on CPU; dedicated VRAM during a model request was about 3347 MiB. The same real 135-segment transcript was summarized in 37.1 s on Vulkan vs 333.5 s on CPU; the short real-text test was 5.5 s vs 54.5 s. These are local text generation times, not total download/ASR/Telegram latency. The GPU and CPU outputs may differ; semantic limitations remain. CPU is default; Vulkan is opt-in.
