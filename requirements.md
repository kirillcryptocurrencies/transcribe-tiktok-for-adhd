# MVP requirements

Confirmed on 2027-01-01.

## Product scope and delivery

- First supported platform: TikTok. The public-facing Telegram flow accepts a TikTok video or direct /photo carousel link. Local video files remain useful as development/test inputs; other platforms are outside the first release.
- Accept videos up to 30 minutes long (inclusive); reject longer videos with a clear message. Process long videos in bounded internal chunks while keeping a unified timestamped output.
- Deliver every output automatically, without requiring the user to request a second analysis or press a button.
- Send the complete timestamped original-language speech transcript as a UTF-8 TXT attachment immediately after recognition. Then send a separate Russian TXT (translated when necessary); do not wait for scene analysis. Provide the full transcript as a UTF-8 TXT attachment, especially for long videos.
- Automatically follow it with a short summary, detailed timestamped visual/scene breakdown and representative key frames.
- User-facing explanations and translated text are in Russian; the original ASR transcript is also delivered unchanged in the detected source language. Clearly label translated speech and uncertain sections; retain the recognized source-language text internally for traceability if appropriate.
- Visual analysis must capture visible text/OCR, memes, charts, actions, and important changes in the frame, including videos with little or no speech. Key frames should correspond to timestamps and actual visual evidence.
- Photo posts are a separate input type. Fetch only the ordered public images (up to 40), never the accompanying soundtrack. Deliver original OCR text first, an annotated Russian OCR version when translation is available, then a summary and slide-by-slide evidence with slide numbers, not invented timestamps.
- Initial bot is a private, single-user test. General availability is a later release after reliability, resource limits and privacy controls are tested.

- Remove the bot-downloaded original video and temporary audio/processing files after the job ends; retain the source link and user-requested result, not a local video archive. Never delete an original local test input supplied by the user.

## Acceptance checks

1. A supported, accessible TikTok video produces the complete original-language transcript first, then a separate Russian transcript, both with timestamps.
2. The remaining outputs arrive automatically once analysis completes, even after the initial transcript was sent.
3. For non-Russian speech, Russian output is labelled as translation; missing audio or uncertain words are explicitly marked.
4. A silent video still produces useful visual analysis and relevant frames; no speech is invented.
5. The result differentiates quoted speech, visible evidence and interpretation. Timestamps correspond to the media.
6. Unsupported, inaccessible or failed videos receive an understandable error instead of invented results.
7. Private testing restricts access to authorized users; tokens, original media and generated personal content are not committed to the repository.

8. A 30-minute input is supported by design and tested before release; longer inputs are rejected. Both the original and Russian transcripts are delivered as TXT.
9. On completion or failure, temporary downloaded media is cleaned up without deleting user-owned inputs or requested result files.

10. A supported direct photo URL returns numbered slides and OCR; no audio or video request is made. Unavailable images or inaccessible public metadata fail honestly.

## Open decisions (not yet confirmed)

- File size, concurrent jobs, queue and rate limits for public access.
- Retention period for generated text results and history, if enabled.
- Possible later integration with an external text/notes service (not required for the MVP).
- Deployment budget, model choices and performance targets, to be measured with the local prototype before public release.

No particular ASR, vision model, host, or paid service is locked in by these requirements.
