# Local visual descriptions (optional, Windows x64)

By default, the analyzer uses offline OCR only; it does not invent a visual caption. To add real on-device scene descriptions, use the CPU build of [llama.cpp](https://github.com/ggml-org/llama.cpp/releases/tag/b13885) and [Qwen3.5-0.8B GGUF](https://huggingface.co/ggml-org/Qwen3.5-0.8B-GGUF/tree/1c0b5292de5ccd62235595d1557c0d70d46c3d9d). No subscription, account, model API key or GPU is required. The three pinned files total about 707 MB to download; the installer verifies the SHA-256 digests and keeps everything inside ignored `models/vision/` and `tools/vision_bin/` directories. Only setup needs model downloads. Follow the main README first for Cargo dependencies and media/ASR setup.

From the repository in PowerShell:

```powershell
.\scripts\vision_setup_windows.ps1
# Choose an output directory that does not exist yet; its parent must exist.
.\scripts\vision_local_windows.ps1 -Mode analyze -InputFile 'C:\clips\my-clip.mp4' -OutputDir '.\data\my-new-result'
# Instead, after configuring TELEGRAM_BOT_TOKEN and TELEGRAM_ALLOWED_USER_ID:
.\scripts\vision_local_windows.ps1 -Mode bot
```

For local analyze mode the launcher explicitly requests visual output (--frames) in addition to the original transcript; add -Full for translation and summary. The ordinary cargo run analyze command defaults to original-only and need not start a model.

The launcher binds only to `127.0.0.1` on a temporary port, disables cross-origin browser access and runs the analyzer with `TTA_VISION_ENDPOINT=http://127.0.0.1:<port>/v1/chat/completions` and `TTA_VISION_MODEL=qwen-vision`. It does not configure or send text summaries to this model. Options: `-Threads 4` (default). Ctrl+C stops the foreground session; when the script exits normally or runs its `finally` handler it terminates the child. No autostart, scheduled task or background service is installed. Starting the `bot` mode or requesting a TikTok URL still requires the network; analysis of a local file with otherwise-default settings remains local. Protect the PC as usual: loopback is not an authentication boundary between local processes. Do not expose this port to the network.

## What to expect

The module uses up to 40 evenly spaced samples for OCR and up to 8 samples for the multimodal model. Frame times in `report.json` are the evidence; single frames cannot establish continuous motion or reliably explain an inside joke. A missing observation is `null`, not a guessed description. Model captions are **estimates**; compare with the image before trusting a number, a chart or a subtle detail. In original local tests the model identified a red circle and blue square, as well as a silent chart with labeled counts. A lower-resolution trial invented a connecting line; the launcher uses 1,024 image tokens for higher fidelity. Single-image tests took about 18 seconds. End to end, a 12-second silent test chart took 88 seconds including startup, 12 OCR results, 8 timestamped image descriptions and export. The first and last image reports correctly distinguished 2 versus 5 apples. Speed depends on CPU and concurrent load; slower requests can hit the per-frame timeout. No cloud API was used in this test.
