"""aftercast transcription helper (specs/11-post-pipeline.md, stage 5).

Writes words.json: {"language", "model", "segments": [{"start", "end", "text",
"words": [{"w", "start", "end", "p"}]}]}, times in seconds. Prints "progress <0..1>" lines.

Needs:  aftercast setup   (or: pip install faster-whisper / whisperx)
GPU:    CUDA 12 + cuDNN 9; use --compute int8_float16 if VRAM runs out.
Online: --backend groq sends the audio to Groq's hosted Whisper; keys, one a line, in the
        AFTERCAST_GROQ_KEYS environment variable.
"""

import argparse
import glob
import json
import math
import os
import random
import sys
import threading
import time
from types import SimpleNamespace

import models


class GroqError(Exception):
    """An answer Groq refused, for a caller that asked to be told (see GroqKeys.send)."""


class GroqKeys:
    """Groq's API keys, shared by every thread that sends. Groq counts its limits for each
    account, so keys of several accounts work at once: a request goes out on the key that
    is free soonest and has the fewest requests under way, the keys taking turns. Each run
    starts its turns at another key, so runs of one request (a line heard again) do not all
    fall on the first. A key that is refused is dropped and one over its limit rests until
    Groq says it may be used again."""

    first = None  # the key the turns start after (tests); None: any

    def __init__(self, keys):
        self.keys = list(dict.fromkeys(k.strip() for k in keys.splitlines() if k.strip()))
        self.rest = {}  # key -> when it may be used again
        self.busy = {}  # key -> requests under way on it
        self.lock = threading.Lock()
        if not self.keys:
            sys.exit("no Groq key: add one in the editor (aftercast editor, Prepare), or choose this computer there")
        self.turn = random.randrange(len(self.keys)) if self.first is None else self.first

    @property
    def workers(self):
        """How many requests are worth sending at once: one for each key."""
        return max(1, min(len(self.keys), 16))

    def send(self, url, body, content_type, soft=()):
        """POSTs `body` and returns the JSON answer. A status in `soft` raises GroqError
        for the caller to deal with; any other the keys cannot get past ends the run."""
        import urllib.error
        import urllib.request

        failures = 0
        while True:
            with self.lock:
                if not self.keys:
                    sys.exit("Groq refused every key (401 or 403): check them in the editor")
                # The key that may be used soonest, then the least busy, taking turns.
                self.turn += 1
                at = self.turn % len(self.keys)
                now = time.time()
                key = min(self.keys[at:] + self.keys[:at], key=lambda k: (max(self.rest.get(k, 0.0), now), self.busy.get(k, 0)))
                self.busy[key] = self.busy.get(key, 0) + 1
                wait = self.rest.get(key, 0.0) - now
                name = f"key {self.keys.index(key) + 1} (...{key[-4:]})"
            try:
                if wait > 0:
                    if wait > 1:
                        print(f"groq: every key is over its limit, waiting {wait:.0f} s", file=sys.stderr, flush=True)
                    time.sleep(wait)
                req = urllib.request.Request(
                    url,
                    data=body,
                    headers={
                        "Authorization": "Bearer " + key,
                        "Content-Type": content_type,
                        # Groq's front door turns the default Python agent away.
                        "User-Agent": "aftercast",
                    },
                )
                with urllib.request.urlopen(req, timeout=300) as r:
                    return json.load(r)
            except urllib.error.HTTPError as e:
                detail = e.read()[:400].decode("utf-8", "replace")
                with self.lock:
                    if e.code in (401, 403):
                        print(f"groq: {name} refused ({e.code}), dropped", file=sys.stderr, flush=True)
                        if key in self.keys:
                            self.keys.remove(key)
                        continue
                    if e.code == 429:
                        after = float(e.headers.get("retry-after") or 20)
                        print(f"groq: {name} over its limit, resting {after:.0f} s", file=sys.stderr, flush=True)
                        self.rest[key] = time.time() + after
                        continue
                    if e.code >= 500 and failures < 4:
                        failures += 1
                        self.rest[key] = time.time() + 2 * failures
                        continue
                if e.code in soft:
                    raise GroqError(f"{e.code} {detail}") from None
                sys.exit(f"groq: {e.code} {detail}")
            except (urllib.error.URLError, TimeoutError) as e:
                failures += 1
                if failures > 4:
                    sys.exit(f"groq: {e}")
                time.sleep(2 * failures)
            finally:
                with self.lock:
                    self.busy[key] -= 1


