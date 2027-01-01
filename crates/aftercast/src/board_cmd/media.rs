//! The files a timeline plays, and a clip turned backwards.

use super::*;

/// What each clip of the timeline plays: its asset's file, or its own file.
pub fn media(home: &Home, dir: &Path, seq: &seq::Sequence) -> HashMap<String, Media> {
    media_in(assets_cmd::open(home).ok().as_ref(), dir, seq)
}

/// [`media`] from a catalog that is open already.
pub fn media_in(
    cat: Option<&ac_library::assets::Catalog>,
    dir: &Path,
    seq: &seq::Sequence,
) -> HashMap<String, Media> {
    let mut out = HashMap::new();
    let shelf = ac_render::media::load(dir).unwrap_or_default();
    for c in &seq.sounded().clips {
        let read = ac_render::media::key(c.asset, c.file.as_deref())
            .and_then(|k| shelf.files.get(&k))
            .map(ac_render::media::Entry::reading)
            .unwrap_or_default();
        let m = if let Some(id) = c.asset {
            cat.and_then(|cat| cat.get(id).ok().flatten())
                .map(|a| Media {
                    kind: kind(&a.kind),
                    from: a.start.unwrap_or(0.0),
                    path: a.path,
                    read,
                })
        } else if let Some(f) = &c.file {
            let p = Path::new(f);
            let p = if p.is_absolute() {
                p.to_path_buf()
            } else {
                dir.join(p)
            };
            lib::kind_of(&p).filter(|_| p.is_file()).map(|k| Media {
                kind: kind(k),
                from: 0.0,
                path: p,
                read,
            })
        } else {
            None
        };
        if let Some(m) = m {
            out.insert(c.id.clone(), m);
        }
    }
    out
}

pub fn kind(k: &str) -> MediaKind {
    match k {
        "image" => MediaKind::Image,
        "gif" => MediaKind::Gif,
        "audio" => MediaKind::Audio,
        _ => MediaKind::Video,
    }
}

/// Turns a video or sound clip backwards in place: what it plays is made again, reversed,
/// into the project's `elements/`, and a second call puts back what it played before.
pub fn reverse(home: &Home, ctx: &Ctx, plan: &[Seg], id: &str) -> std::result::Result<(), String> {
    let (dir, ffmpeg) = (&ctx.dir, &ctx.config.paths.ffmpeg);
    let mut s = seq::load(&ctx.place)?;
    let found = media(home, dir, &s).remove(id);
    let clip = s
        .clips
        .iter_mut()
        .find(|c| c.id == id)
        .ok_or_else(|| format!("no clip {id}"))?;
    if let Some(was) = clip.unreversed.take() {
        clip.asset = was["asset"].as_i64();
        clip.file = was["file"].as_str().map(str::to_owned);
        clip.from = was["from"].as_f64().unwrap_or(0.0);
    } else {
        let m = found.ok_or("the clip's file is not found")?;
        let sound = m.kind == MediaKind::Audio;
        if !sound && m.kind != MediaKind::Video {
            return Err("only a video or a sound plays backwards".into());
        }
        let length = (crate::favorites::played_at(plan, clip.end)
            - crate::favorites::played_at(plan, clip.start))
            * clip.rate()
            * m.read.pace;
        let from = m.at(clip.from);
        let of = format!("{}|{from:.3}|{length:.3}", m.path.display());
        let name: String = Sha256::digest(of)
            .iter()
            .take(8)
            .map(|b| format!("{b:02x}"))
            .collect();
        let file = format!("elements/rev-{name}.{}", if sound { "m4a" } else { "mp4" });
        fs::create_dir_all(dir.join("elements")).map_err(|e| e.to_string())?;
        let out = dir.join(&file);
        if !out.is_file() {
            backwards(ffmpeg, &m.path, (from, length), sound, &out)?;
        }
        // Read as the file it is made of: what it says of itself is the same.
        ac_render::media::change(dir, |shelf| {
            let key = ac_render::media::key(clip.asset, clip.file.as_deref());
            if let Some(e) = key.and_then(|k| shelf.files.get(&k)).cloned() {
                shelf.files.insert(file.clone(), e);
            }
            Ok(())
        })?;
        clip.unreversed = Some(serde_json::json!({
            "asset": clip.asset, "file": clip.file, "from": clip.from,
        }));
        clip.asset = None;
        clip.file = Some(file);
        clip.from = 0.0;
    }
    seq::save(&ctx.place, &s)
}

/// `length` seconds of `src` from `from`, played backwards into `out`. ffmpeg holds all it
/// reverses in memory, so it is turned a few seconds at a time, the last piece first, and
/// the pieces joined: any length can be turned.
pub(super) fn backwards(
    ffmpeg: &Path,
    src: &Path,
    (from, length): (f64, f64),
    sound: bool,
    out: &Path,
) -> std::result::Result<(), String> {
    const PIECE: f64 = 5.0;
    let run = |cmd: &mut std::process::Command| {
        let done = cmd.output().map_err(|e| format!("ffmpeg: {e}"))?;
        if done.status.success() {
            Ok(())
        } else {
            Err(String::from_utf8_lossy(&done.stderr).trim().to_owned())
        }
    };
    let ff = || {
        let mut cmd = std::process::Command::new(ffmpeg);
        cmd.args(["-v", "error", "-y"]);
        cmd
    };
    let parts = out.with_extension("parts");
    fs::create_dir_all(&parts).map_err(|e| e.to_string())?;
    let done = (|| {
        let mut list = String::new();
        let n = (length / PIECE).ceil().max(1.0) as u32;
        for i in (0..n).rev() {
            let at = f64::from(i) * PIECE;
            // Sound as plain samples: joined before it is packed, so no gap at a join.
            let part = parts.join(format!("{i}.{}", if sound { "wav" } else { "mp4" }));
            let mut cmd = ff();
            cmd.args(["-ss", &format!("{:.3}", from + at)])
                .args(["-t", &format!("{:.3}", PIECE.min(length - at))])
                .arg("-i")
                .arg(src);
            if sound {
                cmd.args(["-vn", "-af", "areverse"]);
            } else {
                cmd.args(["-an", "-vf", "reverse", "-c:v", "libx264", "-crf", "18"]);
                cmd.args(["-pix_fmt", "yuv420p"]);
            }
            run(cmd.arg(&part))?;
            list.push_str(&format!(
                "file '{i}.{}'\n",
                if sound { "wav" } else { "mp4" }
            ));
        }
        let order = parts.join("list.txt");
        fs::write(&order, list).map_err(|e| e.to_string())?;
        let mut cmd = ff();
        cmd.args(["-f", "concat", "-safe", "0", "-i"]).arg(&order);
        if sound {
            cmd.args(["-c:a", "aac", "-b:a", "192k"]);
        } else {
            cmd.args(["-c", "copy"]);
        }
        run(cmd.arg(out))
    })();
    let _ = fs::remove_dir_all(&parts);
    if done.is_err() {
        let _ = fs::remove_file(out);
    }
    done
}
