//! `aftercast motion`: animations built as code. A page (canvas or plain HTML) draws any
//! second it is asked for; `motion/render.mjs` drives headless Chrome or Edge through it frame
//! by frame and hands the frames to ffmpeg. Sound is placed on the page's own beats
//! (`window.EVENTS`) by `python/motion.py`, from the asset library, so a re-timed page
//! re-times its sound. With a project, the page gets the edited voice and its words on the
//! edited file's clock, so text lands as it is spoken.

mod blender;
mod sound;

pub(crate) use blender::*;
use sound::*;

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use ac_core::Home;
use ac_core::config::Config;
use ac_post::Ctx;
use ac_post::Words;
use ac_render::edit;
use serde_json::{Value, json};

use crate::assets_cmd;
use crate::cli::MotionAction;
use crate::error::{AppError, Result};

const RENDER: &str = include_str!("../motion/render.mjs");
const KIT: &str = include_str!("../motion/motion.js");
const STARTER: &str = include_str!("../motion/index.html");
const BLENDER_KIT: &str = include_str!("../motion/blender_kit.py");
const SCENE: &str = include_str!("../motion/scene.py");
/// The kit's first line: a motion.js that starts with it is the kit, refreshed on every run.
const KIT_MARK: &str = "// aftercast motion kit";

type Res<T> = std::result::Result<T, String>;

fn usage(msg: impl Into<String>) -> AppError {
    AppError::Usage(msg.into())
}

/// The starter page and the kit it draws with, in a folder of their own.
pub fn starter(dir: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(dir.join("fonts"))?;
    std::fs::write(dir.join("index.html"), STARTER)?;
    std::fs::write(dir.join("motion.js"), KIT)
}

