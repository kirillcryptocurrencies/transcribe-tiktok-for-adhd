# MVP requirements

Confirmed on 2027-01-01; delivery mode revised the same day.

## Product scope and delivery

- First supported platform: TikTok. The public-facing Telegram flow accepts a TikTok video or direct /photo carousel link. Local video files remain useful as development/test inputs; other platforms are outside the first release.
- Accept videos up to 30 minutes long (inclusive); reject longer videos with a clear message. Process long videos in bounded internal chunks while keeping a unified timestamped output.
- Default: send only the complete timestamped original-language speech transcript as UTF-8 TXT immediately after recognition. Do not start Russian translation, text summarization, frame extraction, OCR or semantic vision automatically for video links.
- Offer optional independent actions: Russian translation, summary, visual/scene breakdown and representative keyframes, and full analysis. Run a selected stage only when requested. A summary can use internally translated text but must not send an unsolicited translation document. For photo posts, default is original OCR with slide numbers, not a fictional speech transcript.
- Telegram presents these optional actions as inline buttons after the original result. Re-download accessible source imagery only if visual analysis is requested; do not retain downloaded audio/video or slides for later buttons. A short-lived in-memory transcript cache may avoid repeated ASR and is discarded on expiry or exit.
- User-facing explanations and translated text are in Russian; the original ASR transcript is also delivered unchanged in the detected source language. Clearly label translated speech and uncertain sections; retain the recognized source-language text internally for traceability if appropriate.
- Visual analysis must capture visible text/OCR, memes, charts, actions, and important changes in the frame, including videos with little or no speech. Key frames should correspond to timestamps and actual visual evidence.
- Photo posts are a separate input type. Fetch only the ordered public images (up to 40), never the accompanying soundtrack. Deliver original OCR text first. An annotated Russian OCR version, summary, and slide-by-slide evidence are optional, with slide numbers rather than invented timestamps.
- Initial bot is a private, single-user test. General availability is a later release after reliability, resource limits and privacy controls are tested.

- Remove the bot-downloaded original video and temporary audio/processing files after the job ends; retain the source link and user-requested result, not a local video archive. Never delete an original local test input supplied by the user.

## Acceptance checks

1. A supported, accessible TikTok video produces only its complete original-language transcript by default, with timestamps; no translation, summary, OCR or frame extraction happens automatically. A photo post produces only original OCR by default.
2. Optional translation, summary, visuals and full analysis run on explicit selection; the bot buttons are bound to the authorized user and original job. Stale buttons fail with a clear message.
3. For non-Russian speech, Russian output is labelled as translation; missing audio or uncertain words are explicitly marked.
4. A silent video gets an honest no-speech notice and can be analyzed visually on request; no speech is invented.
5. The result differentiates quoted speech, visible evidence and interpretation. Timestamps correspond to the media.
6. Unsupported, inaccessible or failed videos receive an understandable error instead of invented results.
7. Private testing restricts access to authorized users; tokens, original media and generated personal content are not committed to the repository.

8. A 30-minute input is supported by design and tested before release; longer inputs are rejected. The original and requested translation are delivered as TXT.
9. On completion or failure, temporary downloaded media is cleaned up without deleting user-owned inputs or requested result files.

10. A supported direct photo URL returns numbered slides and OCR; no audio or video request is made. Unavailable images or inaccessible public metadata fail honestly.

## Open decisions (not yet confirmed)

- File size, concurrent jobs, queue and rate limits for public access.
- Retention period for generated text results and history, if enabled.
- Possible later integration with an external text/notes service (not required for the MVP).
- Deployment budget, model choices and performance targets, to be measured with the local prototype before public release.

No particular ASR, vision model, host, or paid service is locked in by these requirements.