def each(fn, items, workers):
    """`fn` over `items`, giving (item, result) as each ends: one after the other, or
    `workers` at once (the results then come in the order they finish)."""
    if workers <= 1:
        for item in items:
            yield item, fn(item)
        return
    from concurrent.futures import ThreadPoolExecutor, as_completed

    pool = ThreadPoolExecutor(workers)
    try:
        futures = {pool.submit(fn, item): item for item in items}
        for f in as_completed(futures):
            yield futures[f], f.result()
    finally:
        # After a failure, what has not started is dropped.
        pool.shutdown(wait=False, cancel_futures=True)


class Groq:
    """Groq's hosted Whisper with the part of WhisperModel.transcribe this file uses: 16 kHz
    float audio in, (segments with words, info) out. The keys are a GroqKeys."""

    URL = "https://api.groq.com/openai/v1/audio/transcriptions"

    def __init__(self, model, keys, url=None):
        self.model = model if model.startswith("whisper-") else "whisper-" + model
        self.pool = GroqKeys(keys)
        self.url = url or self.URL

    @property
    def keys(self):
        return self.pool.keys

    def post(self, body, boundary):
        return self.pool.send(self.url, body, "multipart/form-data; boundary=" + boundary)

    def transcribe(self, audio, language=None, initial_prompt=None, **_):
        import io
        import uuid
        import wave

        import numpy as np

        wav = io.BytesIO()
        with wave.open(wav, "wb") as w:
            w.setnchannels(1)
            w.setsampwidth(2)
            w.setframerate(16000)
            w.writeframes((np.clip(audio, -1, 1) * 32767).astype(np.int16).tobytes())
        fields = [
            ("model", self.model),
            ("response_format", "verbose_json"),
            ("temperature", "0"),
            ("timestamp_granularities[]", "word"),
            ("timestamp_granularities[]", "segment"),
        ]
        if language:
            fields.append(("language", language))
        if initial_prompt:
            fields.append(("prompt", initial_prompt))
        boundary = uuid.uuid4().hex
        body = b""
        for name, value in fields:
            body += f'--{boundary}\r\nContent-Disposition: form-data; name="{name}"\r\n\r\n{value}\r\n'.encode()
        body += f'--{boundary}\r\nContent-Disposition: form-data; name="file"; filename="a.wav"\r\nContent-Type: audio/wav\r\n\r\n'.encode()
        body += wav.getvalue() + f"\r\n--{boundary}--\r\n".encode()
        got = self.post(body, boundary)
        words = got.get("words") or []
        segs = []
        for seg in got.get("segments") or []:
            logp = seg.get("avg_logprob", -1.0)
            mine = [w for w in words if seg["start"] - 0.01 <= (w["start"] + w["end"]) / 2 <= seg["end"] + 0.01]
            segs.append(
                SimpleNamespace(
                    start=seg["start"],
                    end=seg["end"],
                    text=seg["text"],
                    avg_logprob=logp,
                    no_speech_prob=seg.get("no_speech_prob", 0.0),
                    # Groq gives no confidence per word: each has its segment's.
                    words=[SimpleNamespace(word=w["word"], start=w["start"], end=w["end"], probability=math.exp(logp)) for w in mine],
                )
            )
        return segs, SimpleNamespace(language=language or got.get("language") or "", duration=len(audio) / 16000)


def read_wav(path, mute=""):
    """The recording as samples. `mute` ("12.5-40,90-95", seconds) is silence in them: what
    was said in privacy mode is not heard, and with Groq does not leave this computer."""
    import wave

    import numpy as np

    with wave.open(path) as w:
        audio = np.frombuffer(w.readframes(w.getnframes()), dtype=np.int16).astype(np.float32) / 32768
    for span in filter(None, (mute or "").split(",")):
        a, b = (float(t) for t in span.split("-"))
        audio[int(a * 16000) : int(b * 16000) + 1] = 0
    return audio


# Groq takes files up to 25 MB: ten minutes of 16 kHz audio is 19 MB.
GROQ_WINDOW_S = 600
# With several keys the recording goes out in as many windows at once, none shorter than this.
GROQ_WINDOW_MIN_S = 120


