"""The models Aftercast fetches: one list (models.json beside this), one way in.

Every helper asks here for its model. What is fetched is held against the list: a file that
came down broken is known by its checksum and fetched again. A model of the owner's own
choosing that is not on the list is fetched as it is.

models.py --models DIR --get ID      fetch it, or make whole what is there
    Prints "progress <0..1>".
"""

import argparse
import hashlib
import json
import os
import sys
import threading
import urllib.request

HERE = os.path.dirname(os.path.abspath(__file__))
TRIES = 2


def listed():
    with open(os.path.join(HERE, "models.json"), encoding="utf-8") as f:
        return json.load(f)


def known(repo, name):
    """The size and checksum the list has for a file of a repo."""
    for m in listed():
        if m.get("repo") == repo:
            for f in m["files"]:
                if f[0] == name:
                    return f[1], f[2]
    return None


def whole(path, size, sha):
    if os.path.getsize(path) != size:
        return False
    h = hashlib.sha256()
    with open(path, "rb") as f:
        while part := f.read(1 << 20):
            h.update(part)
    return h.hexdigest() == sha


def sure(name, size, sha, fetch):
    """What `fetch(again)` brought, whole: once more if it is not."""
    for again in range(TRIES):
        path = fetch(again > 0)
        if whole(path, size, sha):
            return path
        print(f"{name} came down broken", file=sys.stderr, flush=True)
    os.remove(path)
    raise SystemExit(f"{name} comes down broken: try again later")


def file(repo, name, models, download=False):
    """A file of a Hugging Face repo, from the folder of models. `download`: fetched if missing."""
    from huggingface_hub import hf_hub_download

    want = known(repo, name)
    if not download or not want:
        return hf_hub_download(repo, name, cache_dir=models, local_files_only=not download)
    return sure(name, *want, lambda again: hf_hub_download(repo, name, cache_dir=models, force_download=again))


def folder(repo, models, download=False):
    """All of a repo."""
    from huggingface_hub import snapshot_download

    path = snapshot_download(repo, cache_dir=models, local_files_only=not download)
    if download:
        for m in listed():
            if m.get("repo") == repo:
                for f in m["files"]:
                    file(repo, f[0], models, True)
    return path


def address(url, name, size, sha, to):
    """A file from an address of its own, into the folder `to`."""
    path = os.path.join(to, name)
    if os.path.exists(path) and whole(path, size, sha):
        return path

    def fetch(_):
        os.makedirs(to, exist_ok=True)
        part = path + ".part"
        with urllib.request.urlopen(url, timeout=60) as r, open(part, "wb") as f:
            while got := r.read(1 << 18):
                f.write(got)
        return part

    os.replace(sure(name, size, sha, fetch), path)
    return path


def weight(folder):
    """How much is in a folder, files that are still coming too."""
    return sum(os.path.getsize(os.path.join(d, f)) for d, _, fs in os.walk(folder) for f in fs if not os.path.islink(os.path.join(d, f)))


def get(id, models):
    m = next((m for m in listed() if m["id"] == id), None)
    if not m:
        raise SystemExit(f"{id}: no such model")
    root = os.path.join(models, m.get("dir", ""))
    os.makedirs(root, exist_ok=True)
    total, before, over = sum(f[1] for f in m["files"]), weight(root), threading.Event()

    def tell():
        while not over.wait(0.5):
            try:
                print(f"progress {min(0.99, max(0, weight(root) - before) / total):.3f}", flush=True)
            except OSError:
                pass  # a file that was there a moment ago was given its name

    threading.Thread(target=tell, daemon=True).start()
    try:
        # Most read more than the one big file: their words, their settings.
        if m.get("repo") and len(m["files"]) == 1 and not m["files"][0][0].endswith((".gguf", ".onnx")):
            folder(m["repo"], root, True)
        for f in m["files"]:
            if m.get("repo"):
                file(m["repo"], f[0], root, True)
            else:
                address(f[3] if len(f) > 3 else m["url"] + f[0], *f[:3], root)
    finally:
        over.set()
    print("progress 1.0", flush=True)


def main():
    p = argparse.ArgumentParser()
    p.add_argument("--models", required=True, help="the folder of models")
    p.add_argument("--get", required=True, metavar="ID")
    args = p.parse_args()
    get(args.get, args.models)


if __name__ == "__main__":
    main()
