"""Who speaks when: the talk of a recording divided by voice, on this computer.

who.py --models DIR --audio W --tasks T --out O
    W: 16 kHz mono 16-bit WAV.
    T: {"lines": [[[start, end], ...words]], "people": N or 0 (find out), "most": M}.
    O: {"voices": [[...], ...], "words": [[n, ...] for each line]}: for each word whose it
        is, from 1, as they first speak, and what each voice is like.
    or T: {"voice": [[start, end], ...]}: stretches of one person. O: {"voice": [...]}.
    Prints "progress <0..1>".

A voice is the mean of the embeddings of what is surely that person's: compare two by their
product (each has length 1).
"""

import argparse
import json
import os
import sys
import wave

import numpy as np

RATE = 16000
WINDOW = 10 * RATE
STEP = WINDOW // 4
# What the segmentation model tells apart in a window: nobody, one of three, two of them.
SETS = [(), (0,), (1,), (2,), (0, 1), (0, 2), (1, 2)]
# Less of somebody alone than this in a window is not enough to know the voice by.
LEAST_S = 0.8
# Two voices nearer than this are one person.
NEAR = 0.5
# Somebody heard less than this, and less than this part of the talk, is nobody of their own.
SOME_S, SOME = 8.0, 0.02


def session(path):
    import onnxruntime as ort

    o = ort.SessionOptions()
    o.log_severity_level = 3
    return ort.InferenceSession(path, o, providers=["CPUExecutionProvider"])