def windows(audio, parts):
    """The recording cut into windows (first and last sample) for `parts` requests at once."""
    size = min(GROQ_WINDOW_S, max(GROQ_WINDOW_MIN_S, math.ceil(len(audio) / 16000 / parts))) * 16000
    out, at = [], 0
    while at < len(audio):
        end = at + size
        if end + 20 * 16000 >= len(audio):
            end = len(audio)  # a short rest goes with the last window
        else:
            # ponytail: a window ends at the quietest 50 ms of its last 20 s, so no word is
            # cut in two unless someone talks for 20 s without a breath.
            tail = range(end - 20 * 16000, end - 800, 800)
            end = min(tail, key=lambda i: level(audio[i : i + 800])) + 400
        out.append((at, end))
        at = end
    return out


def groq(args):
    """The whole recording through Groq: up to ten minutes a request, and with several keys
    as many requests at once, one for each key."""
    audio = read_wav(args.input, args.mute)
    model = Groq(args.model, os.environ.get("AFTERCAST_GROQ_KEYS", ""), args.groq_url)
    language = None if args.language == "auto" else args.language
    todo = windows(audio, model.pool.workers)
    done = {}

    def hear(span, language):
        segs, info = model.transcribe(audio[span[0] : span[1]], language=language, initial_prompt=args.prompt or None)
        return segs, info.language

    def keep(span, got):
        done[span] = got[0]
        print(f"progress {len(done) / len(todo):.4f}", flush=True)
        return got[1]

    rest = todo
    if language is None and todo:
        # The first window alone says which language it is; the others are heard in it.
        language = keep(todo[0], hear(todo[0], None)) or None
        rest = todo[1:]
    for span, got in each(lambda s: hear(s, language), rest, model.pool.workers):
        keep(span, got)
    out = []
    for at, end in todo:
        offset = at / 16000
        for seg in done[(at, end)]:
            out.append(
                {
                    "start": round(offset + seg.start, 3),
                    "end": round(offset + seg.end, 3),
                    "text": seg.text.strip(),
                    "words": [
                        {"w": w.word.strip(), "start": round(offset + w.start, 3), "end": round(offset + w.end, 3), "p": round(w.probability, 3)}
                        for w in seg.words
                    ],
                }
            )
    return language or "", out


def cuda_dlls():
    """Puts the DLLs of the nvidia-* wheels (installed by aftercast setup) on the search path."""
    if sys.platform != "win32":
        return
    for d in glob.glob(os.path.join(sys.prefix, "Lib", "site-packages", "nvidia", "*", "bin")):
        os.add_dll_directory(d)
        os.environ["PATH"] = d + os.pathsep + os.environ["PATH"]


def faster_whisper(args):
    from faster_whisper import WhisperModel

    model = WhisperModel(
        args.model, device=args.device, compute_type=args.compute, download_root=args.models
    )
    segments, info = model.transcribe(
        args.input,
        language=None if args.language == "auto" else args.language,
        vad_filter=True,
        word_timestamps=True,
        initial_prompt=args.prompt or None,
        hotwords=args.hotwords or None,
        # Skips silences where Whisper would otherwise invent text (e.g. read its hints).
        hallucination_silence_threshold=2.0,
    )
    out = []
    for seg in segments:
        out.append(
            {
                "start": round(seg.start, 3),
                "end": round(seg.end, 3),
                "text": seg.text.strip(),
                "words": [
                    {
                        "w": w.word.strip(),
                        "start": round(w.start, 3),
                        "end": round(w.end, 3),
                        "p": round(w.probability, 3),
                    }
                    for w in (seg.words or [])
                ],
            }
        )
        if info.duration:
            print(f"progress {min(seg.end / info.duration, 1.0):.4f}", flush=True)
    return info.language, out


def whisperx(args):
    import whisperx as wx

    audio = wx.load_audio(args.input)
    model = wx.load_model(
        args.model,
        args.device,
        compute_type=args.compute,
        download_root=args.models,
        asr_options={"initial_prompt": args.prompt or None},
    )
    language = None if args.language == "auto" else args.language
    result = model.transcribe(audio, language=language)
    print("progress 0.6", flush=True)
    align, meta = wx.load_align_model(language_code=result["language"], device=args.device)
    aligned = wx.align(result["segments"], align, meta, audio, args.device)
    out = []
    for seg in aligned["segments"]:
        out.append(
            {
                "start": round(seg["start"], 3),
                "end": round(seg["end"], 3),
                "text": seg["text"].strip(),
                "words": [
                    {
                        "w": w["word"].strip(),
                        "start": round(w["start"], 3),
                        "end": round(w["end"], 3),
                        "p": round(w.get("score", 0.0), 3),
                    }
                    for w in seg.get("words", [])
                    if "start" in w and "end" in w
                ],
            }
        )
    return result["language"], out


