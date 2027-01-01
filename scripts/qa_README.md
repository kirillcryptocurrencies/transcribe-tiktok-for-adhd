# Offline QA fixtures

Run from the repository root in PowerShell on Windows. The generator needs a desktop SAPI English or Russian voice, `System.Drawing`, and FFmpeg + ffprobe (project-local `tools/media_bin/`, `PATH`, or `FFMPEG_BIN` / `FFPROBE_BIN`). It does not install dependencies, access a microphone, or fetch videos. Scripts make new directories; they refuse to overwrite previous fixtures.

```powershell
.\scripts\qa_fixtures.ps1 -RunName demo -Boundary
.\scripts\qa_smoke.ps1 -FixtureDir .\data\qa\demo
```

All generated media, expected values and analyzer outputs live under ignored `data/qa/`. The silent/spoken copies show a two-bar-state basket chart with a deliberate scene change: FIRST BASKET has two apples (short bar), SECOND BASKET has five (full bar). `expected.json` records the actual switch timestamp, speech scripts and ffprobe results. The spoken clip uses local speech synthesis; languages with no installed voice are skipped. The no-audio clip has no audio stream (not a recording of silence).

- **Always test:** run the silent flow with qa_smoke.ps1, which explicitly requests --full. Inspect both TXT files: they should say no speech, not invent it. Compare timestamps, visual claims and the ordered frames with `expected.json`. If OCR/vision is unavailable, the report should say so instead of guessing the chart.
- **Speech:** add `-Spoken` to the smoke script once local ASR and, for English, Russian translation are configured. Check the original comparison: two versus five apples, three more in the second basket. An offline run must not silently pretend that English was translated. The smoke script checks original-before-translation order, English source words, file structure, timestamps and the 2/5/3 numeric facts, not general linguistic accuracy. Add `-RequireOCR` to fail when the 2/5 chart labels do not appear in the correct time intervals.
- **30-minute boundary:** `-Boundary` on the generator creates a cheap, 64x64 one-frame-per-second static video at exactly 1800 seconds and another at 1801 seconds; ffprobe verifies both. Add `-Boundary` to the smoke script to exercise acceptance/rejection. A static silent clip is only a duration-rule test, not a benchmark for 30 minutes of real speech.
- **Safety:** image/video fixture files are disposable but the CLI must not alter or delete a user-supplied local input; the runner compares its SHA-256 before and after each job. Avoid opting into remote providers unless you intend to use them; `-AllowConfiguredProviders` acknowledges that they may incur charges.
- **Optional modes:** run scripts/qa_optional.ps1 to verify the default writes exactly one original TXT, and each --translate / --summary / --frames / --full request writes only the intended result files. Unit tests cover the Telegram menu and cached callback behavior.
- **Not covered by these fixtures:** live TikTok downloads, actual Telegram delivery, external provider quality, or end-to-end throughput on real-world 30-minute videos. Test these separately before claiming coverage.
