"""aftercast cleaning helper (stage `clean`), installed by aftercast setup into <home>/tools/voice.

The voice alone, as Ultimate Vocal Remover makes it in Ensemble Mode: several separation
models (by default VR 1_HP-UVR, MDX-Net Inst HQ 3 and Demucs v4 htdemucs) each estimate
the vocals, and "Min Spec" keeps, in every frequency band, the quietest estimate, so
what any one model took for noise is gone. Runs on the GPU when there is one
(python-audio-separator, the UVR models' Python port).

clean.py --models DIR --model A --model B ... --download     fetch the models (once)
clean.py --models DIR --model ... --check                   print versions if it can run
clean.py --models DIR --model ... --algorithm uvr_min_spec --in AUDIO --out VOCALS.flac
    with --stem "No Reverb" and the DeEcho DeReverb model: the same sound without its echo
"""

import argparse
import glob
import logging
import os
import shutil
import sys
import tempfile

import models


def separator(args, output_dir=None):
    from audio_separator.separator import Separator

    return Separator(
        log_level=logging.WARNING,
        model_file_dir=args.models,
        output_dir=output_dir,
        output_format="FLAC",
        output_single_stem=args.stem,
        ensemble_algorithm=args.algorithm if len(args.model) > 1 else None,
    )


def main():
    p = argparse.ArgumentParser()
    p.add_argument("--models", required=True, help="folder of the separation models")
    p.add_argument("--model", action="append", required=True, help="model file name; repeat for an ensemble")
    p.add_argument("--algorithm", default="uvr_min_spec")
    p.add_argument("--download", action="store_true")
    p.add_argument("--check", action="store_true")
    p.add_argument("--stem", default="Vocals", help="what is kept, as the model calls it")
    p.add_argument("--in", dest="input")
    p.add_argument("--out")
    args = p.parse_args()
    os.makedirs(args.models, exist_ok=True)
    if args.download:
        for m in models.listed():
            if m.get("dir") == "uvr" and any(f[0] in args.model for f in m["files"]):
                models.get(m["id"], os.path.dirname(os.path.abspath(args.models)))
        s = separator(args)
        for m in args.model:
            s.download_model_and_data(m)
            print(f"ok {m}", flush=True)
        return
    import onnxruntime
    import torch

    if args.check:
        missing = [m for m in args.model if not os.path.exists(os.path.join(args.models, m))]
        if missing:
            sys.exit(f"missing models in {args.models}: {', '.join(missing)} (run aftercast setup)")
        gpu = "cuda" if torch.cuda.is_available() else "cpu"
        onnx = "cuda" if "CUDAExecutionProvider" in onnxruntime.get_available_providers() else "cpu"
        print(f"torch {torch.__version__} on {gpu}, onnxruntime {onnxruntime.__version__} on {onnx}", flush=True)
        return
    if not (args.input and args.out):
        p.error("--in and --out are required")
    with tempfile.TemporaryDirectory(dir=os.path.dirname(os.path.abspath(args.out))) as tmp:
        s = separator(args, tmp)
        s.load_model(model_filename=args.model if len(args.model) > 1 else args.model[0])
        print("progress 0.05", flush=True)
        s.separate(args.input)
        found = glob.glob(os.path.join(tmp, f"*({args.stem})*.flac"))
        if len(found) != 1:
            sys.exit(f"expected one file of {args.stem}, got {found}")
        shutil.move(found[0], args.out)
    print("progress 1.0", flush=True)


if __name__ == "__main__":
    main()
