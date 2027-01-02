"""aftercast correction helper (stage `correct`), installed by aftercast setup.

correct.py --model OWNER/REPO/FILE --models DIR --download   fetch the GGUF model (once)
correct.py --model ... --models DIR --check                  print versions if it can run
correct.py --model ... --models DIR --tasks T --out O        answer the questions in T
correct.py --backend groq --model ID --tasks T --out O       the same, by a model Groq hosts
                                                             (keys in AFTERCAST_GROQ_KEYS)

T: {"context", "questions": [{"q", "before", "text", "word", "options"}]}: for each, keep
the [bracketed] word (A) or take one of the look-alike terms (B, C, ...).
O: {"answers": [{"q", "choice"}]}; the JSON schema grammar only allows those letters, so the
model cannot invent words. Prints "progress <0..1>".

Stage `emotion` uses the same model: T is {"context", "emotions", "sentences": [{"s", "text"}]}
and O is {"answers": [{"s", "emotion"}]}, each emotion one of T's list.

Lines put into another language: T is {"context", "to", "words", "lines": [{"s", "text",
"most"}]}, `most` the letters there is time to read, and O is {"answers": [{"s", "text"}]}.

The spelling check of the editor does too: T is {"context", "language", "lines": [{"s", "text"}]}
and O is {"answers": [{"s", "word", "kind", "fixes"}]}: the words written wrong, each with
up to three corrections.
"""

import argparse
import glob
import json
import math
import os
import sys

import models

BATCH = 12


def spread(count, size, llm, least):
    """How many of `count` items go in a request: `size`, or fewer when the model takes
    several requests at once (Groq, one for each key), so that every key gets one. Never
    fewer than `least`: a line is judged with its neighbours."""
    return max(min(least, size), min(size, math.ceil(count / getattr(llm, "workers", 1))))

SYSTEM = (
    "You check a speech recognition transcript of a live coding stream (English, sometimes "
    "mixed with Hindi). Each question shows a sentence with one word in [brackets] and asks "
    "whether the speaker said that word (A) or one of the listed terms that sound alike "
    "(B, C, ...). Decide from the meaning of the sentence. Choose a term only when the "
    "sentence is clearly about it; ordinary English words are usually right, so when in "
    "doubt choose A."
)


def cuda_dlls():
    """Puts the DLLs of the nvidia-* wheels (installed by aftercast setup) on the search path."""
    if sys.platform != "win32":
        return
    for d in glob.glob(os.path.join(sys.prefix, "Lib", "site-packages", "nvidia", "*", "bin")):
        os.add_dll_directory(d)
        os.environ["PATH"] = d + os.pathsep + os.environ["PATH"]


def model_path(spec, folder, download):
    owner, repo, file = spec.split("/", 2)
    return models.file(f"{owner}/{repo}", file, folder, download)


class GroqChat:
    """A chat model Groq hosts, with the part of llama_cpp.Llama this file uses. The text of
    the questions leaves this computer."""

    URL = "https://api.groq.com/openai/v1/chat/completions"

    def __init__(self, model, keys, url=None):
        from transcribe import GroqKeys

        self.model = model
        self.pool = GroqKeys(keys)
        self.workers = self.pool.workers
        self.url = url or self.URL

    def create_chat_completion(self, messages, response_format, temperature, max_tokens):
        from transcribe import GroqError

        # JSON mode, which every model there has: the shape is asked for in words, and the
        # stage drops an answer that is not one of the choices.
        shape = "\nAnswer with JSON only, of this JSON schema: " + json.dumps(response_format["schema"])
        body = {
            "model": self.model,
            "messages": [{**messages[0], "content": messages[0]["content"] + shape}, *messages[1:]],
            "temperature": temperature,
            "response_format": {"type": "json_object"},
            # Room for a model that thinks before it answers.
            "max_completion_tokens": max_tokens + 2048,
        }
        try:
            return self.pool.send(self.url, json.dumps(body).encode(), "application/json", soft=(400,))
        except GroqError as e:
            # JSON the model got wrong: as a cut-off answer, the caller deals with it.
            if "json_validate_failed" not in str(e):
                sys.exit(f"groq: {e}")
            return {"choices": [{"message": {"content": ""}}]}


def together(fn, items, llm):
    """`fn` over `items`, the results in their order: at once where the model takes several
    requests (Groq, one for each key), else in turn. Prints the progress."""
    from transcribe import each

    got = {}
    for i, r in each(lambda i: fn(items[i]), range(len(items)), getattr(llm, "workers", 1)):
        got[i] = r
        print(f"progress {len(got) / len(items):.4f}", flush=True)
    return [got[i] for i in range(len(items))]