pub fn run(home: &Home, config_path: &Path, action: MotionAction) -> Result<u8> {
    let config = Config::load(config_path)?;
    match action {
        MotionAction::New {
            dir,
            project,
            from,
            to,
            blender,
        } => {
            let dir = std::path::absolute(&dir)?;
            if blender {
                let scene = dir.join("scene.py");
                if scene.exists() {
                    return Err(usage(format!("{} has a scene already", dir.display())));
                }
                std::fs::create_dir_all(&dir)?;
                std::fs::write(&scene, SCENE)?;
                println!(
                    "{}\n`aftercast motion blender {} --still 1 --still 125` to look at it",
                    scene.display(),
                    dir.display()
                );
                return Ok(0);
            }
            let page = dir.join("index.html");
            if page.exists() {
                return Err(usage(format!("{} has a page already", dir.display())));
            }
            starter(&dir)?;
            if let Some(p) = project {
                let (lines, len) = voice(home, config_path, &p, &dir, from, to).map_err(usage)?;
                println!("voice.js: {lines} lines, {len:.1} s of the edited voice (voice.m4a)");
            }
            println!(
                "{}\nopen it in a browser to watch it; `aftercast motion sheet {}` to look at it",
                page.display(),
                page.display()
            );
        }
        MotionAction::Still {
            page,
            times,
            scale,
            gpu,
        } => {
            let out = out_dir(&page).join("stills");
            let r = render(
                home,
                &config,
                &page,
                gpu,
                json!({ "mode": "stills", "times": times, "scale": scale, "out": out }),
            )?;
            for f in r["files"].as_array().into_iter().flatten() {
                println!("{}", f.as_str().unwrap_or_default());
            }
        }
        MotionAction::Sheet {
            page,
            count,
            range,
            gpu,
        } => {
            let out = out_dir(&page).join("sheet.jpg");
            let r = render(
                home,
                &config,
                &page,
                gpu,
                json!({ "mode": "sheet", "count": count, "range": span(range.as_deref())?, "out": out }),
            )?;
            println!("{}", r["file"].as_str().unwrap_or_default());
        }
        MotionAction::Board { page, gpu } => {
            let file = page_dir(&page).join("storyboard.json");
            let board: Value =
                serde_json::from_str(&std::fs::read_to_string(&file).map_err(|e| {
                    usage(format!(
                        "{}: {e} (write the storyboard there first)",
                        file.display()
                    ))
                })?)
                .map_err(|e| usage(format!("{}: {e}", file.display())))?;
            let out = out_dir(&page).join("storyboard.jpg");
            let r = render(
                home,
                &config,
                &page,
                gpu,
                json!({ "mode": "board", "board": board, "out": out }),
            )?;
            println!(
                "{} ({} shots)",
                r["file"].as_str().unwrap_or_default(),
                r["shots"]
            );
        }
        MotionAction::Events { page } => {
            let r = render(home, &config, &page, false, json!({ "mode": "info" }))?;
            println!(
                "{:.2} s, {}x{}",
                r["total"].as_f64().unwrap_or(0.0),
                r["size"][0],
                r["size"][1]
            );
            for e in r["events"].as_array().into_iter().flatten() {
                println!(
                    "{:8.3}  {}",
                    e["t"].as_f64().unwrap_or(0.0),
                    e["name"].as_str().unwrap_or_default()
                );
            }
        }
        MotionAction::Render {
            page,
            out,
            fps,
            mut scale,
            draft,
            range,
            alpha,
            audio,
            silent,
            gpu,
        } => {
            if draft {
                scale *= 0.5;
            }
            let name = page_dir(&page)
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| "motion".into());
            let out = out.unwrap_or_else(|| {
                out_dir(&page).join(format!(
                    "{name}{}.{}",
                    if draft { " draft" } else { "" },
                    if alpha { "mov" } else { "mp4" }
                ))
            });
            let sound = if silent {
                None
            } else {
                sound_for(&config, &page, audio)?
            };
            let r = render(
                home,
                &config,
                &page,
                gpu,
                json!({
                    "mode": "video", "out": out, "fps": fps, "scale": scale, "alpha": alpha,
                    "range": span(range.as_deref())?, "audio": sound, "ffmpeg": config.paths.ffmpeg,
                }),
            )?;
            println!(
                "{}  ({} frames at {fps} fps, drawn in {:.0} s{})",
                out.display(),
                r["frames"],
                r["seconds"].as_f64().unwrap_or(0.0),
                if sound.is_some() { ", with sound" } else { "" }
            );
        }
        MotionAction::Mix { page, quant, gain } => mix(home, &config, &page, quant, gain)?,
        MotionAction::Synth { dir } => {
            let python = home.voice_python();
            let helpers = ac_post::write_helpers(home).map_err(usage)?;
            let ok = Command::new(&python)
                .arg(helpers.join("motion.py"))
                .arg("synth")
                .arg(std::path::absolute(&dir)?)
                .status()
                .map_err(|e| usage(format!("cannot run the GPU venv's Python ({e})")))?;
            if !ok.success() {
                return Err(usage("the sound kit could not be made"));
            }
        }
        MotionAction::Loudness { file } => loudness(&config, &file)?,
        MotionAction::Blender {
            dir,
            draft,
            stills,
            audio,
            silent,
        } => blender(home, &config, &dir, draft, stills, audio, silent)?,
        MotionAction::Cutout {
            image,
            pockets,
            tolerance,
        } => {
            let out = beside(&image, "cutout", "png");
            let mut args = vec![
                "cutout".into(),
                arg(&image)?,
                arg(&out)?,
                "--tolerance".into(),
                tolerance.to_string(),
            ];
            if pockets {
                args.push("--pockets".into());
            }
            let r = helper(home, &args)?;
            println!(
                "{}  ({:.0} % kept; check it over a loud colour: aftercast motion grid)",
                out.display(),
                r["kept"].as_f64().unwrap_or(0.0) * 100.0
            );
        }
        MotionAction::Grid { image } => {
            let out = beside(&image, "grid", "jpg");
            helper(home, &["grid".into(), arg(&image)?, arg(&out)?])?;
            println!("{}", out.display());
        }
        MotionAction::Track {
            video,
            points,
            name,
        } => {
            let stem = video
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_default();
            let out = video.with_file_name(format!("{stem}.track.js"));
            let mut args = vec![
                "track".into(),
                arg(&video)?,
                arg(&out)?,
                "--name".into(),
                name.unwrap_or(stem),
            ];
            for p in points {
                args.extend(["--point".into(), p]);
            }
            let r = helper(home, &args)?;
            match r["lost_at"].as_u64() {
                Some(f) => println!(
                    "{} ({} frames; lost at frame {f}: pick a point with more texture, or track a shorter stretch)",
                    out.display(),
                    r["frames"]
                ),
                None => println!(
                    "{} ({} frames, held to the end)",
                    out.display(),
                    r["frames"]
                ),
            }
        }
        MotionAction::Matte { input, out } => {
            let video = !matches!(
                input
                    .extension()
                    .and_then(|e| e.to_str())
                    .map(str::to_ascii_lowercase)
                    .as_deref(),
                Some("png" | "jpg" | "jpeg" | "webp")
            );
            let out =
                out.unwrap_or_else(|| beside(&input, "matte", if video { "mov" } else { "png" }));
            let models = arg(&home.models_dir().join("hf"))?;
            let ffmpeg = config.paths.ffmpeg.to_string_lossy().into_owned();
            helper(
                home,
                &[
                    "matte".into(),
                    arg(&input)?,
                    arg(&out)?,
                    "--models".into(),
                    models,
                    "--ffmpeg".into(),
                    ffmpeg,
                ],
            )?;
            println!("{}", out.display());
        }
    }
    Ok(ac_core::exit::OK)
}

