//! Blender: where it is, and a scene rendered with it.

use super::*;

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

pub(super) fn blender(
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
