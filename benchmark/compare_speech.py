"""Temporary: compare speech models on EdAcc, people chatting in English with many accents."""

import json
import os
import re
import subprocess
import sys
import wave
from io import BytesIO
from pathlib import Path

CLIP_SECONDS, SPEAKERS, RATE, GAP = 75, 14, 16000, 0.4
SOUNDS = Path("/tmp/clips")


def prepare():
    import numpy as np
    import pyarrow.parquet as pq
    import soundfile
    import soxr
    from huggingface_hub import snapshot_download

    folder = snapshot_download("edinburghcstr/edacc", repo_type="dataset", allow_patterns="data/validation-*")
    clips = {}
    for shard in sorted(Path(folder, "data").glob("*.parquet")):
        for batch in pq.ParquetFile(shard).iter_batches(64):
            for row in batch.to_pylist():
                accent = row["accent"]
                clip = clips.setdefault(accent, {"speaker": row["speaker"], "words": [], "sound": [], "seconds": 0})
                if row["speaker"] != clip["speaker"] or clip["seconds"] >= CLIP_SECONDS:
                    continue
                if "IGNORE" in row["text"] or "overlap" in row["text"].lower() or "foreign" in row["text"].lower():
                    continue
                words = re.sub(r"<[^>]*>", " ", row["text"]).split()
                if len(words) < 5:
                    continue
                sound, rate = soundfile.read(BytesIO(row["audio"]["bytes"]), dtype="float32")
                sound = soxr.resample(sound if sound.ndim == 1 else sound.mean(1), rate, RATE)
                clip["words"] += words
                clip["sound"] += [sound, np.zeros(int(GAP * RATE), "float32")]
                clip["seconds"] += len(sound) / RATE + GAP
    SOUNDS.mkdir(exist_ok=True)
    full = {accent: clip for accent, clip in clips.items() if clip["seconds"] >= CLIP_SECONDS * 0.7}
    for accent, clip in sorted(full.items())[:SPEAKERS]:
        name = re.sub(r"\W+", "-", accent.lower())
        with wave.open(str(SOUNDS / f"{name}.wav"), "wb") as out:
            out.setnchannels(1), out.setsampwidth(2), out.setframerate(RATE)
            out.writeframes((np.concatenate(clip["sound"]).clip(-1, 1) * 32767).astype("<i2").tobytes())
        (SOUNDS / f"{name}.txt").write_text(" ".join(clip["words"]))
        print(name, clip["speaker"], round(clip["seconds"]), len(clip["words"]))


def score(label, results):
    import jiwer
    import pronouncing
    from whisper_normalizer.english import EnglishTextNormalizer

    tidy = EnglishTextNormalizer()

    def sounds(word):
        return {re.sub(r"\d", "", phones) for phones in pronouncing.phones_for_word(word)}

    wrong = total = alike = 0
    seconds = length = 0
    each, swaps = {}, []
    for result in results:
        path = Path(result["file"])
        said, heard = tidy(path.with_suffix(".txt").read_text()), tidy(result["text"])
        out = jiwer.process_words(said, heard)
        errors = out.substitutions + out.deletions + out.insertions
        words = len(out.references[0])
        wrong, total = wrong + errors, total + words
        each[path.stem] = round(100 * errors / words, 1)
        for chunk in out.alignments[0]:
            if chunk.type == "substitute":
                pairs = zip(out.references[0][chunk.ref_start_idx:chunk.ref_end_idx],
                            out.hypotheses[0][chunk.hyp_start_idx:chunk.hyp_end_idx])
                for a, b in pairs:
                    if sounds(a) & sounds(b):
                        alike += 1
                        swaps.append(f"{a}>{b}")
        with wave.open(str(path)) as sound:
            length += sound.getnframes() / RATE
        seconds += result["seconds"]
    print("RESULT", json.dumps({"label": label, "wrong_percent": round(100 * wrong / total, 2), "words": total,
          "sound_alikes": alike, "speed": round(seconds / length, 3), "each": each, "swaps": swaps}), flush=True)
    for result in results[:2]:
        print("TEXT", label, result["text"][:600])


SETTINGS = {
    "now": {}, "flash": {"FLASH": "1"}, "beam": {"FLASH": "1", "BEAM": "1"},
    "beam+context": {"FLASH": "1", "BEAM": "1", "CONTEXT": "1"},
}


def whisper(model, label):
    flags = SETTINGS[label]
    run = subprocess.run(["target/release/examples/hear", model, *map(str, sorted(SOUNDS.glob("*.wav")))],
                         env=os.environ | flags, stdout=subprocess.PIPE, text=True, check=True)
    score(f"{Path(model).stem} {label}", [json.loads(line) for line in run.stdout.splitlines()])


def parakeet():
    import time

    import onnx_asr

    model = onnx_asr.load_model("nemo-parakeet-tdt-0.6b-v3", quantization="int8")
    model = model.with_vad(onnx_asr.load_vad("silero"))
    results = []
    for path in sorted(SOUNDS.glob("*.wav")):
        start = time.time()
        text = " ".join(part.text for part in model.recognize(str(path)))
        results.append({"file": str(path), "seconds": time.time() - start, "text": text})
    score("parakeet-tdt-0.6b-v3 int8", results)


if __name__ == "__main__":
    {"prepare": prepare, "whisper": whisper, "parakeet": parakeet}[sys.argv[1]](*sys.argv[2:])
