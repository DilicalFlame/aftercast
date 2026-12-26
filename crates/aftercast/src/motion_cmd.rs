//! `aftercast motion`: animations built as code. A page (canvas or plain HTML) draws any
//! second it is asked for; `motion/render.mjs` drives headless Chrome or Edge through it frame
//! by frame and hands the frames to ffmpeg. Sound is placed on the page's own beats
//! (`window.EVENTS`) by `python/motion.py`, from the asset library, so a re-timed page
//! re-times its sound. With a project, the page gets the edited voice and its words on the
//! edited file's clock, so text lands as it is spoken.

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

/// The voice of a project, as the animation hears it: the edited file (rendered first when
/// it is behind the edits), cut to the stretch asked for, and every line and word moved
/// from the recording's clock to the edited file's. Writes voice.m4a and voice.js.
fn voice(
    home: &Home,
    config_path: &Path,
    project: &str,
    dir: &Path,
    from: Option<f64>,
    to: Option<f64>,
) -> Res<(usize, f64)> {
    let config = Config::load(config_path).map_err(|e| e.to_string())?;
    let pdir = crate::session_dir(home, &config, Some(project)).map_err(|e| e.to_string())?;
    let mut ctx = Ctx::open(home.clone(), config, &pdir)?;
    let words: Words = serde_json::from_str(
        &std::fs::read_to_string(ctx.derived("words.json"))
            .map_err(|_| format!("{project} has no transcript yet: run aftercast post first"))?,
    )
    .map_err(|e| e.to_string())?;
    let alone = edit::alone(&ctx)?;
    let voice = edit::voice(&mut ctx)?;
    drop(alone);
    let plan = edit::plan_for(&mut ctx)?;
    let total = edit::length(&plan);
    let (a, b) = (from.unwrap_or(0.0).max(0.0), to.unwrap_or(total).min(total));
    if b <= a {
        return Err(format!(
            "{a:.1}..{b:.1} is no stretch of the {total:.1} s voice"
        ));
    }
    let lines = timed_lines(&words, &plan, a, b);
    let ffmpeg = &ctx.config.paths.ffmpeg;
    let ok = Command::new(ffmpeg)
        .args([
            "-v",
            "error",
            "-y",
            "-ss",
            &format!("{a:.3}"),
            "-to",
            &format!("{b:.3}"),
            "-i",
        ])
        .arg(voice)
        .args(["-vn", "-c:a", "aac", "-b:a", "256k"])
        .arg(dir.join("voice.m4a"))
        .status()
        .map_err(|e| e.to_string())?;
    if !ok.success() {
        return Err("the voice could not be cut out of the edited file".into());
    }
    let n = lines.len();
    let js = json!({ "src": "voice.m4a", "length": b - a, "project": project, "from": a, "lines": lines });
    std::fs::write(
        dir.join("voice.js"),
        format!(
            "// The voice: the edited project, its lines and words in seconds of voice.m4a.\n// Written by `aftercast motion new --project`; write it again rather than by hand.\nwindow.VOICE = {};\n",
            serde_json::to_string_pretty(&js).unwrap_or_default()
        ),
    )
    .map_err(|e| e.to_string())?;
    Ok((n, b - a))
}

/// A second of the recording on the edited file's clock; none when it was cut.
fn edited_at(plan: &[edit::Seg], t: f64) -> Option<f64> {
    let mut at = 0.0;
    for s in plan {
        if t >= s.start && t <= s.end {
            return Some(at + (t - s.start) / s.speed);
        }
        at += (s.end - s.start) / s.speed;
    }
    None
}

/// The transcript's lines within [a, b] of the edited file, counted from a.
fn timed_lines(words: &Words, plan: &[edit::Seg], a: f64, b: f64) -> Vec<Value> {
    words
        .segments
        .iter()
        .filter_map(|seg| {
            let ws: Vec<Value> = seg
                .words
                .iter()
                .filter_map(|w| {
                    let (s, e) = (edited_at(plan, w.start)?, edited_at(plan, w.end)?);
                    (s >= a && e <= b)
                        .then(|| json!({ "w": w.w.trim(), "s": round(s - a), "e": round(e - a) }))
                })
                .collect();
            let (s, e) = (ws.first()?["s"].as_f64()?, ws.last()?["e"].as_f64()?);
            let text = ws
                .iter()
                .filter_map(|w| w["w"].as_str())
                .collect::<Vec<_>>()
                .join(" ");
            let mut line = json!({ "text": text, "s": s, "e": e, "words": ws });
            if let Some(em) = &seg.emotion {
                line["emotion"] = json!(em);
            }
            Some(line)
        })
        .collect()
}

fn round(t: f64) -> f64 {
    (t * 1000.0).round() / 1000.0
}

