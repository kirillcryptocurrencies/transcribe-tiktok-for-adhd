# Local speech recognition

The default engine is [TinyASR](https://github.com/dkaraush/tinyasr), via the [tinyasr native Python binding](https://github.com/yshalsager/tinyasr-python). The Rust application starts one local worker; it does not upload audio or need a model API key. Model download happens **only during setup**.

Run from the repository root with CPython 3.12+ on a platform for which the pinned packages provide binary wheels:

    python scripts/asr_setup.py

This installs pinned dependencies in `target/asr_venv` and about 39 MB of model files in `.cache/asr_models`. The binding checks the pinned model sizes and SHA-256 digests. Both directories stay out of git. After setup, transcription works offline. Removing either directory may require rerunning setup.

The default multilingual pack is **English, Russian and Ukrainian**, not universal language coverage. Automatic language identification is best-effort. The recognizer transcribes what was spoken in its original language; translation and summaries are separate pipeline steps. Expect lower accuracy on noisy speech, game audio, slang, code-switching and multiple speakers. No speaker diarization. Silence returns an empty transcript. Upstream core, Python binding and installed weights have their own licensing terms; this repository only contains integration code and does not redistribute their binaries or weights.

Advanced settings:

| Environment variable | Purpose |
| --- | --- |
| `TTA_ASR_ROOT` | Absolute local project root, if running outside the repository. |
| `TTA_ASR_PYTHON`, `TTA_ASR_CACHE` | Override the project Python interpreter and model directory. |
| `TTA_ASR_MODEL` | Alternative installed TinyASR pack (first run `python scripts/asr_setup.py PACK`; see binding docs for pack IDs). |
| `TTA_ASR_LANGUAGE` | Defaults to `auto`. Override for known language, e.g. `ru`, `en`, or `uk`. |
| `TTA_ASR_BACKEND` | `tinyasr` by default, or `whisper-cpp` for a separately installed local whisper.cpp CLI. |
| `TTA_WHISPER_BIN`, `TTA_WHISPER_MODEL` | whisper.cpp executable (default `whisper-cli`) and local multilingual GGML model. This alternative is not downloaded by setup; its JSON timestamp parser has unit tests. |

To exercise the TinyASR worker directly (Windows):

    target\asr_venv\Scripts\python.exe -I scripts\asr_worker.py --audio your_mono_pcm16_16000hz.wav --cache .cache\asr_models

Output is JSON (`language`, `segments` with `start` / `end` in seconds and `text`). The normal app performs audio conversion automatically. Worker inputs must not exceed 30 minutes.
