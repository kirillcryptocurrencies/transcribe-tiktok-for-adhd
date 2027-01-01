"""Local TinyASR bridge. A subprocess boundary keeps model/runtime optional."""
import argparse
import json
import sys
import wave
from pathlib import Path


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--prepare", action="store_true")
    parser.add_argument("--model", default="en-ru-uk")
    parser.add_argument("--language", default="auto")
    parser.add_argument("--cache", type=Path, required=True)
    parser.add_argument("--audio", type=Path)
    args = parser.parse_args()
    from importlib.metadata import version
    if version("tinyasr") != "0.3.0":
        raise RuntimeError("expected tinyasr 0.3.0; use scripts/asr_setup.py")
    from tinyasr import Model, _models
    if args.model not in _models.MODEL_IDS:
        raise ValueError("unknown TinyASR model pack")
    # v0.3 uses platformdirs with no cache option. Redirect only this process
    # to the project's cache; retain the binding's pinned SHA-256 verification.
    cache = args.cache.resolve()
    _models.user_cache_path = lambda _name: cache
    if args.prepare:
        for name in (args.model, _models.VAD, _models.LID):
            _models._cached(name, offline=False)
        return
    if args.audio is None:
        parser.error("--audio is required to transcribe")
    with wave.open(str(args.audio), "rb") as wav:
        if (wav.getframerate(), wav.getnchannels(), wav.getsampwidth()) != (16000, 1, 2):
            raise ValueError("expected 16 kHz mono PCM16 WAV")
        if wav.getnframes() > 16000 * 1800:
            raise ValueError("input exceeds 30 minutes")
    model = Model(args.model, offline=True, threads=2)
    result = model.transcribe(args.audio, language=None if args.language == "auto" else args.language)
    segments = []
    languages = set()
    for piece in result.pieces:
        text, start, end = "", None, 0.0
        for word in piece.words:
            if not word.text:
                continue
            if text and (word.start - end > 1.2 or
                         (not word.join and word.start - start >= 12)):
                segments.append(dict(start=start, end=end, text=text.strip()))
                text, start = "", None
            if start is None:
                start = word.start
            end = word.end
            text += ("" if not text or word.join else " ") + word.text
            if text.rstrip().endswith((".", "!", "?", "。", "！", "？")):
                segments.append(dict(start=start, end=end, text=text.strip()))
                text, start = "", None
        if text.strip():
            segments.append(dict(start=start, end=end, text=text.strip()))
        if piece.words:
            languages.add(piece.language)
    language = next(iter(languages)) if len(languages) == 1 else ("mul" if languages else "und")
    print(json.dumps({"language": language, "segments": segments}))


if __name__ == "__main__":
    try:
        main()
    except Exception as exc:
        # Never log transcripts or captured audio.
        print(f"TinyASR failed: {exc}", file=sys.stderr)
        sys.exit(1)
