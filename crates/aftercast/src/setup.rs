//! `aftercast setup`: installs the faster-whisper transcriber, Tesseract OCR (tesserocr
//! wheel plus `eng` data) and, with `post.correct`, llama.cpp and the correction model
//! under `<home>/tools` with uv.
//! uv brings its own Python 3.12 (`tools/python`), so the system Python does not matter.
//! Tool output goes to `<home>/logs/setup.log`.

use std::fs;
use std::io::IsTerminal;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use ac_core::Home;
use ac_core::config::{Config, Post, Transcriber};
use ac_core::exit;
use indicatif::{ProgressBar, ProgressStyle};

use crate::error::{AppError, Result};

pub fn run(home: &Home, config_path: &Path) -> Result<u8> {
    crate::skills_cmd::install(false)?; // the Claude Code skills, with everything else
    let config = Config::load(config_path)?;
    let package = match config.post.transcriber {
        Transcriber::FasterWhisper | Transcriber::Groq => "faster-whisper",
        Transcriber::Whisperx => "whisperx",
        Transcriber::WhisperCpp => {
            println!("transcriber is whisper-cpp: install whisper-cli and a ggml model yourself");
            return Ok(exit::OK);
        }
    };
    fs::create_dir_all(home.logs_dir())?;
    let log = home.logs_dir().join("setup.log");
    fs::write(&log, "")?;
    println!(
        "installing into {} (log: {})",
        home.join("tools").display(),
        log.display()
    );

    if step(&log, "uv", uv().arg("--version")).is_err() {
        get_uv(&log)?;
    }

    let python = home.whisper_python();
    if !python.exists() {
        step(
            &log,
            "Python 3.12 venv",
            uv().args(["venv", "--python", "3.12"])
                .arg(home.join("tools/whisper"))
                .env("UV_PYTHON_INSTALL_DIR", home.join("tools/python")),
        )?;
    }

    let mut install = uv();
    // Only the transcriber is upgraded: CUDA libraries that already fit stay (a newer cuDNN
    // is 666 MB on every run, and a flaky line stalls on it).
    install
        .args(["pip", "install", "--upgrade-package", package, "--python"])
        .arg(&python)
        .args([package, "tesserocr"])
        // faster-whisper 1.2 passes av.open(metadata_errors=...), which PyAV 16 removed.
        .arg("av<16");
    if !cfg!(target_os = "macos") {
        // cuBLAS 12 and cuDNN 9 for ctranslate2; transcribe.py puts their DLLs on the path.
        install.args(["nvidia-cublas-cu12", "nvidia-cudnn-cu12==9.*"]);
    }
    step(
        &log,
        &format!("{package}, tesserocr, CUDA libraries"),
        &mut install,
    )?;

    let helpers = ac_post::write_helpers(home).map_err(AppError::Usage)?;
    step(
        &log,
        "tesseract language data (eng)",
        Command::new(&python)
            .arg(helpers.join("ocr.py"))
            .args(["--download", "--tessdata"])
            .arg(home.tessdata_dir()),
    )?;
    if config.post.ocr && config.post.ocr_engine == ac_core::config::OcrEngine::GlmOcr {
        step(
            &log,
            "GLM-OCR and llama.cpp (screen text)",
            Command::new(&python)
                .arg(helpers.join("ocr.py"))
                .args(["--setup-glm", "--llama"])
                .arg(home.llama_dir())
                .arg("--models")
                .arg(home.models_dir()),
        )?;
    } else {
        println!("skip  GLM-OCR (post.ocr = false or post.ocr_engine = \"tesseract\")");
    }
    step(
        &log,
        "BGE-M3 embedding model (semantic search)",
        Command::new(&python)
            .arg(helpers.join("embed.py"))
            .arg("--setup")
            .arg("--llama")
            .arg(home.llama_dir())
            .arg("--models")
            .arg(home.models_dir()),
    )?;
    let model = &config.post.whisper_model;
    step(
        &log,
        &format!("model {model}"),
        Command::new(&python)
            .arg(helpers.join("transcribe.py"))
            .args(["--download", "--model", model, "--models"])
            .arg(home.models_dir()),
    )?;

    if config.post.correct || config.post.emotion {
        // llama.cpp with CUDA, prebuilt (no compiler needed), plus the CUDA runtime it loads.
        step(
            &log,
            "llama.cpp (correction model runtime)",
            uv().args([
                "pip",
                "install",
                "--upgrade-package",
                "llama-cpp-python",
                "--python",
            ])
            .arg(&python)
            .args([
                "--only-binary",
                "llama-cpp-python",
                "--extra-index-url",
                "https://abetlen.github.io/llama-cpp-python/whl/cu124",
                "llama-cpp-python",
                "nvidia-cuda-runtime-cu12==12.*",
            ]),
        )?;
        let model = &config.post.correct_model;
        step(
            &log,
            &format!("correction model {model}"),
            Command::new(&python)
                .arg(helpers.join("correct.py"))
                .args(["--download", "--model", model, "--models"])
                .arg(home.models_dir()),
        )?;
    } else {
        println!("skip  correction model (post.correct and post.emotion are false)");
    }

    if config.post.voice || config.post.clean {
        gpu(home, &log, &helpers, &config.post)?;
    } else {
        println!("skip  voice model and cleaning (post.voice and post.clean are false)");
    }

    let cuda = Command::new(&python)
        .args([
            "-c",
            "import ctranslate2; print(ctranslate2.get_cuda_device_count())",
        ])
        .output()?;
    let devices = String::from_utf8_lossy(&cuda.stdout).trim().to_owned();
    match devices.parse::<u32>() {
        Ok(n) if n > 0 => println!("done: {n} CUDA device(s) visible"),
        _ => println!(
            "done, but no CUDA device is visible: transcription will fail on device cuda (check the NVIDIA driver)"
        ),
    }
    Ok(exit::OK)
}

