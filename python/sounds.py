"""Sounds that are not speech: laughter, applause, music, a door, rain. On this computer.

sounds.py --model FILE --audio W --tasks T --out O
    W: 16 kHz mono 16-bit WAV. T: {"speech": [[start, end], ...]}: where somebody speaks.
    O: {"sounds": [{"kind", "start", "end", "p"}]}, in order.
    Prints "progress <0..1>".

Music is heard under speech too, and told once, where it begins; the others only between.
"""

import argparse
import json
import sys
import wave

import numpy as np

RATE = 16000
HOP = 0.48  # the model looks at 0.96 s, twice a second
PIECE = 60
# What is told, and the classes of AudioSet that are it.
KINDS = {
    "laughter": [13, 14, 15, 16, 17, 18],
    "applause": [58, 62],
    "cheering": [61],
    "music": range(132, 277),
    "door": [348, 350, 351, 352],
    "doorbell": [349],
    "knock": [353],
    "rain": [283, 284, 285],
    "thunder": [280, 281],
    "siren": [316, 317, 318, 319, 390, 391],
    "dog": [69, 70, 71],
    "phone": [383, 384, 385],
}
SURE = 0.35
# Of music: surer, longer, and a break in it is part of it.
MUSIC_SURE, MUSIC_LEAST_S, MUSIC_BREAK_S = 0.45, 4.0, 8.0
BREAK_S = 1.5


def scores(model, pcm, tell):
    import onnxruntime as ort

    o = ort.SessionOptions()
    o.log_severity_level = 3
    s = ort.InferenceSession(model, o, providers=["CPUExecutionProvider"])
    take, step = s.get_inputs()[0].name, int(HOP * RATE)
    each, out = PIECE * step * 2, []
    for at in range(0, len(pcm), each):
        # A little more, so that the last looks are whole, and then only its own.
        x = pcm[at : at + each + step]
        y = s.run(None, {take: np.pad(x, (0, max(0, 2 * step - len(x))))})[0]
        out.append(y[: each // step])
        tell(min(1.0, (at + each) / len(pcm)))
    return np.concatenate(out) if out else np.zeros((0, 521), np.float32)


def found(y, speech):
    """The stretches of each kind, from the scores of each look."""
    middle = np.arange(len(y)) * HOP + HOP
    said = np.zeros(len(y), bool)
    for a, b in speech:
        said |= (middle > a - 0.2) & (middle < b + 0.2)
    p = {k: y[:, list(c)].max(axis=1) for k, c in KINDS.items()}
    p["music"] = y[:, 132]
    out = []
    for kind, of in p.items():
        music = kind == "music"
        on = of >= MUSIC_SURE if music else (of >= SURE) & ~said
        apart = MUSIC_BREAK_S if music else BREAK_S
        runs = []
        for i in np.flatnonzero(on):
            if runs and (i - runs[-1][1]) * HOP <= apart:
                runs[-1][1] = i
            else:
                runs.append([i, i])
        for a, b in runs:
            start, end = a * HOP + HOP / 2, b * HOP + 1.5 * HOP
            if music and (end - start < MUSIC_LEAST_S or on[a : b + 1].mean() < 0.4):
                continue
            out.append({"kind": kind, "start": round(start, 2), "end": round(end, 2), "p": round(float(of[a : b + 1].max()), 2)})
    # Of two that are the same moment the surer: clapping is heard in rain, and rain in it.
    out.sort(key=lambda s: -s["p"])
    kept = []
    for s in out:
        if s["kind"] != "music" and any(k["kind"] != "music" and s["start"] < k["end"] and k["start"] < s["end"] for k in kept):
            continue
        kept.append(s)
    return sorted(kept, key=lambda s: s["start"])


def main():
    p = argparse.ArgumentParser()
    for name in ("model", "audio", "tasks", "out"):
        p.add_argument("--" + name, required=True)
    args = p.parse_args()
    with wave.open(args.audio) as w:
        if w.getframerate() != RATE or w.getnchannels() != 1 or w.getsampwidth() != 2:
            sys.exit(f"{args.audio}: want 16 kHz mono 16-bit")
        pcm = np.frombuffer(w.readframes(w.getnframes()), dtype=np.int16).astype(np.float32) / 32768
    with open(args.tasks, encoding="utf-8") as f:
        speech = json.load(f)["speech"]
    y = scores(args.model, pcm, lambda f: print(f"progress {f:.3f}", flush=True))
    with open(args.out, "w", encoding="utf-8") as f:
        json.dump({"sounds": found(y, speech)}, f)
    print("progress 1.0", flush=True)


if __name__ == "__main__":
    main()