/// `<dir>/<stem> <what>.<ext>` beside a file.
fn beside(file: &Path, what: &str, ext: &str) -> PathBuf {
    let stem = file
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    file.with_file_name(format!("{stem} {what}.{ext}"))
}

fn arg(p: &Path) -> Result<String> {
    Ok(std::path::absolute(p)?.to_string_lossy().into_owned())
}

/// Runs python/motion.py in the GPU venv; its last line is JSON.
fn helper(home: &Home, args: &[String]) -> Result<Value> {
    let python = home.voice_python();
    if !python.exists() {
        return Err(usage("this needs the GPU venv: run `aftercast setup`"));
    }
    let helpers = ac_post::write_helpers(home).map_err(usage)?;
    let out = Command::new(&python)
        .arg(helpers.join("motion.py"))
        .args(args)
        .env("PYTHONIOENCODING", "utf-8")
        .stdin(Stdio::null())
        .stderr(Stdio::inherit())
        .output()
        .map_err(|e| usage(format!("cannot run the GPU venv's Python ({e})")))?;
    let text = String::from_utf8_lossy(&out.stdout);
    if !out.status.success() {
        return Err(usage(format!("{} failed: {}", args[0], text.trim())));
    }
    Ok(text
        .lines()
        .rev()
        .find_map(|l| serde_json::from_str(l).ok())
        .unwrap_or(Value::Null))
}

fn page_dir(page: &Path) -> PathBuf {
    let page = std::path::absolute(page).unwrap_or_else(|_| page.to_path_buf());
    if page.is_dir() {
        page
    } else {
        page.parent().map(Path::to_path_buf).unwrap_or_default()
    }
}

/// Everything a page's commands write goes to its out/.
fn out_dir(page: &Path) -> PathBuf {
    page_dir(page).join("out")
}

/// `2.5..4` as [2.5, 4].
fn span(s: Option<&str>) -> Result<Option<[f64; 2]>> {
    let Some(s) = s else { return Ok(None) };
    let bad = || usage(format!("{s}: want a stretch like 2.5..4"));
    let (a, b) = s.split_once("..").ok_or_else(bad)?;
    let (a, b): (f64, f64) = (
        a.trim().parse().map_err(|_| bad())?,
        b.trim().parse().map_err(|_| bad())?,
    );
    if b <= a {
        return Err(bad());
    }
    Ok(Some([a, b]))
}

/// Chrome, or Edge (every Windows has it); `AFTERCAST_BROWSER` names another.
fn browser() -> Res<PathBuf> {
    if let Ok(p) = std::env::var("AFTERCAST_BROWSER") {
        return Ok(p.into());
    }
    [
        "C:/Program Files/Google/Chrome/Application/chrome.exe",
        "C:/Program Files (x86)/Google/Chrome/Application/chrome.exe",
        "C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe",
        "C:/Program Files/Microsoft/Edge/Application/msedge.exe",
        "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
        "/usr/bin/google-chrome",
        "/usr/bin/chromium",
        "/usr/bin/chromium-browser",
    ]
    .iter()
    .map(PathBuf::from)
    .find(|p| p.exists())
    .ok_or_else(|| "no Chrome or Edge found: set AFTERCAST_BROWSER to one".into())
}

