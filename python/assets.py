"""aftercast asset helper: picture vectors (SigLIP 2) and captions (Florence-2) on the GPU.
Runs in the GPU venv (tools/voice); models are fetched into --models on first use.

assets.py --models DIR vectors --in J    J: [{"id": 1, "image": "a.jpg", "tiles": 3}, ...]
assets.py --models DIR captions --in J   same jobs
assets.py --models DIR text --in J       J: ["a query", ...]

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


def main():
    p = argparse.ArgumentParser()
    p.add_argument("--models", required=True)
    p.add_argument("--in", dest="inp", required=True)
    p.add_argument("what", choices=["vectors", "captions", "text"])
    args = p.parse_args()
    with open(args.inp, encoding="utf-8") as f:
        jobs = json.load(f)
    if not jobs:
        return
    {"vectors": vectors, "captions": captions, "text": text}[args.what](args.models, jobs)


if __name__ == "__main__":
    sys.exit(main())
