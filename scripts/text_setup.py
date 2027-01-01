"""Install the optional offline EN->RU backend. No credentials; intentionally opt-in.
Uses the Helsinki-NLP OPUS-MT model converted to CTranslate2 by Sams200.
The immutable revision and LFS SHA-256 digests are public Hugging Face metadata.
https://huggingface.co/Sams200/opus-mt-en-ru
https://huggingface.co/Helsinki-NLP/opus-mt-en-ru
"""
from pathlib import Path
import hashlib
import os
import subprocess
import sys
import urllib.request
import venv

root = Path(__file__).resolve().parents[1]
runtime = root / "tools" / "text_local"
model = runtime / "opus-mt-en-ru"
revision = "60d5272e9a4cdbba6c0dcc9fc3299f556d0e606c"
files = {
    # ordinary git blobs use Git's object ID; LFS files use the digest of the bytes.
    "config.json": (223, "8bd04aedb22d96036248d689d6dade821fb05876"),
    "shared_vocabulary.json": (2300269, "51fa03e2ff60c344997ca46189b0535b4a17b16f"),
    "source.spm": (802781, "16bebef1389a0b8ab452772c4e35b9e605e5713f8ac7baa71ca701394eaa086d"),
    "target.spm": (1080169, "745998e51ba5b058e38b7ac7765c25c43ed5c1c39cc92b27163b9b2e323c9d7c"),
    "model.bin": (305898779, "26481404276c665b626c43ff611ca6491c3c26c654b7ce925b45136f3a44267e"),
}

def digest(path, size, expected):
    if not path.is_file() or path.stat().st_size != size:
        return False
    h = hashlib.sha256() if len(expected) == 64 else hashlib.sha1(f"blob {size}\0".encode())
    with path.open("rb") as f:
        for chunk in iter(lambda: f.read(1024 * 1024), b""):
            h.update(chunk)
    return h.hexdigest() == expected

def setup():
    model.mkdir(parents=True, exist_ok=True)
    envdir = runtime / "venv"
    py = envdir / ("Scripts/python.exe" if os.name == "nt" else "bin/python")
    if not py.is_file():
        venv.EnvBuilder(with_pip=True).create(envdir)
    subprocess.run([str(py), "-I", "-m", "pip", "install", "--index-url", "https://pypi.org/simple",
                    "--only-binary=:all:", "--disable-pip-version-check", "ctranslate2==4.9.5", "sentencepiece==0.2.3"], check=True)
    for name, (size, sha) in files.items():
        path = model / name
        if digest(path, size, sha):
            continue
        print("Downloading", name, flush=True)
        url = f"https://huggingface.co/Sams200/opus-mt-en-ru/resolve/{revision}/{name}"
        temp = path.with_suffix(path.suffix + ".part")
        try:
            with urllib.request.urlopen(url, timeout=90) as response, temp.open("wb") as out:
                count = 0
                while chunk := response.read(1024 * 1024):
                    count += len(chunk)
                    if count > size:
                        raise ValueError(f"Oversized download: {name}")
                    out.write(chunk)
            if not digest(temp, size, sha):
                raise ValueError(f"Unexpected size/digest for {name}")
            temp.replace(path)
        finally:
            temp.unlink(missing_ok=True)
    print("Offline English-to-Russian model ready.")

if __name__ == "__main__":
    setup()
