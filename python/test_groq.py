"""Check of the Groq backend's key rotation against a local stand-in for the API:
    python python/test_groq.py     (any Python with numpy)
Key "bad" is refused, key "busy" is over its limit once, key "good" answers, key "once"
answers twice and then fails (a run that ends halfway, for --resume). Keys "p1" to "p3"
take 0.3 s an answer (keys of several accounts, used at once). The address ending in /chat
stands in for the chat models (correct.py --backend groq)."""

import json
import os
import re
import tempfile
import threading
import time
import wave
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from types import SimpleNamespace

import numpy as np

import correct
import transcribe

seen = []


class Api(BaseHTTPRequestHandler):
    def do_POST(self):
        body = self.rfile.read(int(self.headers["Content-Length"]))
        key = self.headers["Authorization"].removeprefix("Bearer ")
        seen.append(key)
        if key == "bad":
            return self.answer(401, {"error": "invalid key"})
        if key == "busy" and seen.count("busy") == 1:
            return self.answer(429, {"error": "slow down"}, {"retry-after": "1"})
        if key == "once" and seen.count("once") > 2:
            return self.answer(400, {"error": "no more"})
        if key.startswith("p"):
            time.sleep(0.3)
        if self.path == "/chat":
            asked = json.loads(body)
            assert asked["model"] == "big" and asked["response_format"] == {"type": "json_object"} and "JSON" in asked["messages"][0]["content"]
            text = asked["messages"][1]["content"]
            if "S7:" in text and "S8:" in text:  # an answer that is not JSON: asked again in halves
                return self.answer(400, {"error": {"code": "json_validate_failed"}})
            if "proofread" in asked["messages"][0]["content"]:  # the spelling check
                got = [{"s": int(n), "word": "teh", "kind": "spelling", "fixes": ["the"]} for n in re.findall(r"^S(\d+):", text, re.M)]
                return self.answer(200, {"choices": [{"message": {"content": json.dumps({"answers": got})}}]})
            got = [{"s": int(n), "emotion": "joy"} for n in re.findall(r"^S(\d+):", text, re.M)] or [{"q": int(n), "choice": "B"} for n in re.findall(r"^Q(\d+):", text, re.M)]
            return self.answer(200, {"choices": [{"message": {"content": json.dumps({"answers": got})}}]})
        assert b'name="model"\r\n\r\nwhisper-large-v3' in body and b"RIFF" in body
        self.answer(200, {
            "language": "hi",
            "segments": [{"start": 0.0, "end": 1.0, "text": " एक बात", "avg_logprob": -0.1, "no_speech_prob": 0.01}],
            "words": [{"word": "एक", "start": 0.0, "end": 0.4}, {"word": "बात", "start": 0.5, "end": 1.0}],
        })

    def answer(self, code, value, headers=()):
        data = json.dumps(value).encode()
        self.send_response(code)
        for k, v in dict(headers).items():
            self.send_header(k, v)
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)

    def log_message(self, *a):
        pass


transcribe.GroqKeys.first = 0  # the turns start at the same key every time
server = ThreadingHTTPServer(("127.0.0.1", 0), Api)
threading.Thread(target=server.serve_forever, daemon=True).start()
model = transcribe.Groq("large-v3", "bad\nbusy\ngood\n", f"http://127.0.0.1:{server.server_port}")
for i in range(4):
    if i == 2:
        time.sleep(1.1)  # the limited key has rested
    segs, info = model.transcribe(np.zeros(16000, dtype=np.float32), language="hi")
    assert [w.word for w in segs[0].words] == ["एक", "बात"] and info.language == "hi"
assert model.keys == ["busy", "good"], model.keys
assert seen.count("bad") == 1 and seen.count("busy") >= 2 and seen.count("good") >= 2, seen
print("ok: refused key dropped, limited key rested, calls took turns", seen)

# --resume: the spans a run heard before it ended are not heard again.
with tempfile.TemporaryDirectory() as dir:
    args = SimpleNamespace(
        mute="",
        backend="groq", model="large-v3", groq_url=f"http://127.0.0.1:{server.server_port}", language="hi",
        input=os.path.join(dir, "a.wav"), chunks=os.path.join(dir, "tasks.json"),
        resume=os.path.join(dir, "part.jsonl"), resume_key="k1",
    )
    with wave.open(args.input, "wb") as w:
        w.setnchannels(1), w.setsampwidth(2), w.setframerate(16000), w.writeframes(bytes(2 * 16000 * 5))
    with open(args.chunks, "w") as f:
        json.dump({"chunks": [[0.0, 1.0], [1.5, 2.5], [3.0, 4.0]]}, f)

    def run(keys):
        os.environ["AFTERCAST_GROQ_KEYS"], before = keys, len(seen)
        try:
            found = transcribe.chunks(args)[1]
        except SystemExit:
            found = None
        return found, len(seen) - before

    assert run("once") == (None, 3)  # two spans heard, the third failed
    found, calls = run("good")
    assert calls == 1 and [c["start"] for c in found] == [0.0, 1.5, 3.0], (calls, found)
    assert not os.path.exists(args.resume) or sum(1 for _ in open(args.resume, encoding="utf-8")) == 4
    args.resume_key = "k2"  # another model or other audio: all of it again
    assert run("good")[1] == 3