/// Runs render.mjs on a page and returns the JSON line it ends with.
fn render(home: &Home, config: &Config, page: &Path, gpu: bool, mut opts: Value) -> Result<Value> {
    let page = std::path::absolute(page)?;
    let page = if page.is_dir() {
        page.join("index.html")
    } else {
        page
    };
    if !page.exists() {
        return Err(usage(format!("no page at {}", page.display())));
    }
    refresh_kit(&page);
    if let Some(out) = opts["out"].as_str().map(PathBuf::from) {
        let dir = if opts["mode"] == "stills" {
            out.clone()
        } else {
            out.parent().map(Path::to_path_buf).unwrap_or_default()
        };
        std::fs::create_dir_all(dir)?;
    }
    let script = home.join("state/motion/render.mjs");
    std::fs::create_dir_all(script.parent().expect("has a parent"))?;
    std::fs::write(&script, RENDER)?;
    opts["page"] = json!(page);
    opts["browser"] = json!(browser().map_err(usage)?);
    opts["gpu"] = json!(gpu);
    if opts["ffmpeg"].is_null() {
        opts["ffmpeg"] = json!(config.paths.ffmpeg);
    }
    let out = Command::new("node")
        .arg(&script)
        .arg(opts.to_string())
        .stdin(Stdio::null())
        .stderr(Stdio::inherit())
        .output()
        .map_err(|e| {
            usage(format!(
                "cannot run node ({e}): install Node.js 22 or newer"
            ))
        })?;
    let last = String::from_utf8_lossy(&out.stdout)
        .lines()
        .last()
        .unwrap_or_default()
        .to_owned();
    let r: Value = serde_json::from_str(&last)
        .unwrap_or(json!({ "error": "the renderer stopped without a word" }));
    for e in r["errors"].as_array().into_iter().flatten() {
        eprintln!("page: {}", e.as_str().unwrap_or_default());
    }
    if !out.status.success() || r["error"].is_string() {
        return Err(usage(format!(
            "{}: {}",
            page.display(),
            r["error"].as_str().unwrap_or("failed")
        )));
    }
    Ok(r)
}

const LOTTIE: &str = include_str!("../motion/lottie.js");
/// Draws a Telegram animated sticker (gzipped Lottie) for render.mjs, at 512 pixels.
const STICKER_PAGE: &str = r#"<!doctype html><style>html,body{margin:0;background:transparent}#s{width:512px;height:512px}</style>
<div id="s"></div><script src="lottie.js"></script><script>
let a, d;
window.SIZE = [512, 512];
window.ready = fetch("s.tgs").then(r => new Response(r.body.pipeThrough(new DecompressionStream("gzip"))).json()).then(data => {
  d = data;
  window.TOTAL = Math.min(10, (d.op - d.ip) / d.fr);
  a = lottie.loadAnimation({ container: document.getElementById("s"), renderer: "svg", autoplay: false, loop: false, animationData: d });
});
window.renderAt = t => a && a.goToAndStop(Math.min(t * d.fr, d.op - d.ip - 1), true);
</script>"#;

/// An animated sticker as an animated PNG, which keeps its soft edges and loops: a
/// Telegram `.tgs`, or a video sticker (`.webm`, VP9 with transparency).
pub(crate) fn sticker(home: &Home, config: &Config, from: &Path, out: &Path) -> Result<()> {
    let webm = from
        .extension()
        .is_some_and(|x| x.eq_ignore_ascii_case("webm"));
    let ffmpeg = |input: &[&str], from: &Path| -> Result<()> {
        let done = Command::new(&config.paths.ffmpeg)
            .args(["-y", "-v", "error"])
            .args(input)
            .arg("-i")
            .arg(from)
            .args(["-plays", "0", "-pix_fmt", "rgba", "-f", "apng"])
            .arg(out)
            .stdin(Stdio::null())
            .output()?;
        if done.status.success() {
            Ok(())
        } else {
            let why = String::from_utf8_lossy(&done.stderr);
            Err(usage(format!("ffmpeg could not read the sticker: {why}")))
        }
    };
    if webm {
        return ffmpeg(&["-c:v", "libvpx-vp9"], from);
    }
    let work = home.join(&format!("state/sticker-{}", std::process::id()));
    let made = (|| {
        std::fs::create_dir_all(&work)?;
        std::fs::write(work.join("index.html"), STICKER_PAGE)?;
        std::fs::write(work.join("lottie.js"), LOTTIE)?;
        std::fs::copy(from, work.join("s.tgs"))?;
        let mov = work.join("s.mov");
        let opts = json!({ "mode": "video", "out": mov, "alpha": true, "fps": 30 });
        render(home, config, &work, false, opts)?;
        ffmpeg(&[], &mov)
    })();
    let _ = std::fs::remove_dir_all(&work);
    made
}

/// A page's motion.js that is the kit (not one written by hand) follows the kit's updates.
fn refresh_kit(page: &Path) {
    let kit = page.with_file_name("motion.js");
    if std::fs::read_to_string(&kit).is_ok_and(|t| t.starts_with(KIT_MARK) && t != KIT) {
        let _ = std::fs::write(kit, KIT);
    }
}

#[cfg(test)]
mod tests;
