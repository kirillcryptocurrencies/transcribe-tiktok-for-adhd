# MVP requirements

Confirmed on 2027-01-01.

## Product scope and delivery

- First supported platform: TikTok. The public-facing Telegram flow accepts a TikTok link. Local video files remain useful as development/test inputs; other platforms are outside the first release.
- Deliver every output automatically, without requiring the user to request a second analysis or press a button.
- Send the complete timestamped speech transcript as soon as recognition (and translation when needed) has finished. Do not wait for scene analysis.
- Automatically follow it with a short summary, detailed timestamped visual/scene breakdown and representative key frames.
- User-facing text is in Russian, including videos in other languages. Clearly label translated speech and uncertain sections; retain the recognized source-language text internally for traceability if appropriate.
- Visual analysis must capture visible text/OCR, memes, charts, actions, and important changes in the frame, including videos with little or no speech. Key frames should correspond to timestamps and actual visual evidence.
- Initial bot is a private, single-user test. General availability is a later release after reliability, resource limits and privacy controls are tested.

## Acceptance checks

1. A supported, accessible TikTok video produces the complete Russian transcript first.
2. The remaining outputs arrive automatically once analysis completes, even after the initial transcript was sent.
3. For non-Russian speech, Russian output is labelled as translation; missing audio or uncertain words are explicitly marked.
4. A silent video still produces useful visual analysis and relevant frames; no speech is invented.
5. The result differentiates quoted speech, visible evidence and interpretation. Timestamps correspond to the media.
6. Unsupported, inaccessible or failed videos receive an understandable error instead of invented results.
7. Private testing restricts access to authorized users; tokens, original media and generated personal content are not committed to the repository.

## Open decisions (not yet confirmed)

- Maximum supported duration and file size; queue and rate limits for public access.
- Preferred delivery format for long transcripts (split Telegram messages or a text attachment).
- Retention/deletion rules for media and results.
- Deployment budget, model choices and performance targets, to be measured with the local prototype before public release.

No particular ASR, vision model, host, or paid service is locked in by these requirements.