/// uv: the one winget put in its own folder, which a program that was running before does not
/// have on its PATH yet, or the one on the PATH.
fn uv() -> Command {
    let linked = std::env::var_os("LOCALAPPDATA")
        .map(|d| Path::new(&d).join(r"Microsoft\WinGet\Links\uv.exe"))
        .filter(|p| p.is_file());
    Command::new(linked.unwrap_or_else(|| "uv".into()))
}

/// Installs uv with winget, which comes with Windows.
fn get_uv(log: &Path) -> Result<()> {
    let missing = || {
        let how = "https://docs.astral.sh/uv/getting-started/installation";
        AppError::Usage(format!(
            "uv is needed and not here: install it ({how}) and try again"
        ))
    };
    if !cfg!(windows) {
        return Err(missing());
    }
    let mut winget = Command::new("winget");
    winget.args(["install", "--id", "astral-sh.uv", "--exact", "--silent"]);
    winget.args(["--accept-package-agreements", "--accept-source-agreements"]);
    step(log, "uv, with winget", &mut winget).map_err(|_| missing())?;
    step(log, "uv", uv().arg("--version")).map_err(|_| missing())
}

/// The GPU venv: CUDA PyTorch (uv picks the build for this machine's driver), with FunASR and
/// the emotion2vec+ model (`post.voice`) and audio-separator with the UVR models
/// (`post.clean`). Its own venv, so PyTorch's CUDA libraries never meet the transcriber's.
fn gpu(home: &Home, log: &Path, helpers: &Path, post: &Post) -> Result<()> {
    let python = home.voice_python();
    if !python.exists() {
        step(
            log,
            "GPU venv",
            uv().args(["venv", "--python", "3.12"])
                .arg(home.join("tools/voice"))
                .env("UV_PYTHON_INSTALL_DIR", home.join("tools/python")),
        )?;
    }
    // The asset library (pictures read by SigLIP and Florence-2) and `aftercast motion`
    // (sound mixing, cut-outs, tracking, background removal) need these whatever is on.
    let mut packages = vec![
        "torch",
        "torchaudio",
        "transformers",
        "pillow",
        "scipy",
        "opencv-python-headless",
        "onnxruntime-gpu",
    ];
    if post.voice {
        packages.extend(["funasr", "huggingface_hub"]);
    }
    if post.clean {
        // audioread: audio-separator imports it without declaring it.
        packages.extend(["audio-separator[gpu]", "audioread"]);
    }
    step(
        log,
        &format!("PyTorch (CUDA), {}", packages[2..].join(", ")),
        uv().args(["pip", "install", "--python"])
            .arg(&python)
            .args(["--torch-backend", "auto"])
            .args(&packages),
    )?;
    let mut checks = Vec::new();
    if post.voice {
        let model = &post.voice_model;
        step(
            log,
            &format!("voice model {model}"),
            Command::new(&python)
                .arg(helpers.join("voice.py"))
                .args(["--download", "--model", model, "--models"])
                .arg(home.models_dir()),
        )?;
        let mut check = Command::new(&python);
        check
            .arg(helpers.join("voice.py"))
            .args(["--check", "--model", model, "--models"])
            .arg(home.models_dir());
        checks.push(("voice", check));
    }
    if post.clean {
        let args = ac_post::clean_args(home, post);
        step(
            log,
            &format!("cleaning models {}", post.clean_models.join(", ")),
            Command::new(&python)
                .arg(helpers.join("clean.py"))
                .args(&args)
                .arg("--download"),
        )?;
        let mut check = Command::new(&python);
        check
            .arg(helpers.join("clean.py"))
            .args(&args)
            .arg("--check");
        checks.push(("clean", check));
    }
    for (name, mut check) in checks {
        let check = check.output()?;
        let said = String::from_utf8_lossy(&check.stdout);
        match said.lines().last() {
            Some(line) if check.status.success() => println!("ok    {name}: {line}"),
            _ => println!("warning: {name} does not load; see `{}`", python.display()),
        }
    }
    Ok(())
}

/// Runs one step behind a spinner, appending its output to `log`.
fn step(log: &Path, label: &str, cmd: &mut Command) -> Result<()> {
    let spinner = ProgressBar::new_spinner()
        .with_style(ProgressStyle::with_template("{spinner} {msg} {elapsed}").expect("template"))
        .with_message(label.to_owned());
    spinner.enable_steady_tick(Duration::from_millis(120));
    if !std::io::stdout().is_terminal() {
        println!("now   {label}"); // for the desktop app, which cannot see the spinner
    }
    let file = fs::OpenOptions::new().append(true).open(log)?;
    let start = Instant::now();
    let status = cmd
        .stdin(Stdio::null())
        .stdout(file.try_clone()?)
        .stderr(file)
        .status();
    spinner.finish_and_clear();
    let secs = start.elapsed().as_secs();
    match status {
        Ok(s) if s.success() => {
            println!("ok    {label} ({secs} s)");
            Ok(())
        }
        Ok(s) => Err(AppError::Usage(format!(
            "{label} failed ({s}); see {}",
            log.display()
        ))),
        Err(e) => Err(AppError::Usage(format!("{label}: {e}"))),
    }
}