# A word Whisper spreads over this long, with a pause inside it, covers speech it left out:
# it writes a sentence said twice in one breath once, at full confidence, and the words it
# dropped show only as one word that lasts seconds (3.4 s on the owner's diary, where the
# slowest real word took 1.1 s). The same goes for this much sound after its last word.
STRETCH_S = 1.5
# The pause: a 50 ms frame this much quieter than the chunk.
DIP_DB = 15.0
# No part shorter than this.
PART_MIN_S = 0.3


def level(x):
    return 20 * math.log10(math.sqrt(float((x * x).mean())) + 1e-9) if len(x) else -99.0


def hidden_restart(words, clip):
    """Seconds into `clip` (16 kHz) where speech Whisper left out starts, or None: the
    quietest point inside a stretched word, else the end of the last word when the clip
    goes on long after it."""
    # ponytail: the quietest point is taken as where the speaker started again; a restart
    # with no drop in level is missed, a verbatim (CTC) model would be the upgrade.
    best = None
    for w in words:
        if w.end - w.start < STRETCH_S:
            continue
        for i in range(int(w.start * 16000), int(w.end * 16000) - 800, 400):
            db = level(clip[i : i + 800])
            if best is None or db < best[1]:
                best = ((i + 400) / 16000, db)
    if best and best[1] <= level(clip) - DIP_DB:
        return best[0]
    if words and len(clip) / 16000 - words[-1].end >= STRETCH_S:
        return words[-1].end
    return None


def chunks(args):
    """Each pause-to-pause chunk of --in (16 kHz mono WAV) on its own, nothing carried over:
    Whisper writes a phrase said again (a retake, a stumble) instead of merging it away.
    A chunk that hides a restart (see STRETCH_S) is split there, each part heard again."""
    import numpy as np

    with open(args.chunks, encoding="utf-8") as f:
        spans = json.load(f)["chunks"]
    audio = read_wav(args.input, args.mute)
    if args.backend == "groq":
        model = Groq(args.model, os.environ.get("AFTERCAST_GROQ_KEYS", ""), args.groq_url)
    else:
        from faster_whisper import WhisperModel

        model = WhisperModel(args.model, device=args.device, compute_type=args.compute, download_root=args.models)
    language = None if args.language == "auto" else args.language
    # --resume: the spans heard so far, one a line after a line with the key; a run that
    # was stopped goes on after them. Written again whole, in case the last line was cut off.
    done, part = {}, None
    if args.resume:
        try:
            with open(args.resume, encoding="utf-8") as f:
                head, *rest = f.read().splitlines()
            if json.loads(head).get("key") == args.resume_key:
                for line in rest:
                    try:
                        item = json.loads(line)
                        done[tuple(item["span"])] = item
                    except (ValueError, KeyError, TypeError):
                        pass
        except (OSError, ValueError):
            pass
        part = open(args.resume, "w", encoding="utf-8")
        for item in [{"key": args.resume_key}, *done.values()]:
            part.write(json.dumps(item, ensure_ascii=False) + "\n")
        part.flush()

    def hear(a, b, language):
        """The chunks of a..b (more than one where it hid a restart) and its language."""
        # A little of the pause on each side, so first and last sounds are whole.
        start = max(0.0, a - 0.1)
        clip = audio[int(start * 16000) : int((b + 0.1) * 16000)]
        segs, info = model.transcribe(
            clip,
            language=language,
            condition_on_previous_text=False,
            vad_filter=False,
            # With without_timestamps, word times make Whisper hear the last 0.1 s again
            # and add a "करते हैं" to every chunk.
            word_timestamps=True,
        )
        segs = list(segs)
        language = language or info.language
        at = hidden_restart([w for s in segs for w in s.words or []], clip)
        if at is not None and min(start + at - a, b - start - at) >= PART_MIN_S:
            mid = round(start + at, 3)
            return hear(a, mid, language)[0] + hear(mid, b, language)[0], language
        text = " ".join(s.text.strip() for s in segs).strip()
        logp = sum(s.avg_logprob for s in segs) / len(segs) if segs else -10.0
        # Breath and room noise come out as a confident "करते हैं": no_speech_prob tells them apart.
        no_speech = max((s.no_speech_prob for s in segs), default=1.0)
        loud = level(audio[int(a * 16000) : int(b * 16000)])
        words = [
            {"w": w.word.strip(), "s": round(start + w.start, 3), "e": round(start + w.end, 3), "p": round(w.probability, 3)}
            for s in segs
            for w in s.words or []
        ]
        chunk = {"start": a, "end": b, "text": text, "p": round(math.exp(logp), 3), "no_speech": round(no_speech, 3), "db": loud, "words": words}
        return [chunk], language

    def keep(span, got):
        nonlocal language
        found, language = got[0], language or got[1]
        done[span] = {"span": list(span), "language": language, "chunks": found}
        if part:
            part.write(json.dumps(done[span], ensure_ascii=False) + "\n")
            part.flush()
        print(f"progress {min(1.0, len(done) / len(spans)):.4f}", flush=True)

    spans = [tuple(s) for s in spans]
    language = language or next((d["language"] for d in done.values() if d.get("language")), None)
    todo = [s for s in dict.fromkeys(spans) if s not in done]
    if todo and not language:
        # The first span tells the language the others are heard in.
        keep(todo[0], hear(*todo[0], None))
        todo = todo[1:]
    # Groq hears as many spans at once as there are keys; this computer one at a time.
    workers = model.pool.workers if args.backend == "groq" else 1
    for span, got in each(lambda s: hear(*s, language), todo, workers):
        keep(span, got)
    if part:
        part.close()
    out = [c for s in spans for c in done[s]["chunks"]]
    # Loudness against the recording's usual chunk: noise is quieter, a short word is not.
    if out:
        median = float(np.median([c["db"] for c in out]))
        for c in out:
            c["db"] = round(c["db"] - median, 1)
    return language, out


