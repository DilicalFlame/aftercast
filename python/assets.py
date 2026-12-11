"""aftercast asset helper: picture vectors (SigLIP 2) and captions (Florence-2) on the GPU.
Runs in the GPU venv (tools/voice); models are fetched into --models on first use.

assets.py --models DIR vectors --in J    J: [{"id": 1, "image": "a.jpg", "tiles": 3}, ...]
assets.py --models DIR captions --in J   same jobs
assets.py --models DIR text --in J       J: ["a query", ...]
assets.py --models DIR dupes --in J      J: {"pictures": [{"id", "image", "tiles", "dur"}],
                                             "sounds": [{"id", "path", "dur"}], "ffmpeg": F}

A thumbnail of `tiles` frames side by side is cut back into its frames; a video's vector is
the mean of its frames, its caption is of the middle one. One JSON line a result, as it goes:
{"id": 1, "vec": [...]}, {"id": 1, "caption": "..."}, {"i": 0, "vec": [...]}, or
{"id": 1, "error": "..."} for a picture that cannot be read.
"""

import argparse
import json
import sys

VECTOR_MODEL = "google/siglip2-base-patch16-256"
CAPTION_MODEL = "florence-community/Florence-2-base"
BATCH = 16


def say(obj):
    print(json.dumps(obj), flush=True)


def frames(job):
    from PIL import Image

    img = Image.open(job["image"]).convert("RGB")
    n = max(1, job.get("tiles", 1))
    w = img.width // n
    return [img.crop((i * w, 0, (i + 1) * w, img.height)) for i in range(n)]


def readable(jobs):
    """(job, frames) for every job whose picture opens; the others are reported."""
    for job in jobs:
        try:
            yield job, frames(job)
        except Exception as e:  # noqa: BLE001 - any unreadable picture is skipped
            say({"id": job["id"], "error": str(e)})


def batches(items, n):
    batch = []
    for item in items:
        batch.append(item)
        if len(batch) == n:
            yield batch
            batch = []
    if batch:
        yield batch


def siglip(models):
    import torch
    from transformers import AutoModel, AutoProcessor

    proc = AutoProcessor.from_pretrained(VECTOR_MODEL, cache_dir=models)
    model = AutoModel.from_pretrained(VECTOR_MODEL, cache_dir=models, dtype=torch.float16)
    return proc, model.to("cuda").eval()


def unit(t):
    t = getattr(t, "pooler_output", t).float()
    return t / t.norm(dim=-1, keepdim=True)


def vectors(models, jobs):
    import torch

    proc, model = siglip(models)
    for batch in batches(readable(jobs), BATCH):
        pics = [f for _, fs in batch for f in fs]
        with torch.no_grad():
            inp = proc(images=pics, return_tensors="pt").to("cuda", torch.float16)
            v = unit(model.get_image_features(**inp))
        at = 0
        for job, fs in batch:
            mean = v[at:at + len(fs)].mean(dim=0)
            at += len(fs)
            say({"id": job["id"], "vec": [round(x, 5) for x in mean.tolist()]})


def text(models, queries):
    import torch

    proc, model = siglip(models)
    for start in range(0, len(queries), BATCH):
        part = queries[start:start + BATCH]
        with torch.no_grad():
            inp = proc(text=part, padding="max_length", max_length=64, truncation=True,
                       return_tensors="pt").to("cuda")
            v = unit(model.get_text_features(**inp))
        for i, row in enumerate(v.tolist()):
            say({"i": start + i, "vec": [round(x, 5) for x in row]})