print("ok: a run that ended halfway went on from the spans it had heard")

# Keys of several accounts: the spans are heard at once, one request under way on each key.
with tempfile.TemporaryDirectory() as dir:
    args = SimpleNamespace(
        mute="",
        backend="groq", model="large-v3", groq_url=f"http://127.0.0.1:{server.server_port}", language="auto",
        input=os.path.join(dir, "a.wav"), chunks=os.path.join(dir, "tasks.json"), resume=None, resume_key="",
    )
    with wave.open(args.input, "wb") as w:
        w.setnchannels(1), w.setsampwidth(2), w.setframerate(16000), w.writeframes(bytes(2 * 16000 * 12))
    spans = [[float(i), i + 0.8] for i in range(10)]
    with open(args.chunks, "w") as f:
        json.dump({"chunks": spans}, f)
    os.environ["AFTERCAST_GROQ_KEYS"], before, t0 = "p1\np2\np3", len(seen), time.time()
    language, found = transcribe.chunks(args)
    took, used = time.time() - t0, seen[before:]
    assert language == "hi" and [c["start"] for c in found] == [a for a, _ in spans], found
    # One span alone for the language, then nine on three keys: about 1.2 s, where one key takes 3 s.
    assert took < 2.2 and {used.count(k) for k in ("p1", "p2", "p3")} <= {3, 4}, (took, used)
print(f"ok: 10 spans on 3 keys in {took:.1f} s, each key used as much as the others")

# A whole recording: cut into as many windows as there are keys, heard at once, put in order.
with tempfile.TemporaryDirectory() as dir:
    args = SimpleNamespace(model="large-v3", groq_url=f"http://127.0.0.1:{server.server_port}", language="hi", input=os.path.join(dir, "a.wav"), prompt="", mute="")
    with wave.open(args.input, "wb") as w:
        w.setnchannels(1), w.setsampwidth(2), w.setframerate(16000), w.writeframes(bytes(2 * 16000 * 300))
    os.environ["AFTERCAST_GROQ_KEYS"], before, t0 = "p1\np2\np3", len(seen), time.time()
    language, found = transcribe.groq(args)
    took, used = time.time() - t0, seen[before:]
    assert language == "hi" and len(found) == 3 and sorted(used) == ["p1", "p2", "p3"], (found, used)
    starts = [s["start"] for s in found]
    assert starts == sorted(starts) and 95 < starts[1] < 125 and 195 < starts[2] < 245, starts
    assert took < 0.9 + 1.0, took  # one after the other: 0.9 s of waiting alone
    with wave.open(args.input, "wb") as w:
        w.setnchannels(1), w.setsampwidth(2), w.setframerate(16000), w.writeframes(np.full(16000 * 4, 9000, dtype=np.int16).tobytes())
    heard = transcribe.read_wav(args.input, "1-2,3.5-9")
    assert heard[:16000].all() and not heard[16000 : 2 * 16000].any() and heard[2 * 16000 + 1 : 56000].all() and not heard[56000:].any()
    cut = transcribe.windows(np.zeros(16000 * 3000, dtype=np.float32), 3)
    # A long one on few keys: no window over Groq's ten minutes, none left out.
    assert all(b - a <= 600 * 16000 for a, b in cut) and cut[0][0] == 0 and cut[-1][1] == 16000 * 3000 and all(a[1] == b[0] for a, b in zip(cut, cut[1:])), cut
    transcribe.GroqKeys.first = None
    starts_at = {transcribe.GroqKeys("a b c d e f g".replace(" ", "\n")).turn for _ in range(40)}
    transcribe.GroqKeys.first = 0
    assert len(starts_at) > 3, starts_at  # runs begin at different keys
print(f"ok: a 5 minute recording on 3 keys in 3 windows at once ({took:.1f} s), in order; muted spans are silence")

# The text steps by a chat model: batches at once, their answers in order, a bad one asked again.
llm = correct.GroqChat("big", "p1\np2", f"http://127.0.0.1:{server.server_port}/chat")
tasks = {"context": "a test", "emotions": ["neutral", "joy"], "sentences": [{"s": i + 1, "text": f"sentence {i + 1}"} for i in range(60)]}
assert [a["s"] for a in correct.emotions(llm, tasks)] == list(range(1, 61))
tasks = {"context": "a test", "questions": [{"q": i + 1, "before": "", "text": "the [rest] compiler", "word": "rest", "options": ["Rust"]} for i in range(30)]}
assert correct.answer(llm, tasks) == [{"q": i + 1, "choice": "B"} for i in range(30)]
tasks = {"context": "a test", "language": "en", "lines": [{"s": i + 1, "text": "teh line"} for i in range(45)]}
assert [(a["s"], a["fixes"]) for a in correct.spelling(llm, tasks)] == [(i + 1, ["the"]) for i in range(45)]
assert correct.spread(60, 24, llm, 6) == 24 and correct.spread(40, 20, SimpleNamespace(workers=7), 6) == 6 and correct.spread(100, 20, SimpleNamespace(workers=7), 6) == 15 and correct.spread(100, 20, object(), 6) == 20
print("ok: emotions, term choices and spelling by a chat model, in order; batches sized so every key gets one")
