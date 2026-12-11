"""aftercast motion: sound for an animation.

  motion.py mix --in job.json     places sounds on the page's beats, writes one WAV, and says
                                  how far each landed from its beat
  motion.py synth DIR             writes a small kit of sounds made from nothing
  motion.py cutout IMG OUT [--pockets] [--tolerance N]
                                  the flat background of an illustration made clear
  motion.py grid IMG OUT          the picture with a labelled pixel grid, to read pin places off
  motion.py track VIDEO OUT --point X,Y [--point ...]
                                  points followed through a clip (OpenCV optical flow)
  motion.py matte IN OUT --models DIR [--ffmpeg F]
                                  a person cut out of a picture or video (MODNet, on the GPU)

The mix job (written by `aftercast motion mix`, every sound already found on disk):
  {"out", "ffmpeg", "len", "gain", "quant", "events": {name: t},
   "cues": [{"path", "event" | "at", "offset", "db", "align": peak|start|end, "pitch",
             "lp", "hp", "dur", "pan"}],
   "beds": [{"path", "event" | "at", "to_event" | "to", "db", "from", "fade_in",
             "fade_out", "lp", "hp", "env": [[event or t, dB], ...]}]}
"""
import json
import os
import subprocess
import sys

import numpy as np

SR = 48000


def load(ffmpeg, path, pitch=1.0, lp=None, hp=None):
    """A sound as float stereo at SR. Pitch plays it faster and higher (a tape, not a
    stretch); the filters soften it."""
    af = []
    if pitch and abs(pitch - 1) > 1e-3:
        af += [f"asetrate={SR * pitch:.0f}", f"aresample={SR}"]
    if lp:
        af.append(f"lowpass=f={lp}")
    if hp:
        af.append(f"highpass=f={hp}")
    cmd = [ffmpeg, "-v", "error", "-i", path, "-ac", "2", "-ar", str(SR)]
    if af:
        cmd += ["-af", ",".join(af)]
    raw = subprocess.run(cmd + ["-f", "f32le", "-"], capture_output=True, check=True).stdout
    x = np.frombuffer(raw, np.float32).reshape(-1, 2).astype(np.float64)
    return x / (np.abs(x).max() + 1e-9)


def envelope(x):
    e = np.abs(x).max(1)
    w = max(1, int(0.01 * SR))
    return np.convolve(e, np.ones(w) / w, "same")


def anchor(x, align):
    """The sample that lands on the beat: the loudest one for a hit, where it starts for a
    bed or long whoosh, where it dies away for a riser."""
    e = envelope(x)
    if align == "start":
        return int(np.argmax(e > e.max() * 0.08))
    if align == "end":
        idx = np.where(e > e.max() * 0.05)[0]
        return int(idx[-1]) if len(idx) else len(x)
    return int(np.argmax(e))