def captions(models, jobs):
    import torch
    from transformers import AutoModelForImageTextToText, AutoProcessor

    proc = AutoProcessor.from_pretrained(CAPTION_MODEL, cache_dir=models)
    model = AutoModelForImageTextToText.from_pretrained(
        CAPTION_MODEL, cache_dir=models, dtype=torch.float16).to("cuda").eval()
    for batch in batches(readable(jobs), 8):
        pics = [fs[len(fs) // 2] for _, fs in batch]
        with torch.no_grad():
            inp = proc(text=["<CAPTION>"] * len(pics), images=pics,
                       return_tensors="pt").to("cuda", torch.float16)
            out = model.generate(**inp, max_new_tokens=40, num_beams=3)
        for (job, _), words in zip(batch, proc.batch_decode(out, skip_special_tokens=True)):
            say({"id": job["id"], "caption": words.strip()})


def dhashes(job):
    """A 64-bit difference hash of each frame of a thumbnail; None for a frame with too
    little in it (black, white, one colour) to tell anything by."""
    import numpy as np

    out = []
    for f in frames(job):
        g = np.asarray(f.convert("L").resize((9, 8)), dtype=np.int16)
        out.append(None if g.std() < 6 else (g[:, 1:] > g[:, :-1]).ravel())
    return out


def close_lengths(a, b):
    if not a or not b:
        return True
    return abs(a - b) <= max(1.0, 0.04 * max(a, b))


def print_of(ffmpeg, path):
    """A sound's shape: loudness in 24 bands, every quarter second, of its first 30 s."""
    import subprocess

    import numpy as np

    raw = subprocess.run([ffmpeg, "-v", "error", "-t", "30", "-i", path, "-ac", "1", "-ar", "8000",
                          "-f", "s16le", "-"], capture_output=True).stdout
    x = np.frombuffer(raw, np.int16).astype(np.float32)
    hop = 2000
    if len(x) < hop * 2:
        return None
    win = x[: len(x) // hop * hop].reshape(-1, hop) * np.hanning(hop)
    spec = np.abs(np.fft.rfft(win, axis=1))[:, 1:961].reshape(-1, 24, 40).sum(2)
    spec = np.log1p(spec)
    return (spec - spec.mean()) / (spec.std() + 1e-6)


def dupes(models, job):
    """Pairs that are one thing twice: pictures and videos whose frames match (the same
    footage under other names, sizes or formats), sounds whose shape matches. One line a
    pair: {"pair": [id, id], "kind": "picture" | "sound", "score": distance}."""
    import numpy as np

    pics = []
    for j in job.get("pictures", []):
        try:
            pics.append((j, dhashes(j)))
        except Exception as e:  # noqa: BLE001 - an unreadable thumbnail is skipped
            say({"id": j["id"], "error": str(e)})
    for i, (a, ha) in enumerate(pics):
        for b, hb in pics[i + 1:]:
            if len(ha) != len(hb) or not close_lengths(a.get("dur"), b.get("dur")):
                continue
            both = [(x, y) for x, y in zip(ha, hb) if x is not None and y is not None]
            if len(both) < max(1, len(ha) // 2):  # mostly blank: no telling
                continue
            dist = float(np.mean([(x != y).sum() for x, y in both]))
            if dist <= 6:
                say({"pair": [a["id"], b["id"]], "kind": "picture", "score": round(dist, 2)})
    snd = []
    for j in job.get("sounds", []):
        f = print_of(job["ffmpeg"], j["path"])
        if f is not None:
            snd.append((j, f))
    for i, (a, fa) in enumerate(snd):
        for b, fb in snd[i + 1:]:
            # One recording twice lasts the same to the frame; takes of a sound do not.
            da, db = a.get("dur") or 0, b.get("dur") or 0
            if abs(da - db) > max(0.15, 0.02 * max(da, db)):
                continue
            n = min(len(fa), len(fb))
            if n < 4 or abs(len(fa) - len(fb)) > 1:
                continue
            r = float(np.mean(fa[:n] * fb[:n]))  # correlation of the two shapes
            if r >= 0.95:
                say({"pair": [a["id"], b["id"]], "kind": "sound", "score": round(1 - r, 3)})


def main():
    p = argparse.ArgumentParser()
    p.add_argument("--models", required=True)
    p.add_argument("--in", dest="inp", required=True)
    p.add_argument("what", choices=["vectors", "captions", "text", "dupes"])
    args = p.parse_args()
    with open(args.inp, encoding="utf-8") as f:
        jobs = json.load(f)
    if not jobs:
        return
    {"vectors": vectors, "captions": captions, "text": text, "dupes": dupes}[args.what](args.models, jobs)


if __name__ == "__main__":
    sys.exit(main())