/// What goes under a render: the sounds asked for, or the voice and the mixed sound when
/// they are there. Two or more are mixed into one file first.
fn sound_for(config: &Config, page: &Path, asked: Vec<PathBuf>) -> Result<Option<PathBuf>> {
    let dir = page_dir(page);
    let list: Vec<PathBuf> = if asked.is_empty() {
        [dir.join("voice.m4a"), dir.join("out/sound.wav")]
            .into_iter()
            .filter(|p| p.exists())
            .collect()
    } else {
        asked
            .into_iter()
            .map(|p| std::path::absolute(p).unwrap_or_default())
            .collect()
    };
    match list.len() {
        0 => Ok(None),
        1 => Ok(Some(list.into_iter().next().expect("one"))),
        n => {
            let to = dir.join("out/.under.wav");
            std::fs::create_dir_all(dir.join("out"))?;
            let mut cmd = Command::new(&config.paths.ffmpeg);
            cmd.args(["-v", "error", "-y"]);
            for p in &list {
                cmd.arg("-i").arg(p);
            }
            let ok = cmd
                .args([
                    "-filter_complex",
                    &format!("amix=inputs={n}:normalize=0:duration=longest"),
                ])
                .arg(&to)
                .status()?;
            if !ok.success() {
                return Err(usage("the sounds could not be mixed"));
            }
            Ok(Some(to))
        }
    }
}

/// Finds each cue's sound (an asset `a12`, a file, or words to look for among the library's
/// sounds), then mixes them on the page's beats into out/sound.wav; the credits the sounds
/// ask for go to out/sound credits.txt.
fn mix(home: &Home, config: &Config, page: &Path, quant: f64, gain: f64) -> Result<()> {
    let dir = page_dir(page);
    let file = dir.join("cues.json");
    let cues: Vec<Value> = serde_json::from_str(&std::fs::read_to_string(&file).map_err(|e| {
        usage(format!(
            "{}: {e} (write the cues there first)",
            file.display()
        ))
    })?)
    .map_err(|e| usage(format!("{}: {e}", file.display())))?;
    let info = render(home, config, page, false, json!({ "mode": "info" }))?;
    let events: serde_json::Map<String, Value> = info["events"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|e| Some((e["name"].as_str()?.to_owned(), e["t"].clone())))
        .collect();
    let cat = assets_cmd::open(home).map_err(usage)?;
    let (mut beds, mut hits, mut credits) = (Vec::new(), Vec::new(), Vec::new());
    for mut c in cues {
        let what = c["sound"]
            .as_str()
            .ok_or_else(|| usage(format!("a cue without a sound: {c}")))?
            .to_owned();
        let (path, name, credit) = find_sound(&cat, &dir, &what).map_err(usage)?;
        if let Some(cr) = credit.filter(|c| !credits.contains(c)) {
            credits.push(cr);
        }
        c["path"] = json!(path);
        c["name"] = json!(name);
        if c["type"] == "bed" {
            beds.push(c)
        } else {
            hits.push(c)
        }
    }
    std::fs::create_dir_all(dir.join("out"))?;
    let out = dir.join("out").join("sound.wav");
    let job = json!({
        "out": out, "ffmpeg": config.paths.ffmpeg, "len": info["total"], "gain": gain, "quant": quant,
        "events": events, "cues": hits, "beds": beds,
    });
    let helpers = ac_post::write_helpers(home).map_err(usage)?;
    let input = helpers.join(format!("motion-mix-{}.json", std::process::id()));
    std::fs::write(&input, job.to_string())?;
    let status = Command::new(home.voice_python())
        .arg(helpers.join("motion.py"))
        .args(["mix", "--in"])
        .arg(&input)
        .env("PYTHONIOENCODING", "utf-8")
        .status()
        .map_err(|e| usage(format!("cannot run the GPU venv's Python ({e})")))?;
    let _ = std::fs::remove_file(&input);
    if !status.success() {
        return Err(usage("the mix failed"));
    }
    if !credits.is_empty() {
        std::fs::write(dir.join("out/sound credits.txt"), credits.join("\n") + "\n")?;
        println!(
            "{} sounds ask for credit: out/sound credits.txt",
            credits.len()
        );
    }
    println!("{}", out.display());
    Ok(())
}

