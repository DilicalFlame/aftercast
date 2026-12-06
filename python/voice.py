"""aftercast voice helper (stage `voice`), installed by aftercast setup into <home>/tools/voice.

How each sentence sounds: emotion2vec+ scores (on the GPU when there is one), loudness and
median pitch. aftercast compares them with the speaker's own usual voice in the recording.

voice.py --model OWNER/REPO --models DIR --download          fetch the model (once)
voice.py --model ... --models DIR --check                    print versions if it can run
voice.py --model ... --models DIR --audio W --tasks T --out O
    W: 16 kHz mono 16-bit WAV. T: {"sentences": [{"s", "start", "end"}]} in seconds.
    O: {"answers": [{"s", "scores": {label: p}, "loud_db", "pitch_hz"}]}.
    Prints "progress <0..1>".
"""

import argparse
import json
import sys
import wave

import numpy as np

RATE = 16000
# The model hears at least this much: shorter sentences get the audio around them.
MIN_S = 1.0
FRAME = 640  # 40 ms
HOP = 160  # 10 ms
GATE_DB = -55.0  # frames quieter than this are pauses
F0_MIN, F0_MAX = 70.0, 400.0


def model_dir(spec, models, download):
    from huggingface_hub import snapshot_download

    return snapshot_download(spec, cache_dir=models, local_files_only=not download)


def frames(x):
    if len(x) < FRAME:
        x = np.pad(x, (0, FRAME - len(x)))
    n = 1 + (len(x) - FRAME) // HOP
    idx = np.arange(FRAME)[None, :] + HOP * np.arange(n)[:, None]
    return x[idx]


def loudness_and_pitch(x):
    """RMS loudness (dBFS) of the voiced frames and their median pitch (Hz, or None)."""
    f = frames(x)
    rms = np.sqrt(np.mean(f * f, axis=1) + 1e-12)
    db = 20 * np.log10(rms)
    voiced = f[db > GATE_DB]
    if len(voiced) == 0:
        return float(np.max(db)), None
    loud = float(20 * np.log10(np.sqrt(np.mean(voiced * voiced)) + 1e-12))
    # Autocorrelation pitch: the strongest repeat between 2.5 and 14 ms is the period.
    v = voiced - voiced.mean(axis=1, keepdims=True)
    spec = np.fft.rfft(v * np.hanning(FRAME), n=2 * FRAME, axis=1)
    ac = np.fft.irfft(np.abs(spec) ** 2, axis=1)[:, :FRAME]
    ac /= ac[:, :1] + 1e-12
    lo, hi = int(RATE / F0_MAX), int(RATE / F0_MIN)
    lag = lo + np.argmax(ac[:, lo:hi], axis=1)
    strength = ac[np.arange(len(ac)), lag]
    f0 = RATE / lag[strength > 0.5]
    return loud, (float(np.median(f0)) if len(f0) >= 3 else None)


def main():
    p = argparse.ArgumentParser()
    p.add_argument("--model", required=True, help="Hugging Face owner/repo")
    p.add_argument("--models", required=True)
    p.add_argument("--download", action="store_true")
    p.add_argument("--check", action="store_true")
    p.add_argument("--audio")
    p.add_argument("--tasks")
    p.add_argument("--out")
    args = p.parse_args()
    if args.download:
        print(model_dir(args.model, args.models, True), flush=True)
        return
    path = model_dir(args.model, args.models, False)
    import torch
    from funasr import AutoModel

    device = "cuda" if torch.cuda.is_available() else "cpu"
    if args.check:
        print(f"torch {torch.__version__} on {device}, {args.model}", flush=True)
        return
    if not (args.audio and args.tasks and args.out):
        p.error("--audio, --tasks and --out are required")
    with open(args.tasks, encoding="utf-8") as f:
        sentences = json.load(f)["sentences"]
    with wave.open(args.audio) as w:
        if w.getframerate() != RATE or w.getnchannels() != 1 or w.getsampwidth() != 2:
            sys.exit(f"{args.audio}: want 16 kHz mono 16-bit")
        pcm = np.frombuffer(w.readframes(w.getnframes()), dtype=np.int16)
    model = AutoModel(model=path, device=device, disable_update=True, disable_pbar=True)
    out = []
    for i, s in enumerate(sentences):
        a, b = s["start"], s["end"]
        mid, half = (a + b) / 2, max(b - a, MIN_S) / 2
        a2, b2 = max(0.0, mid - half), mid + half
        clip = pcm[int(a2 * RATE) : int(b2 * RATE)].astype(np.float32) / 32768
        own = pcm[int(a * RATE) : int(b * RATE)].astype(np.float32) / 32768
        if len(clip) < RATE // 4:
            continue
        r = model.generate(clip, granularity="utterance", extract_embedding=False, disable_pbar=True)[0]
        scores = {
            label.split("/")[-1]: round(float(score), 4)
            for label, score in zip(r["labels"], r["scores"])
        }
        loud, pitch = loudness_and_pitch(own if len(own) else clip)
        out.append(
            {
                "s": s["s"],
                "scores": scores,
                "loud_db": round(loud, 2),
                "pitch_hz": None if pitch is None else round(pitch, 1),
            }
        )
        print(f"progress {(i + 1) / len(sentences):.4f}", flush=True)
    with open(args.out, "w", encoding="utf-8") as f:
        json.dump({"answers": out}, f, ensure_ascii=False)
    print("progress 1.0", flush=True)


if __name__ == "__main__":
    main()