def mix(job):
    ev = job.get("events", {})
    quant = job.get("quant") or 0
    snap = (lambda t: np.ceil(t * quant - 1e-6) / quant) if quant else (lambda t: t)

    def when(v):
        if isinstance(v, str):
            if v not in ev:
                sys.exit(f'no beat named "{v}" (the page has: {", ".join(sorted(ev)) or "none"})')
            return snap(ev[v])
        return v

    length = job.get("len") or ev.get("end") or 20
    n = int(length * SR)
    out = np.zeros((n + SR * 4, 2))
    ffmpeg = job["ffmpeg"]
    cache = {}

    def sound(c):
        key = (c["path"], c.get("pitch", 1), c.get("lp"), c.get("hp"))
        if key not in cache:
            cache[key] = load(ffmpeg, c["path"], c.get("pitch", 1), c.get("lp"), c.get("hp"))
        return cache[key]

    for b in job.get("beds", []):
        s = sound(b)
        t0 = when(b.get("event", b.get("at", 0)))
        t1 = when(b.get("to_event", b.get("to", length)))
        m = int((t1 - t0) * SR)
        if m <= 0:
            continue
        src = s[int(b.get("from", 0) * SR):] if int(b.get("from", 0) * SR) < len(s) else s
        body = np.tile(src, (m // max(1, len(src)) + 1, 1))[:m].copy()  # a short one loops
        g = np.full(m, 10 ** (b.get("db", -26) / 20))
        if b.get("env"):
            pts = sorted((when(p[0]), p[1]) for p in b["env"])
            tt = np.arange(m) / SR + t0
            g *= 10 ** (np.interp(tt, [p[0] for p in pts], [p[1] for p in pts]) / 20)
        fi, fo = int(b.get("fade_in", 0.5) * SR), int(b.get("fade_out", 1.0) * SR)
        if fi:
            g[: min(fi, m)] *= np.linspace(0, 1, min(fi, m)) ** 2
        if fo:
            g[-min(fo, m):] *= np.linspace(1, 0, min(fo, m)) ** 2
        st = int(t0 * SR)
        out[st:st + m] += body * g[:, None]
        print(f"bed   {t0:6.2f} to {t1:6.2f}  {b.get('db', -26):+5.1f} dB  {b['name']}")

    placed = []
    for c in job.get("cues", []):
        s = sound(c)
        if c.get("dur"):
            s = s[: int(c["dur"] * SR)].copy()
            f = min(len(s), int(0.08 * SR))
            s[-f:] *= np.linspace(1, 0, f)[:, None]
        pan = c.get("pan", 0)
        s = s * 10 ** (c.get("db", -14) / 20) * np.array([np.sqrt((1 - pan) / 2), np.sqrt((1 + pan) / 2)]) * 1.41
        align = c.get("align", "peak")
        ref = anchor(s, align)
        t = when(c.get("event", c.get("at", 0))) + c.get("offset", 0)
        st = int(round(t * SR)) - ref
        if st < 0:  # it would start before the film: its head goes, the beat stays put
            s, ref, st = s[-st:], ref + st, 0
        k = min(len(s), len(out) - st)
        if k > 0:
            out[st:st + k] += s[:k]
        placed.append((t, c.get("event", ""), align, (st + ref) / SR, c["name"]))

    out = out[:n] * 10 ** (job.get("gain", 0) / 20)
    fo = min(n, int(0.6 * SR))
    out[-fo:] *= np.linspace(1, 0, fo)[:, None]
    peak = np.abs(out).max()
    if peak > 10 ** (-1 / 20):  # never clips: at most -1 dBFS
        out *= 10 ** (-1 / 20) / peak
    subprocess.run([ffmpeg, "-v", "error", "-y", "-f", "f32le", "-ar", str(SR), "-ac", "2", "-i", "-",
                    "-c:a", "pcm_s24le", job["out"]], input=out.astype(np.float32).tobytes(), check=True)
    worst = 0.0
    for t, e, align, actual, name in sorted(placed):
        err = (actual - t) * 1000
        worst = max(worst, abs(err))
        print(f"{t:7.3f} s  {e[:16]:16s} {align:5s} {err:+6.1f} ms  {name}")
    print(json.dumps({"cues": len(placed), "worst_ms": round(worst, 1),
                      "peak_db": round(20 * np.log10(np.abs(out).max() + 1e-9), 1)}))


def synth(folder):
    """Whooshes, pops, ticks, a soft hit, a riser and an air bed, from noise and tones.
    Plainer than a recorded library, but nothing is downloaded."""
    import os
    import wave

    from scipy.signal import butter, sosfilt

    os.makedirs(folder, exist_ok=True)
    rng = np.random.default_rng(7)

    def save(name, x):
        x = x / (np.abs(x).max() + 1e-9) * 0.9
        st = np.stack([x, np.roll(x, 14)], 1)  # a little width
        with wave.open(os.path.join(folder, name + ".wav"), "wb") as w:
            w.setnchannels(2)
            w.setsampwidth(2)
            w.setframerate(SR)
            w.writeframes((st * 32767).astype(np.int16).tobytes())

    def env(m, attack, decay):
        t = np.arange(m) / SR
        return np.minimum(t / max(attack, 1e-4), 1) * np.exp(-t / decay)

    def band(x, lo, hi):
        return sosfilt(butter(2, [lo / (SR / 2), min(hi, SR / 2 - 100) / (SR / 2)], "band", output="sos"), x)

    def tone(f0, m, f1=None):
        return np.sin(2 * np.pi * np.cumsum(np.linspace(f0, f1 or f0, m)) / SR)

    def whoosh(dur, lo, hi):
        m = int(dur * SR)
        x = rng.standard_normal(m)
        y = np.zeros(m)
        seg = 512
        for i in range(0, m - seg, seg // 2):  # the band sweeps up and back as it passes
            f = lo + (hi - lo) * np.sin(np.pi * i / m)
            part = band(x[i:i + seg], max(f * 0.6, 40), f * 1.4) * np.hanning(seg)
            y[i:i + seg] += part
        return y * np.sin(np.pi * np.arange(m) / m) ** 2

    for i, (d, lo, hi) in enumerate([(0.35, 600, 5000), (0.6, 350, 3500), (1.1, 200, 2500)], 1):
        save(f"whoosh {i}", whoosh(d, lo, hi))
    m = int(0.18 * SR)
    save("pop", tone(640, m, 190) * env(m, 0.002, 0.035))
    m = int(0.06 * SR)
    save("tick", band(rng.standard_normal(m), 2500, 9000) * env(m, 0.0005, 0.006) + 0.5 * tone(1800, m) * env(m, 0.0005, 0.01))
    m = int(0.9 * SR)
    save("soft hit", tone(120, m, 42) * env(m, 0.002, 0.22))
    m = int(0.08 * SR)
    save("shutter", band(rng.standard_normal(m), 1500, 8000) * env(m, 0.001, 0.015))
    m = int(2.5 * SR)
    u = np.arange(m) / m
    save("riser", (0.5 * band(rng.standard_normal(m), 800, 7000) + 0.5 * tone(110, m, 440)) * u ** 2.5)
    m = int(4 * SR)
    edge = np.minimum(np.minimum(np.arange(m), m - np.arange(m)) / (0.5 * SR), 1)
    save("air bed", band(rng.standard_normal(m), 1200, 9000) * edge)
    print(json.dumps({"kit": folder}))


def cutout(src, out, pockets=False, tolerance=24):
    """The background is the colour most of the border has; everything of that colour joined
    to the border goes clear, so the same colour inside the figure stays. --pockets also
    clears enclosed patches of it (the gap between an arm and a body). Specks go."""
    from PIL import Image
    from scipy import ndimage

    im = np.asarray(Image.open(src).convert("RGBA")).astype(np.int32)
    rgb = im[..., :3]
    border = np.concatenate([rgb[0], rgb[-1], rgb[:, 0], rgb[:, -1]])
    bg = np.median(border, axis=0)
    near = np.abs(rgb - bg).max(-1) <= tolerance
    lab, _ = ndimage.label(near)
    edge = np.unique(np.concatenate([lab[0], lab[-1], lab[:, 0], lab[:, -1]]))
    clear = np.isin(lab, edge[edge > 0])
    if pockets:
        sizes = ndimage.sum(near, lab, range(lab.max() + 1))
        big = np.where(sizes > near.size * 0.002)[0]
        clear |= np.isin(lab, big[big > 0])
    solid = ~clear
    lab2, n = ndimage.label(solid)
    if n > 1:  # specks: anything under 0.05 % of the picture
        sizes = ndimage.sum(solid, lab2, range(n + 1))
        keep = np.where(sizes >= solid.size * 0.0005)[0]
        solid = np.isin(lab2, keep[keep > 0])  # label 0 is the clear ground
    alpha = ndimage.gaussian_filter(solid.astype(np.float32), 0.6)  # a soft edge, no fringe
    im[..., 3] = np.minimum(im[..., 3], (alpha * 255).astype(np.int32))
    Image.fromarray(im.astype(np.uint8), "RGBA").save(out)
    print(json.dumps({"out": out, "background": [int(v) for v in bg], "kept": round(float(solid.mean()), 3)}))


def grid(src, out):
    """Lines every 50 px, labels every 100, over the picture: pin places read off it."""
    from PIL import Image, ImageDraw

    im = Image.open(src).convert("RGBA")
    back = Image.new("RGBA", im.size, (255, 0, 255, 255))  # a loud ground shows the cut-out's edge
    back.alpha_composite(im)
    d = ImageDraw.Draw(back)
    w, h = im.size
    for x in range(0, w, 50):
        d.line([(x, 0), (x, h)], fill=(0, 0, 0, 255) if x % 100 == 0 else (0, 0, 0, 90), width=1)
        if x % 100 == 0:
            d.text((x + 2, 2), str(x), fill=(0, 0, 0, 255))
    for y in range(0, h, 50):
        d.line([(0, y), (w, y)], fill=(0, 0, 0, 255) if y % 100 == 0 else (0, 0, 0, 90), width=1)
        if y % 100 == 0:
            d.text((2, y + 2), str(y), fill=(0, 0, 0, 255))
    back.convert("RGB").save(out, quality=90)
    print(json.dumps({"out": out, "size": [w, h]}))


def track(src, out, points, name):
    """Follows the points (pixels of the first frame) with pyramidal Lucas-Kanade, checked
    forwards and back. One point gives a position; two or more a rotation and scale too;
    four (top left, top right, bottom right, bottom left of something flat) the corners for
    a corner pin. Writes window.TRACKS[name] for M.follow(name, t)."""
    import cv2

    cap = cv2.VideoCapture(src)
    fps = cap.get(cv2.CAP_PROP_FPS) or 25
    ok, frame = cap.read()
    if not ok:
        sys.exit(f"cannot read {src}")
    prev = cv2.cvtColor(frame, cv2.COLOR_BGR2GRAY)
    p0 = np.array(points, np.float32).reshape(-1, 1, 2)
    start = p0.copy()
    lk = dict(winSize=(31, 31), maxLevel=4, criteria=(cv2.TERM_CRITERIA_EPS | cv2.TERM_CRITERIA_COUNT, 30, 0.01))

    def pose(p):
        c = p.reshape(-1, 2)
        row = {"x": round(float(c[:, 0].mean()), 2), "y": round(float(c[:, 1].mean()), 2), "rot": 0.0, "scale": 1.0}
        if len(c) >= 2:
            m, _ = cv2.estimateAffinePartial2D(start.reshape(-1, 2), c)
            if m is not None:
                row["scale"] = round(float(np.hypot(m[0, 0], m[1, 0])), 4)
                row["rot"] = round(float(np.arctan2(m[1, 0], m[0, 0])), 4)
        if len(c) == 4:
            row["corners"] = [[round(float(x), 2), round(float(y), 2)] for x, y in c]
        return row

    frames, lost_at = [pose(p0)], None
    while True:
        ok, frame = cap.read()
        if not ok:
            break
        gray = cv2.cvtColor(frame, cv2.COLOR_BGR2GRAY)
        if lost_at is None:
            p1, st, _ = cv2.calcOpticalFlowPyrLK(prev, gray, p0, None, **lk)
            back, st2, _ = cv2.calcOpticalFlowPyrLK(gray, prev, p1, None, **lk)
            drift = np.abs(back - p0).reshape(-1, 2).max(1)
            if st.all() and st2.all() and (drift < 1.5).all():
                frames.append(pose(p1))
                p0 = p1
            else:
                lost_at = len(frames)
        if lost_at is not None:
            frames.append({"lost": True})
        prev = gray
    data = {"fps": fps, "size": [int(cap.get(3)), int(cap.get(4))], "frames": frames}
    with open(out, "w", encoding="utf-8") as f:
        f.write(f"// Tracked from {os.path.basename(src)} by `aftercast motion track`.\n")
        f.write(f"(window.TRACKS ??= {{}})[{json.dumps(name)}] = {json.dumps(data, separators=(',', ':'))};\n")
    print(json.dumps({"out": out, "frames": len(frames), "lost_at": lost_at, "fps": fps}))


def matte(src, out, models, ffmpeg):
    """MODNet (Apache 2.0) through ONNX Runtime on the GPU: a person cut out of a picture
    (PNG) or a video (ProRes 4444 .mov with alpha, the sound kept)."""
    import cv2
    import onnxruntime as ort
    from huggingface_hub import hf_hub_download

    try:
        model = hf_hub_download("Xenova/modnet", "onnx/model.onnx", cache_dir=models, local_files_only=True)
    except Exception:  # not fetched yet: once, about 25 MB
        model = hf_hub_download("Xenova/modnet", "onnx/model.onnx", cache_dir=models)
    if hasattr(ort, "preload_dlls"):
        ort.preload_dlls()  # CUDA and cuDNN from the venv's torch wheels
    sess = ort.InferenceSession(model, providers=["CUDAExecutionProvider", "CPUExecutionProvider"])
    name = sess.get_inputs()[0].name

    def alpha(bgr):
        h, w = bgr.shape[:2]
        k = 512 / max(h, w)
        sh, sw = max(32, int(h * k) // 32 * 32), max(32, int(w * k) // 32 * 32)
        x = cv2.resize(cv2.cvtColor(bgr, cv2.COLOR_BGR2RGB), (sw, sh), interpolation=cv2.INTER_AREA).astype(np.float32)
        x = ((x / 255 - 0.5) / 0.5).transpose(2, 0, 1)[None]
        m = sess.run(None, {name: x})[0][0, 0]
        return cv2.resize(m, (w, h), interpolation=cv2.INTER_LINEAR).clip(0, 1)

    if src.lower().endswith((".png", ".jpg", ".jpeg", ".webp")):
        bgr = cv2.imread(src)
        a = (alpha(bgr) * 255).astype(np.uint8)
        cv2.imwrite(out, np.dstack([bgr, a]))
        print(json.dumps({"out": out}))
        return
    cap = cv2.VideoCapture(src)
    fps = cap.get(cv2.CAP_PROP_FPS) or 25
    w, h = int(cap.get(3)), int(cap.get(4))
    enc = subprocess.Popen([ffmpeg, "-v", "error", "-y", "-f", "rawvideo", "-pix_fmt", "bgra", "-s", f"{w}x{h}", "-r", str(fps),
                            "-i", "-", "-i", src, "-map", "0:v", "-map", "1:a?", "-c:v", "prores_ks", "-profile:v", "4444",
                            "-pix_fmt", "yuva444p10le", "-c:a", "pcm_s16le", "-shortest", out], stdin=subprocess.PIPE)
    n = 0
    while True:
        ok, bgr = cap.read()
        if not ok:
            break
        a = (alpha(bgr) * 255).astype(np.uint8)
        enc.stdin.write(np.dstack([bgr, a]).tobytes())
        n += 1
        if n % int(fps * 2) == 0:
            print(f"frame {n}", file=sys.stderr, flush=True)
    enc.stdin.close()
    if enc.wait() != 0:
        sys.exit("ffmpeg could not write the matte")
    print(json.dumps({"out": out, "frames": n, "fps": fps}))


def opt(name, default=None):
    return sys.argv[sys.argv.index(name) + 1] if name in sys.argv else default


if __name__ == "__main__":
    what = sys.argv[1]
    if what == "mix":
        with open(opt("--in"), encoding="utf-8") as f:
            mix(json.load(f))
    elif what == "synth":
        synth(sys.argv[2])
    elif what == "cutout":
        cutout(sys.argv[2], sys.argv[3], "--pockets" in sys.argv, int(opt("--tolerance", 24)))
    elif what == "grid":
        grid(sys.argv[2], sys.argv[3])
    elif what == "track":
        pts = [[float(v) for v in sys.argv[i + 1].split(",")] for i, a in enumerate(sys.argv) if a == "--point"]
        track(sys.argv[2], sys.argv[3], pts, opt("--name", "track"))
    elif what == "matte":
        matte(sys.argv[2], sys.argv[3], opt("--models"), opt("--ffmpeg", "ffmpeg"))