def read(llm, system, user, schema, max_tokens):
    """The model's answers to one request; None when its answer was cut off or is not JSON
    (the grammar lets a local model pad with whitespace until it runs out of room)."""
    r = llm.create_chat_completion(
        messages=[{"role": "system", "content": system}, {"role": "user", "content": user}],
        response_format={"type": "json_object", "schema": schema},
        temperature=0,
        max_tokens=max_tokens,
    )
    try:
        return json.loads(r["choices"][0]["message"]["content"]).get("answers", [])
    except (json.JSONDecodeError, KeyError, AttributeError):
        return None


def in_batches(llm, sentences, size, once):
    """`once(batch, before)` over `sentences`, `size` at a time, each batch with the three
    sentences before it. A batch it gives None for is asked again in halves, so one bad
    answer does not cost a whole batch."""

    def ask(batch, before):
        got = once(batch, before)
        if got is not None:
            return got
        print(f"retry S{batch[0]['s']}..S{batch[-1]['s']} in halves", flush=True)
        if len(batch) == 1:
            return []
        half = len(batch) // 2
        return ask(batch[:half], before) + ask(batch[half:], batch[max(0, half - 3) : half])

    size = spread(len(sentences), size, llm, 6)
    starts = list(range(0, len(sentences), size))
    batch = lambda at: ask(sentences[at : at + size], sentences[max(0, at - 3) : at])
    return [a for got in together(batch, starts, llm) for a in got]


def question_text(q):
    options = [f"A) {q['word']}"] + [f"{chr(66 + i)}) {o}" for i, o in enumerate(q["options"])]
    before = f"{q['before']} " if q["before"] else ""
    return f"Q{q['q']}: {before}{q['text']}\n    {'   '.join(options)}"


def answer(llm, tasks):
    questions = tasks["questions"]
    letters = [chr(65 + i) for i in range(1 + max(len(q["options"]) for q in questions))]
    schema = {
        "type": "object",
        "properties": {
            "answers": {
                "type": "array",
                "items": {
                    "type": "object",
                    "properties": {"q": {"type": "integer"}, "choice": {"enum": letters}},
                    "required": ["q", "choice"],
                },
            }
        },
        "required": ["answers"],
    }
    def ask(batch):
        user = (
            f"Stream: {tasks['context']}\n\n"
            + "\n".join(question_text(q) for q in batch)
            + f"\n\nAnswer each of the {len(batch)} questions with its number and a letter."
        )
        # A cut-off answer: these words stay as they are.
        return read(llm, SYSTEM, user, schema, 16 * len(batch) + 32) or []

    size = spread(len(questions), BATCH, llm, 4)
    batches = [questions[i : i + size] for i in range(0, len(questions), size)]
    return [a for got in together(ask, batches, llm) for a in got]


EMOTION_SYSTEM = (
    "You read a speech transcript of a video (English, Hindi, or both mixed), one "
    "numbered sentence per line, in order. For each sentence name the emotion the speaker "
    "is expressing, judged from its meaning and the sentences around it. Plain explanation "
    "or narration is neutral."
)
EMOTION_BATCH = 24


def emotions(llm, tasks):
    sentences = tasks["sentences"]
    schema = {
        "type": "object",
        "properties": {
            "answers": {
                "type": "array",
                "items": {
                    "type": "object",
                    "properties": {
                        "s": {"type": "integer"},
                        "emotion": {"enum": tasks["emotions"]},
                    },
                    "required": ["s", "emotion"],
                },
            }
        },
        "required": ["answers"],
    }
    def once(batch, before):
        user = (
            f"Video: {tasks['context']}\nEmotions: {', '.join(tasks['emotions'])}\n\n"
            + "".join(f"(earlier) {s['text']}\n" for s in before)
            + "".join(f"S{s['s']}: {s['text']}\n" for s in batch)
            + f"\nName the emotion of each of the {len(batch)} numbered sentences."
        )
        return read(llm, EMOTION_SYSTEM, user, schema, 24 * len(batch) + 32)

    return in_batches(llm, sentences, EMOTION_BATCH, once)


SPELL_SYSTEM = (
    "You proofread a speech recognition transcript (Hindi, English, or both mixed), one "
    "numbered line per line, in order. List the words that are written wrong, of two kinds. "
    'Kind "spelling": a misspelt word, or a word the recogniser misheard for one that '
    "sounds alike, judged from the meaning of the line and the lines around it. "
    'Kind "script": a word written in the letters of another language than the '
    "transcript's. In a Hindi transcript that is a word in Latin letters (Hinglish), and "
    "its correction is the same word in Devanagari: a Hindi word as Hindi spells it, an "
    "English word as Hindi writes its sound. "
    "For each give the number of its line, the one word exactly as it stands there, and up "
    "to three corrections, the likeliest first. A correction replaces that one word, in the "
    "transcript's own letters unless the word is a name or a term better left in its own. "
    "Read every word of every numbered line: a misspelling is often small, a missing or "
    "wrong vowel sign or half letter. Leave names and numbers alone."
)
SPELL_BATCH = 20


