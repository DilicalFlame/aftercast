"""aftercast asset helper: picture vectors (SigLIP 2) and captions (Florence-2) on the GPU.
Runs in the GPU venv (tools/voice); models are fetched into --models on first use.

assets.py --models DIR vectors --in J    J: [{"id": 1, "image": "a.jpg", "tiles": 3}, ...]
assets.py --models DIR captions --in J   same jobs
assets.py --models DIR text --in J       J: ["a query", ...]
assets.py --models DIR dupes --in J      J: {"pictures": [{"id", "aspect", "video",
                                             "frames": [{"image", "tiles"}]}], "sounds": [{"id", "path"}]}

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


def ready(name, folder):
    """The model whole in the folder: fetched the first time."""
    import models

    try:
        return models.folder(name, folder)
    except Exception:  # not there, or not all of it
        return models.folder(name, folder, download=True)


def siglip(models):
    import torch
    from transformers import AutoModel, AutoProcessor

    ready(VECTOR_MODEL, models)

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

    ready(CAPTION_MODEL, models)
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


def detail(img):
    """A frame's fine detail: its brightness at 32 x 32 less its own blur, unit length; None
    for a frame with too little in it (black, white, one colour) to tell anything by. Brightness
    alone, so a black-and-white or recoloured copy still matches; detail alone, so two pictures
    of one layout (a sky above land, a sign on blue) do not."""
    import numpy as np
    from PIL import Image, ImageFilter

    s = img.convert("L").resize((32, 32), Image.BILINEAR)
    d = (np.asarray(s, np.float32) - np.asarray(s.filter(ImageFilter.GaussianBlur(2)), np.float32)).ravel()
    return None if d.std() < 2 else d / np.linalg.norm(d)


def twins(items, need=0.9):
    """Pairs of items one picture or footage: [(i, j, score)]. An item is {"frames": [vectors],
    "aspect", "video"}; each frame finds its best match in the other item; a picture pair must
    match at `need`, a video pair in at least two frames and in most of one of the two."""
    import numpy as np

    keep = [k for k, x in enumerate(items) if x["frames"]]
    if not keep:
        return []
    F = np.concatenate([np.stack(items[k]["frames"]) for k in keep])
    owner = np.concatenate([np.full(len(items[k]["frames"]), k) for k in keep])
    best = {}  # (a, b) -> {frame of a: its best match in b}
    for s in range(0, len(F), 2048):
        G = F[s:s + 2048] @ F.T
        for fi, fj in zip(*np.nonzero(G >= need)):
            a, b = int(owner[s + fi]), int(owner[fj])
            if a != b:
                d = best.setdefault((a, b), {})
                d[s + fi] = max(d.get(s + fi, 0.0), float(G[fi, fj]))
    out = []
    for (a, b), da in best.items():
        if a > b:
            continue
        A, B = items[a], items[b]
        if A["video"] != B["video"] or abs(A["aspect"] / B["aspect"] - 1) > 0.05:
            continue
        db = best.get((b, a), {})
        if A["video"]:
            share = max(len(da) / len(A["frames"]), len(db) / len(B["frames"]))
            if min(len(da), len(db)) < 2 or share < 0.7:
                continue
        out.append((a, b, round(float(np.mean(list(da.values()))), 3)))
    return out


def dupes(models, job):
    """Pairs that are one thing twice: pictures and videos whose frames match in their detail
    (the same picture or footage under other names, sizes, formats or colours; a long video by
    the frames of its parts), sounds whose files are the same to the byte (other takes of a
    sound, its version with or without reverb, are kept). One line a pair:
    {"pair": [id, id], "kind": "picture" | "sound", "score": match}."""
    import hashlib

    items = []
    for j in job.get("pictures", []):
        fs = []
        for f in j["frames"]:
            try:
                fs += [d for d in map(detail, frames(f)) if d is not None]
            except Exception as e:  # noqa: BLE001 - an unreadable thumbnail is skipped
                say({"id": j["id"], "error": str(e)})
        items.append({"frames": fs, "aspect": j["aspect"], "video": j["video"]})
    pics = job.get("pictures", [])
    for a, b, score in twins(items):
        say({"pair": [pics[a]["id"], pics[b]["id"]], "kind": "picture", "score": score})
    seen = {}
    for j in job.get("sounds", []):
        try:
            with open(j["path"], "rb") as f:
                h = hashlib.file_digest(f, "sha1").hexdigest()
        except OSError as e:
            say({"id": j["id"], "error": str(e)})
            continue
        if h in seen:
            say({"pair": [seen[h], j["id"]], "kind": "sound", "score": 1.0})
        else:
            seen[h] = j["id"]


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