/// A sound by asset id, file, or words: (path, a name to print, the credit it asks for).
fn find_sound(
    cat: &ac_library::assets::Catalog,
    dir: &Path,
    what: &str,
) -> Res<(PathBuf, String, Option<String>)> {
    let credit = |a: &ac_library::assets::Asset| {
        a.credit
            .clone()
            .filter(|_| !a.license.as_deref().is_some_and(ac_library::assets::free))
    };
    if let Some(id) = what.strip_prefix('a').and_then(|n| n.parse::<i64>().ok()) {
        let a = cat.get(id)?.ok_or_else(|| format!("no asset {what}"))?;
        return Ok((
            a.path.clone(),
            format!("{what} {}", a.title.clone().unwrap_or_default()),
            credit(&a),
        ));
    }
    let file = dir.join(what);
    if file.is_file() {
        return Ok((file, what.to_owned(), None));
    }
    let filter = ac_library::assets::Filter {
        kinds: vec!["audio".into()],
        ..Default::default()
    };
    let (a, _) = cat
        .find_words(what, &filter, 1)?
        .into_iter()
        .next()
        .ok_or_else(|| format!("no sound in the library for \"{what}\": name an asset (a12), a file, or other words"))?;
    Ok((
        a.path.clone(),
        format!(
            "a{} {} (for \"{what}\")",
            a.id,
            a.title.clone().unwrap_or_default()
        ),
        credit(&a),
    ))
}

/// Integrated loudness, true peak and silences, from ffmpeg's ebur128 and silencedetect.
fn loudness(config: &Config, file: &Path) -> Result<()> {
    let out = Command::new(&config.paths.ffmpeg)
        .args(["-hide_banner", "-nostats", "-i"])
        .arg(file)
        .args([
            "-vn",
            "-af",
            "silencedetect=n=-45dB:d=0.4,ebur128=peak=true",
            "-f",
            "null",
            "-",
        ])
        .output()?;
    let text = String::from_utf8_lossy(&out.stderr);
    let summary = text.rsplit("Summary:").next().unwrap_or_default();
    let num = |key: &str| {
        summary
            .lines()
            .find(|l| l.trim_start().starts_with(key))
            .and_then(|l| {
                l.split(':')
                    .nth(1)?
                    .split_whitespace()
                    .next()?
                    .parse::<f64>()
                    .ok()
            })
    };
    let (lufs, peak) = (num("I:"), num("Peak:"));
    let silences: Vec<String> = text
        .lines()
        .filter_map(|l| {
            l.split("silence_start: ")
                .nth(1)?
                .split_whitespace()
                .next()
                .map(str::to_owned)
        })
        .collect();
    match lufs {
        Some(l) => println!(
            "loudness {l:.1} LUFS (online video: about -14; a sound stem under music: about -20)"
        ),
        None => println!("loudness: silent"),
    }
    if let Some(p) = peak {
        println!(
            "true peak {p:.1} dBFS{}",
            if p > -1.0 {
                "  (over -1: it may clip once encoded)"
            } else {
                ""
            }
        );
    }
    if !silences.is_empty() {
        println!(
            "{} silences (0.4 s or more), from: {}",
            silences.len(),
            silences.join(" s, ") + " s"
        );
    }
    Ok(())
}

/// Blender: `AFTERCAST_BLENDER`, then the usual places, then the Microsoft Store app's
/// launcher (its blender.exe cannot be run directly; the launcher passes the arguments on,
/// waits and gives back the exit code, but none of the output).
pub fn blender_exe() -> Res<PathBuf> {
    if let Ok(p) = std::env::var("AFTERCAST_BLENDER") {
        return Ok(p.into());
    }
    let mut found: Vec<PathBuf> = std::fs::read_dir("C:/Program Files/Blender Foundation")
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path().join("blender.exe"))
        .filter(|p| p.exists())
        .collect();
    found.sort(); // the newest version last
    if let Some(p) = found.pop() {
        return Ok(p);
    }
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        let store = Path::new(&local).join("Microsoft/WindowsApps/blender-launcher.exe");
        if store.exists() {
            return Ok(store);
        }
    }
    [
        "/Applications/Blender.app/Contents/MacOS/Blender",
        "/usr/bin/blender",
        "/snap/bin/blender",
    ]
    .iter()
    .map(PathBuf::from)
    .find(|p| p.exists())
    .ok_or_else(|| "no Blender found: install it, or set AFTERCAST_BLENDER to blender.exe".into())
}

