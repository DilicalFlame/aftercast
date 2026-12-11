"""Check of the duplicate finder's picture rule:
    python python/test_dupes.py     (any Python with numpy and Pillow)
One noise picture, its copy smaller and in black and white, and a picture of the same layout
(a bright top, a dark bottom) with other detail: only the copy is a twin."""

import numpy as np
from PIL import Image

import assets


def layout(seed):
    g = np.random.default_rng(seed).integers(0, 255, (24, 32, 3)).astype(np.float32)
    g = g.repeat(10, 0).repeat(10, 1)  # detail in blocks, as large as a photo's
    g[:120] = g[:120] * 0.3 + 170  # a bright sky over dark land
    g[120:] *= 0.4
    return Image.fromarray(g.astype(np.uint8))


a = layout(1)
copy = a.resize((160, 120)).convert("L").convert("RGB")
other = layout(2)
items = [{"frames": [assets.detail(p)], "aspect": 4 / 3, "video": False} for p in (a, copy, other)]
pairs = [(i, j) for i, j, _ in assets.twins(items)]
assert pairs == [(0, 1)], pairs
assert assets.detail(Image.new("RGB", (64, 48), "white")) is None  # a blank frame tells nothing
print("dupes: ok")