def mel_bank(bins=80, size=512, low=20.0, high=8000.0):
    mel = lambda f: 1127.0 * np.log(1.0 + f / 700.0)
    at = mel(np.arange(size // 2) * RATE / size)
    edges = np.linspace(mel(low), mel(high), bins + 2)
    up = (at[None] - edges[:-2, None]) / (edges[1:-1] - edges[:-2])[:, None]
    down = (edges[2:, None] - at[None]) / (edges[2:] - edges[1:-1])[:, None]
    return np.maximum(0.0, np.minimum(up, down)).astype(np.float32)


BANK = mel_bank()


def features(x):
    """The 80 bands the voice model hears, 100 times a second, less their mean (as Kaldi makes them)."""
    n = 1 + (len(x) - 400) // 160
    f = x[np.arange(400)[None] + 160 * np.arange(n)[:, None]] * 32768.0
    f = f - f.mean(axis=1, keepdims=True)
    f = np.concatenate([f[:, :1] * 0.03, f[:, 1:] - 0.97 * f[:, :-1]], axis=1) * np.hamming(400)
    p = np.abs(np.fft.rfft(f, n=512, axis=1)[:, :256]) ** 2
    b = np.log(np.maximum(p @ BANK.T, 1.1920929e-07)).astype(np.float32)
    return b - b.mean(axis=0)


def unit(v):
    return v / (np.linalg.norm(v, axis=-1, keepdims=True) + 1e-9)


def heard(seg, pcm, tell):
    """For each window, who of its three is heard in each of its frames."""
    starts = list(range(0, max(1, len(pcm) - WINDOW + STEP), STEP))
    take = seg.get_inputs()[0].name
    sets = np.zeros((len(SETS), 3), np.float32)
    for i, s in enumerate(SETS):
        sets[i, list(s)] = 1
    out = []
    for i, at in enumerate(starts):
        x = pcm[at : at + WINDOW]
        x = np.pad(x, (0, WINDOW - len(x)))
        y = seg.run(None, {take: x[None, None].astype(np.float32)})[0][0]
        out.append(sets[y.argmax(axis=1)])
        tell((i + 1) / len(starts))
    return starts, np.stack(out)


def voices(emb, pcm, starts, talk, tell):
    """An embedding for each of each window who says enough alone, by how much of it there is."""
    take, frames = emb.get_inputs()[0].name, talk.shape[1]
    spread = WINDOW / frames
    found = []
    for i, at in enumerate(starts):
        for s in range(3):
            alone = (talk[i, :, s] > 0) & (talk[i].sum(axis=1) == 1)
            if alone.sum() * spread < LEAST_S * RATE:
                continue
            edges = np.flatnonzero(np.diff(np.r_[0, alone.astype(np.int8), 0]))
            parts = [pcm[at + int(a * spread) : at + int(b * spread)] for a, b in zip(edges[::2], edges[1::2])]
            x = np.concatenate(parts)
            if len(x) < LEAST_S * RATE:
                continue
            v = emb.run(None, {take: features(x)[None]})[0][0]
            found.append((i, s, len(x) / RATE, unit(v)))
        tell((i + 1) / len(starts))
    return found


def grouped(vecs, weights, people, near):
    """Which voice each belongs to: the two nearest groups become one until none are near, or
    there are as many as there should be."""
    n = len(vecs)
    like = np.array(vecs @ vecs.T, np.float64)
    weight = np.array(weights, np.float64)
    of = np.arange(n)
    np.fill_diagonal(like, -2)
    left = n
    while left > 1:
        a, b = divmod(int(like.argmax()), n)
        if (people and left <= people) or (not people and like[a, b] < near):
            break
        # The mean nearness of all in one to all in the other.
        new = (like[a] * weight[a] + like[b] * weight[b]) / (weight[a] + weight[b])
        gone = like[a] <= -2
        like[a] = like[:, a] = np.where(gone | (like[b] <= -2), -2, new)
        like[a, a] = -2
        like[b] = like[:, b] = -2
        weight[a] += weight[b]
        of[of == b] = a
        left -= 1
    return of


def means(vecs, weights, of):
    return {g: unit((vecs[of == g] * weights[of == g, None]).sum(axis=0)) for g in np.unique(of)}


def cluster(vecs, weights, people, most):
    """The voices there are, and which each embedding is of."""
    # Long ones say who there is; the short ones then go to the nearest.
    sure = weights >= min(2.0, np.median(weights))
    of = grouped(vecs[sure], weights[sure], 0, NEAR)
    own, share = weights[sure], {}
    for g in np.unique(of):
        share[g] = own[of == g].sum()
    total = sum(share.values())
    big = [g for g in share if share[g] >= min(SOME_S, SOME * total * 2) and share[g] >= SOME * total]
    big = sorted(big or [max(share, key=share.get)], key=lambda g: -share[g])
    centre = means(vecs[sure], own, of)
    mid = np.stack([centre[g] for g in big])
    want = people or most
    if people and len(big) < people:
        # Told there are more than are far enough apart: divided further.
        of = grouped(vecs[sure], own, people, NEAR)
        centre = means(vecs[sure], own, of)
        mid = np.stack(list(centre.values()))
    elif len(big) > want:
        again = grouped(mid, np.array([share[g] for g in big]), want, NEAR)
        mid = np.stack(list(means(mid, np.array([share[g] for g in big]), again).values()))
    # Settled once more around what they turned out to be.
    for _ in range(3):
        of = (vecs @ mid.T).argmax(axis=1)
        mid = np.stack([unit((vecs[of == k] * weights[of == k, None]).sum(axis=0)) if (of == k).any() else mid[k] for k in range(len(mid))])
    return mid, (vecs @ mid.T).argmax(axis=1)


def activity(length, starts, talk, found, of, count):
    """How surely each person speaks in each hundredth of a second."""
    frames = talk.shape[1]
    out, seen = np.zeros((length, count), np.float32), np.zeros(length, np.float32)
    # The middle of a window hears best.
    shape = np.hanning(WINDOW // (RATE // 100) + 2)[1:-1].astype(np.float32) + 0.05
    at = (np.arange(len(shape)) * frames // len(shape)).clip(0, frames - 1)
    whose = {}
    for (i, s, _, _), g in zip(found, of):
        whose.setdefault(i, {})[s] = g
    for i, start in enumerate(starts):
        a = start // (RATE // 100)
        n = min(len(shape), length - a)
        if n <= 0:
            continue
        seen[a : a + n] += shape[:n]
        for s, g in whose.get(i, {}).items():
            out[a : a + n, g] += talk[i, at[:n], s] * shape[:n]
    return out / np.maximum(seen, 1e-6)[:, None]


def spoken(act, lines):
    """Whose each word is: what is heard in it, steadied by the words beside it."""
    out = []
    for words in lines:
        score = np.zeros((len(words), act.shape[1]))
        for k, (a, b) in enumerate(words):
            i, j = int(a * 100), max(int(b * 100), int(a * 100) + 1)
            score[k] = act[i:j].sum(axis=0) + 1e-4
        if not len(words):
            out.append([])
            continue
        # The likeliest run of people: a change costs as much as a fifth of a second of talk.
        cost = 20.0
        best, back = score[0].copy(), []
        for row in score[1:]:
            k = int(best.argmax())
            stay = best >= best[k] - cost
            back.append(np.where(stay, np.arange(len(best)), k))
            best = np.where(stay, best, best[k] - cost) + row
        k = int(best.argmax())
        run = [k]
        for row in reversed(back):
            k = int(row[k])
            run.append(k)
        out.append(run[::-1])
    return out


def told(voice):
    return [round(float(x), 5) for x in voice]


def like(pcm, parts, models):
    """What the voice in these stretches is like."""
    emb = session(os.path.join(models, "voice.onnx"))
    vecs, weights = [], []
    for a, b in parts:
        x = pcm[int(a * RATE) : int(b * RATE)]
        if len(x) >= LEAST_S * RATE:
            vecs.append(unit(emb.run(None, {emb.get_inputs()[0].name: features(x)[None]})[0][0]))
            weights.append(len(x))
    if not vecs:
        sys.exit("too little of this voice to know it by")
    return unit((np.stack(vecs) * np.array(weights)[:, None]).sum(axis=0))


def who(pcm, lines, people, most, models, tell=lambda f: None):
    seg = session(os.path.join(models, "segmentation.onnx"))
    emb = session(os.path.join(models, "voice.onnx"))
    starts, talk = heard(seg, pcm, lambda f: tell(0.4 * f))
    found = voices(emb, pcm, starts, talk, lambda f: tell(0.4 + 0.58 * f))
    if not found:
        return {"voices": [], "words": [[0] * len(l) for l in lines]}
    vecs = np.stack([f[3] for f in found])
    weights = np.array([f[2] for f in found])
    mid, of = cluster(vecs, weights, people, most)
    act = activity(len(pcm) // (RATE // 100) + 1, starts, talk, found, of, len(mid))
    runs = spoken(act, lines)
    # Numbered as they first speak; one who says no word is left out.
    order = list(dict.fromkeys(k for run in runs for k in run))
    return {"voices": [told(mid[k]) for k in order], "words": [[order.index(k) + 1 for k in run] for run in runs]}


def main():
    p = argparse.ArgumentParser()
    p.add_argument("--models", required=True)
    p.add_argument("--audio", required=True)
    p.add_argument("--tasks", required=True)
    p.add_argument("--out", required=True)
    args = p.parse_args()
    with open(args.tasks, encoding="utf-8") as f:
        t = json.load(f)
    with wave.open(args.audio) as w:
        if w.getframerate() != RATE or w.getnchannels() != 1 or w.getsampwidth() != 2:
            sys.exit(f"{args.audio}: want 16 kHz mono 16-bit")
        pcm = np.frombuffer(w.readframes(w.getnframes()), dtype=np.int16).astype(np.float32) / 32768
    if "voice" in t:
        got = {"voice": told(like(pcm, t["voice"], args.models))}
    else:
        got = who(pcm, t["lines"], t.get("people", 0), t.get("most", 8), args.models, lambda f: print(f"progress {f:.3f}", flush=True))
    with open(args.out, "w", encoding="utf-8") as f:
        json.dump(got, f)
    print("progress 1.0", flush=True)


if __name__ == "__main__":
    main()