fn blender(
    home: &Home,
    config: &Config,
    dir: &Path,
    draft: bool,
    stills: Vec<u32>,
    audio: Vec<PathBuf>,
    silent: bool,
) -> Result<()> {
    let dir = std::path::absolute(dir)?;
    if !dir.join("scene.py").exists() {
        return Err(usage(format!(
            "no scene.py in {}: `aftercast motion new {} --blender` starts one",
            dir.display(),
            dir.display()
        )));
    }
    let out = dir.join("out");
    let frames = out.join("frames");
    if stills.is_empty() {
        // Frames of an earlier, longer render would join the video.
        let _ = std::fs::remove_dir_all(&frames);
    }
    std::fs::create_dir_all(&out)?;
    let kit = home.join("state/motion/blender_kit.py");
    std::fs::create_dir_all(kit.parent().expect("has a parent"))?;
    std::fs::write(&kit, BLENDER_KIT)?;
    let log = out.join("blender.log");
    let _ = std::fs::remove_file(&log); // an earlier run's lines are no progress of this one
    let args = json!({ "dir": dir, "out": out, "log": log, "draft": draft, "stills": stills });
    let started = std::time::Instant::now();
    let mut child = Command::new(blender_exe().map_err(usage)?)
        .args([
            "-b",
            "--factory-startup",
            "--python-exit-code",
            "1",
            "--python",
        ])
        .arg(&kit)
        .arg("--")
        .arg(args.to_string())
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| usage(format!("cannot start Blender ({e})")))?;
    let read = || std::fs::read_to_string(&log).unwrap_or_default();
    let mut said = String::new();
    let status = loop {
        if let Some(s) = child.try_wait()? {
            break s;
        }
        std::thread::sleep(std::time::Duration::from_millis(500));
        let last = read()
            .lines()
            .rev()
            .find(|l| l.starts_with("frame "))
            .map(str::to_owned);
        if let Some(l) = last.filter(|l| *l != said) {
            eprint!("\r{l}   ");
            said = l;
        }
    };
    if !said.is_empty() {
        eprintln!();
    }
    let text = read();
    if !status.success() {
        let tail: Vec<&str> = text.lines().rev().take(12).collect();
        let tail: Vec<&str> = tail.into_iter().rev().collect();
        return Err(usage(format!("Blender failed:\n{}", tail.join("\n"))));
    }
    let r: Value = text
        .lines()
        .rev()
        .find_map(|l| serde_json::from_str(l).ok())
        .ok_or_else(|| usage(format!("Blender said nothing back: see {}", log.display())))?;
    let device = text
        .lines()
        .find_map(|l| l.strip_prefix("device "))
        .unwrap_or("?");
    if !stills.is_empty() {
        for f in &stills {
            println!(
                "{}",
                out.join("stills")
                    .join(format!("blender {f}.png"))
                    .display()
            );
        }
        println!("({device}, {:.0} s)", started.elapsed().as_secs_f64());
        return Ok(());
    }
    let alpha = r["transparent"].as_bool().unwrap_or(false);
    let name = dir
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "blender".into());
    let video = out.join(format!(
        "{name}{}.{}",
        if draft { " draft" } else { "" },
        if alpha { "mov" } else { "mp4" }
    ));
    let sound = if silent {
        None
    } else {
        sound_for(config, &dir, audio)?
    };
    let mut ff = Command::new(&config.paths.ffmpeg);
    ff.args(["-v", "error", "-y", "-framerate"])
        .arg(r["fps"].as_f64().unwrap_or(25.0).to_string())
        .args(["-start_number"])
        .arg(r["first"].as_u64().unwrap_or(1).to_string())
        .arg("-i")
        .arg(frames.join("%04d.png"));
    if let Some(s) = &sound {
        ff.arg("-i").arg(s);
    }
    if alpha {
        ff.args([
            "-c:v",
            "prores_ks",
            "-profile:v",
            "4444",
            "-pix_fmt",
            "yuva444p10le",
            "-vendor",
            "apl0",
        ]);
    } else {
        ff.args([
            "-c:v",
            "libx264",
            "-preset",
            "medium",
            "-crf",
            "16",
            "-pix_fmt",
            "yuv420p",
            "-movflags",
            "+faststart",
        ]);
    }
    if sound.is_some() {
        ff.args([
            "-c:a",
            if alpha { "pcm_s16le" } else { "aac" },
            "-b:a",
            "192k",
            "-shortest",
        ]);
    }
    let ok = ff
        .arg(&video)
        .status()
        .map_err(|e| usage(format!("cannot run ffmpeg ({e})")))?;
    if !ok.success() {
        return Err(usage("ffmpeg could not join the frames"));
    }
    println!(
        "{}  ({} frames, {device}, {:.0} s{})",
        video.display(),
        r["frames"],
        started.elapsed().as_secs_f64(),
        if sound.is_some() { ", with sound" } else { "" }
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_move_to_the_edited_clock() {
        let plan = [
            edit::Seg {
                start: 0.0,
                end: 10.0,
                speed: 1.0,
            },
            edit::Seg {
                start: 20.0,
                end: 30.0,
                speed: 2.0,
            },
        ];
        assert_eq!(edited_at(&plan, 5.0), Some(5.0));
        assert_eq!(edited_at(&plan, 15.0), None, "cut");
        assert_eq!(
            edited_at(&plan, 24.0),
            Some(12.0),
            "10 s in, then 4 s played twice as fast"
        );
        assert_eq!(span(Some("2.5..4")).unwrap(), Some([2.5, 4.0]));
        assert!(span(Some("4..2")).is_err());
    }
}
