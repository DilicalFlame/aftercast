//! A storyboard written as text, read line by line.

use super::*;

/// Seconds, or 1:02:03.
pub fn clock(text: &str) -> Option<f64> {
    text.split(':').try_fold(0.0, |s, part| {
        part.trim().parse::<f64>().ok().map(|x| s * 60.0 + x)
    })
}

/// A part of another file, or of another project's recording, copied into this project's
/// `elements/` and laid on its timeline at `at` (seconds of the recording; none: the end).
/// The video goes on for as much of it as passes the end. Returns where it is, and its
/// length.
pub fn paste(
    home: &Home,
    config_path: &Path,
    ctx: &Ctx,
    source: &str,
    ranges: &[(f64, f64)],
    at: Option<f64>,
) -> std::result::Result<(f64, f64), String> {
    // What has the picture, and what has the sound: one file, or a project's two.
    let file = Path::new(source);
    let (picture, sound) = if file.is_file() {
        let p = std::path::absolute(file).map_err(|e| e.to_string())?;
        (p.clone(), p)
    } else {
        let dir = crate::session_dir(home, &ctx.config, Some(source)).map_err(|e| e.to_string())?;
        let other = Ctx::open(
            home.clone(),
            Config::load(config_path).map_err(|e| e.to_string())?,
            &dir,
        )?;
        let shown = other.shown()?;
        let picture = if shown.width > 0 {
            other.shown_video()?
        } else {
            other.master_video()?
        };
        (picture, other.master_video()?)
    };
    let ffprobe = ctx.config.paths.ffmpeg.with_file_name("ffprobe");
    let probe = |path: &Path, select: &str, entry: &str| {
        Command::new(&ffprobe)
            .args(["-v", "error", "-select_streams", select])
            .args(["-show_entries", entry, "-of", "csv=p=0"])
            .arg(path)
            .output()
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned())
            .map_err(|e| format!("ffprobe: {e}"))
    };
    // Cover art is a video stream too.
    let seen = probe(&picture, "V:0", "stream=codec_type")?.starts_with("video");
    let heard = probe(&sound, "a:0", "stream=codec_type")?.starts_with("audio");
    let whole: f64 = probe(&sound, "a:0", "format=duration")?
        .lines()
        .last()
        .and_then(|d| d.parse().ok())
        .or_else(|| probe(&picture, "V:0", "format=duration").ok()?.parse().ok())
        .ok_or_else(|| format!("{source}: no length"))?;
    let ranges: Vec<(f64, f64)> = ranges
        .iter()
        .map(|&(a, b)| (a.max(0.0), b.min(whole)))
        .filter(|(a, b)| b - a >= 0.05)
        .collect();
    let length: f64 = ranges.iter().map(|(a, b)| b - a).sum();
    if ranges.is_empty() {
        return Err(format!("nothing there: {source} is {whole:.1} s long"));
    }
    let id: String = Sha256::digest(format!("{}|{ranges:?}", sound.display()))
        .iter()
        .take(6)
        .map(|b| format!("{b:02x}"))
        .collect();
    let kind = if seen { "mp4" } else { "m4a" };
    let name = format!("elements/paste-{id}.{kind}");
    let out = ctx.dir.join(&name);
    fs::create_dir_all(ctx.dir.join("elements")).map_err(|e| e.to_string())?;
    let ffmpeg = |cmd: &mut Command| -> std::result::Result<(), String> {
        let done = cmd.output().map_err(|e| format!("ffmpeg: {e}"))?;
        if done.status.success() {
            Ok(())
        } else {
            Err(String::from_utf8_lossy(&done.stderr).trim().to_owned())
        }
    };
    let ff = || {
        let mut cmd = Command::new(&ctx.config.paths.ffmpeg);
        cmd.args(["-v", "error", "-y"]);
        cmd
    };
    // One range: cut straight. Several (cuts lie between them): each, then joined.
    let parts = out.with_extension("parts");
    fs::create_dir_all(&parts).map_err(|e| e.to_string())?;
    let made = (|| {
        let mut list = String::new();
        for (n, (a, b)) in ranges.iter().enumerate() {
            let piece = if ranges.len() == 1 {
                out.clone()
            } else {
                let ext = if seen { "mp4" } else { "wav" };
                list.push_str(&format!("file '{n}.{ext}'\n"));
                parts.join(format!("{n}.{ext}"))
            };
            let (ss, t) = (format!("{a:.3}"), format!("{:.3}", b - a));
            let mut cmd = ff();
            let input = |cmd: &mut Command, path: &Path| {
                cmd.args(["-ss", &ss, "-t", &t]).arg("-i").arg(path);
            };
            if seen {
                input(&mut cmd, &picture);
                if heard && sound != picture {
                    input(&mut cmd, &sound);
                    cmd.args(["-map", "0:V:0", "-map", "1:a:0"]);
                } else {
                    cmd.args(["-map", "0:V:0", "-map", "0:a:0?"]);
                }
                cmd.args(["-c:v", "libx264", "-crf", "18", "-pix_fmt", "yuv420p"]);
                cmd.args(["-c:a", "aac", "-b:a", "192k"]);
            } else {
                input(&mut cmd, &sound);
                cmd.arg("-vn");
                if ranges.len() == 1 {
                    cmd.args(["-c:a", "aac", "-b:a", "192k"]);
                }
            }
            ffmpeg(cmd.arg(&piece))?;
        }
        if ranges.len() == 1 {
            return Ok(());
        }
        let order = parts.join("list.txt");
        fs::write(&order, list).map_err(|e| e.to_string())?;
        let mut cmd = ff();
        cmd.args(["-f", "concat", "-safe", "0", "-i"]).arg(&order);
        if seen {
            cmd.args(["-c", "copy"]);
        } else {
            cmd.args(["-c:a", "aac", "-b:a", "192k"]);
        }
        ffmpeg(cmd.arg(&out))
    })();
    let _ = fs::remove_dir_all(&parts);
    made?;

    let mut s = seq::load(&ctx.place)?;
    let recorded = ctx.master()?.duration_s;
    let at = at.unwrap_or(recorded + s.tail).max(0.0);
    let end = at + length;
    if end > recorded + s.tail {
        s.tail = ((end - recorded) * 100.0).ceil() / 100.0;
    }
    let label = file
        .file_stem()
        .map_or(source, |n| n.to_str().unwrap_or(source));
    let mut lay = |track: &str, extra: serde_json::Value| -> std::result::Result<(), String> {
        let mut clip = serde_json::json!({
            "id": format!("p{id}{}", s.clips.len()),
            "track": track, "start": at, "end": end, "file": name,
            "label": label.chars().take(80).collect::<String>(),
        });
        if let (Some(c), Some(e)) = (clip.as_object_mut(), extra.as_object()) {
            c.extend(e.clone());
        }
        s.clips
            .push(serde_json::from_value(clip).map_err(|e| e.to_string())?);
        Ok(())
    };
    if seen {
        // Past the end it is the scene; over the recording it lies on top.
        let track = if at >= recorded - 0.01 { "v1" } else { "v2" };
        lay(track, serde_json::json!({ "fit": "contain" }))?;
    }
    if heard {
        // Past the end, another recording's sound carries the voice on.
        let voice = at >= recorded - 0.01 && !file.is_file();
        lay(
            if voice { seq::VOICEOVER } else { "a4" },
            serde_json::json!({}),
        )?;
        // A track of its own, at full level: the others may be turned down.
        if !voice && !s.tracks.iter().any(|t| t.id == "a4") {
            s.tracks.push(
                serde_json::from_value(
                    serde_json::json!({ "id": "a4", "kind": "audio", "name": "Pasted" }),
                )
                .map_err(|e| e.to_string())?,
            );
        }
    }
    seq::save(&ctx.place, &s)?;
    Ok((at, length))
}

/// The clips past the recording's end that have sound, and the files they play.
pub(super) fn said(
    home: &Home,
    dir: &Path,
    recorded: f64,
) -> Result<Vec<(edit::Said, PathBuf)>, String> {
    let s = seq::load(dir)?;
    let media = media(home, dir, &s);
    Ok(s.clips
        .iter()
        .filter(|c| c.start >= recorded - 0.05)
        .filter_map(|c| {
            let m = media.get(&c.id)?;
            matches!(m.kind, MediaKind::Video | MediaKind::Audio).then(|| {
                let said = edit::Said {
                    id: heard_as(c, m),
                    voice: c.track == seq::VOICEOVER,
                    start: c.start,
                    end: c.end,
                    from: m.at(c.from) / (c.rate() * m.read.pace),
                    speed: c.rate() * m.read.pace,
                };
                (said, m.path.clone())
            })
        })
        .collect())
}