def spelling(llm, tasks):
    schema = {
        "type": "object",
        "properties": {
            "answers": {
                "type": "array",
                "items": {
                    "type": "object",
                    "properties": {
                        "s": {"type": "integer"},
                        "word": {"type": "string"},
                        "kind": {"enum": ["spelling", "script"]},
                        "fixes": {"type": "array", "items": {"type": "string"}, "minItems": 1, "maxItems": 3},
                    },
                    "required": ["s", "word", "kind", "fixes"],
                },
            }
        },
        "required": ["answers"],
    }

    def once(batch, before):
        user = (
            f"Recording: {tasks['context']}\nLanguage of the transcript: {tasks['language']}\n\n"
            + "".join(f"(earlier) {s['text']}\n" for s in before)
            + "".join(f"S{s['s']}: {s['text']}\n" for s in batch)
            + f"\nList the words written wrong in the {len(batch)} numbered lines (none: an empty list)."
        )
        return read(llm, SPELL_SYSTEM, user, schema, 64 * len(batch) + 64)

    return in_batches(llm, tasks["lines"], SPELL_BATCH, once)


TRANSLATE_SYSTEM = (
    "You translate the lines of a video into {to}, for its captions. Each numbered line is "
    "said on its own and is read while it is said, so each keeps its number, says what its "
    "line says and nothing of another one, and has at most about the letters given in "
    "brackets: shorten as good subtitles do. Write as people speak {to}, in its own script. "
    "Names and these terms stay as they are: {words}. A line in square brackets is a sound: "
    "translate what is in the brackets and keep them. A line that is already in {to} stays."
)
TRANSLATE_BATCH = 16


def translation(llm, tasks):
    schema = {
        "type": "object",
        "properties": {
            "answers": {
                "type": "array",
                "items": {
                    "type": "object",
                    "properties": {"s": {"type": "integer"}, "text": {"type": "string"}},
                    "required": ["s", "text"],
                },
            }
        },
        "required": ["answers"],
    }
    system = TRANSLATE_SYSTEM.format(to=tasks["to"], words=", ".join(tasks["words"]) or "none")

    def once(batch, before):
        user = (
            f"Video: {tasks['context']}\n\n"
            + "".join(f"(earlier) {s['text']}\n" for s in before)
            + "".join(f"S{s['s']} [{s['most']}]: {s['text']}\n" for s in batch)
            + f"\nTranslate each of the {len(batch)} numbered lines into {tasks['to']}."
        )
        got = read(llm, system, user, schema, 160 * len(batch) + 64)
        # All of them, each once, or it is asked again in halves.
        return got if got and {a["s"] for a in got} == {s["s"] for s in batch} else None

    return in_batches(llm, tasks["lines"], TRANSLATE_BATCH, once)


def main():
    p = argparse.ArgumentParser()
    p.add_argument("--backend", choices=["local", "groq"], default="local")
    p.add_argument("--groq-url", help="another address for Groq's chat API (tests)")
    p.add_argument("--model", required=True, help="Hugging Face owner/repo/file.gguf; with groq, its model id")
    p.add_argument("--models", help="model download folder (local)")
    p.add_argument("--download", action="store_true")
    p.add_argument("--check", action="store_true")
    p.add_argument("--tasks")
    p.add_argument("--out")
    args = p.parse_args()
    if args.backend == "groq":
        if not (args.tasks and args.out):
            p.error("--tasks and --out are required")
        llm = GroqChat(args.model, os.environ.get("AFTERCAST_GROQ_KEYS", ""), args.groq_url)
    else:
        cuda_dlls()
        if args.download:
            print(model_path(args.model, args.models, True), flush=True)
            return
        path = model_path(args.model, args.models, False)
        import llama_cpp

        if args.check:
            print(f"llama-cpp-python {llama_cpp.__version__}, {os.path.basename(path)}", flush=True)
            return
        if not (args.tasks and args.out):
            p.error("--tasks and --out are required")
        llm = llama_cpp.Llama(model_path=path, n_gpu_layers=-1, n_ctx=8192, verbose=False)
    with open(args.tasks, encoding="utf-8") as f:
        tasks = json.load(f)
    if "to" in tasks:
        answers = translation(llm, tasks) if tasks["lines"] else []
    elif "lines" in tasks:
        answers = spelling(llm, tasks) if tasks["lines"] else []
    elif "sentences" in tasks:
        answers = emotions(llm, tasks) if tasks["sentences"] else []
    else:
        answers = answer(llm, tasks) if tasks["questions"] else []
    with open(args.out, "w", encoding="utf-8") as f:
        json.dump({"answers": answers}, f, ensure_ascii=False)
    print("progress 1.0", flush=True)


if __name__ == "__main__":
    main()
