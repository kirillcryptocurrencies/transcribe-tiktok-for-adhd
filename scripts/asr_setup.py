"""Provision TinyASR locally. Run: python scripts/asr_setup.py [en-ru-uk]."""
import argparse
import os
import subprocess
import sys
import venv
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("model", nargs="?", default="en-ru-uk")
    args = parser.parse_args()
    if sys.version_info < (3, 12):
        sys.exit("Install CPython 3.12+ with wheels for your operating system first.")
    env = ROOT / "target/asr_venv"
    venv.EnvBuilder(with_pip=True).create(env)
    python = env / ("Scripts/python.exe" if os.name == "nt" else "bin/python")
    subprocess.run([python, "-m", "pip", "--isolated", "install", "--no-cache-dir",
                    "--index-url", "https://pypi.org/simple", "--only-binary=:all:",
                    "tinyasr==0.3.0", "av==19.2.0", "platformdirs==4.16.0"], check=True)
    subprocess.run([python, "-I", ROOT / "scripts/asr_worker.py", "--prepare",
                    "--model", args.model, "--cache", ROOT / ".cache/asr_models"], check=True)
    print("TinyASR ready. Transcription runs offline; no API key or audio upload.")
