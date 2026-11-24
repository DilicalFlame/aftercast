"""aftercast embedding helper (semantic search), installed by aftercast setup.

Text to vectors with BGE-M3 (multilingual, so Hindi and English streams share one index)
through llama.cpp's llama-server on the GPU.

embed.py --setup --llama DIR --models DIR     fetch llama.cpp (if missing) and the model (once)
embed.py --check --models DIR                 print the model that would run
embed.py --llama DIR --models DIR --in F --out J
    F: JSON list of strings. J: {"vectors": [[...], ...]}. Prints "progress <0..1>".
"""

import argparse
import json
import os
import subprocess
import sys
import time
import urllib.error
import urllib.request

import ocr  # shares the llama.cpp download and the helpers with the OCR step

REPO = "ggml-org/bge-m3-Q8_0-GGUF"
FILE = "bge-m3-q8_0.gguf"
BATCH = 16


def model_file(models, download):
    from huggingface_hub import hf_hub_download

    return hf_hub_download(REPO, FILE, cache_dir=models, local_files_only=not download)


def setup(llama, models):
    ocr.ensure_llama(llama)
    print(os.path.basename(model_file(models, True)), flush=True)


def embed(args, texts):
    model = model_file(args.models, False)
    port = ocr.free_port()
    log_path = args.out + ".server.log"
    log = open(log_path, "w", encoding="utf-8")
    server = subprocess.Popen(
        [ocr.server_exe(args.llama), "-m", model, "--embeddings", "-ngl", "99",
         "--host", "127.0.0.1", "--port", str(port), "-c", "8192", "-b", "8192",
         "-ub", "8192", "--no-webui"],
        stdout=log, stderr=subprocess.STDOUT,
    )
    base = f"http://127.0.0.1:{port}"
    try:
        deadline = time.time() + 180
        while True:
            if server.poll() is not None:
                sys.exit(f"llama-server exited ({server.returncode}); see {log_path}")
            try:
                with urllib.request.urlopen(base + "/health", timeout=2) as r:
                    if r.status == 200:
                        break
            except (urllib.error.URLError, ConnectionError, TimeoutError):
                pass
            if time.time() > deadline:
                sys.exit("llama-server did not start within 3 minutes")
            time.sleep(0.5)
        vectors = []
        for i in range(0, len(texts), BATCH):
            body = {"input": texts[i:i + BATCH], "model": "bge-m3"}
            req = urllib.request.Request(
                base + "/v1/embeddings",
                data=json.dumps(body).encode(),
                headers={"Content-Type": "application/json"},
            )
            with urllib.request.urlopen(req, timeout=600) as r:
                data = sorted(json.load(r)["data"], key=lambda d: d["index"])
            vectors += [d["embedding"] for d in data]
            print(f"progress {min(i + BATCH, len(texts)) / len(texts):.4f}", flush=True)
        return vectors
    finally:
        server.terminate()
        server.wait()
        log.close()
        try:
            os.remove(log_path)
        except OSError:
            pass


def main():
    p = argparse.ArgumentParser()
    p.add_argument("--setup", action="store_true")
    p.add_argument("--check", action="store_true")
    p.add_argument("--llama")
    p.add_argument("--models")
    p.add_argument("--in", dest="inp")
    p.add_argument("--out")
    args = p.parse_args()
    if args.setup:
        return setup(args.llama, args.models)
    if args.check:
        return print(f"{os.path.basename(model_file(args.models, False))} (BGE-M3)")
    if not (args.inp and args.out and args.llama and args.models):
        p.error("--setup, --check, or --in, --out, --llama and --models")
    with open(args.inp, encoding="utf-8") as f:
        texts = json.load(f)
    vectors = embed(args, texts) if texts else []
    with open(args.out, "w", encoding="utf-8") as f:
        json.dump({"vectors": vectors}, f)


if __name__ == "__main__":
    main()
