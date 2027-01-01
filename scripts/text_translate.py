"""Read a JSON list of short speech segments on stdin; emit one translation per segment."""
from pathlib import Path
import json
import re
import sys
import ctranslate2
import sentencepiece

def main():
    sys.stdin.reconfigure(encoding="utf-8")
    sys.stdout.reconfigure(encoding="utf-8")
    texts = json.load(sys.stdin)
    if not isinstance(texts, list) or len(texts) > 4000 or not all(isinstance(t,str) and len(t)<=8192 for t in texts):
        raise ValueError("Invalid input shape")
    model = Path(__file__).resolve().parents[1] / "tools/text_local/opus-mt-en-ru"
    src = sentencepiece.SentencePieceProcessor(model_file=str(model / "source.spm"))
    tgt = sentencepiece.SentencePieceProcessor(model_file=str(model / "target.spm"))
    translator = ctranslate2.Translator(str(model), device="cpu", compute_type="int8", intra_threads=3, inter_threads=1)
    groups = []
    units = []
    for text in texts:
        # Normalize typographic/OCR apostrophes in the translation copy only.
        # The source transcript is kept unchanged; this prevents dropped negation
        # on contractions such as isn’t / isn•t, a measured local-model error.
        text = text.translate(str.maketrans({"’": "'", "‘": "'", "ʼ": "'"}))
        text = re.sub(r"(?<=[A-Za-z])[•·](?=[A-Za-z])", "'", text)
        start = len(units)
        # Keep complete sentences together where possible, then bound token count.
        for sentence in re.split(r"(?<=[.!?])\s+", text):
            words = src.encode(sentence, out_type=str)
            for i in range(0,len(words),128):
                units.append(words[i:i+128]+["</s>"])
        groups.append((start,len(units)))
    results = translator.translate_batch(units, max_batch_size=6, beam_size=2, max_decoding_length=300) if units else []
    decoded = [tgt.decode(r.hypotheses[0]).strip() for r in results]
    print(json.dumps([" ".join(decoded[start:end]) for start,end in groups], ensure_ascii=False))
if __name__ == "__main__":
    main()