def main():
    p = argparse.ArgumentParser()
    p.add_argument("--backend", choices=["faster-whisper", "whisperx", "groq"], default="faster-whisper")
    p.add_argument("--groq-url", help="another address for Groq's transcriptions API (tests)")
    p.add_argument("--model", default="large-v3")
    p.add_argument("--compute", default="float16")
    p.add_argument("--device", default="cuda")
    p.add_argument("--language", default="auto")
    p.add_argument("--models", help="model download folder (default: the Hugging Face cache)")
    p.add_argument("--prompt", default="", help="context Whisper reads first (series, topics, terms)")
    p.add_argument("--hotwords", default="", help="words to prefer in every window")
    p.add_argument("--download", action="store_true", help="only download the model")
    p.add_argument("--mute", default="", help='spans the transcriber must not hear, seconds: "12.5-40,90-95"')
    p.add_argument("--in", dest="input")
    p.add_argument("--out")
    p.add_argument("--chunks", help='{"chunks": [[start, end], ...]}: transcribe each on its own')
    p.add_argument("--resume", help="with --chunks: file of the spans heard so far, to go on from")
    p.add_argument("--resume-key", default="", help="what the file must have been made with")
    args = p.parse_args()
    cuda_dlls()
    if args.download:
        from faster_whisper import download_model

        path = download_model(args.model, cache_dir=args.models)
        for m in models.listed():
            if args.models and args.model in m.get("for", []):
                models.file(m["repo"], "model.bin", args.models, download=True)
        print(path, flush=True)
        return
    if not (args.input and args.out):
        p.error("--in and --out are required")
    if args.chunks:
        language, found = chunks(args)
        with open(args.out, "w", encoding="utf-8") as f:
            model = ("groq:" if args.backend == "groq" else "") + args.model
            json.dump({"language": language, "model": model, "chunks": found}, f, ensure_ascii=False)
        print("progress 1.0", flush=True)
        return
    run = {"faster-whisper": faster_whisper, "whisperx": whisperx, "groq": groq}[args.backend]
    try:
        language, segments = run(args)
    except ImportError as e:
        sys.exit(f"{e}: run aftercast setup (or pip install {args.backend})")
    with open(args.out, "w", encoding="utf-8") as f:
        json.dump({"language": language, "model": args.model, "segments": segments}, f, ensure_ascii=False)
    print("progress 1.0", flush=True)


if __name__ == "__main__":
    main()
