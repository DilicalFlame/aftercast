//! The edited sound made into a file, and whether the one there is still right.

use super::*;

pub fn duration(ctx: &Ctx) -> Result<f64> {
    Ok(ctx.master()?.duration_s)
}

/// The recording's picture and its frame rate; none for audio alone.
pub(super) fn picture(ctx: &Ctx) -> Result<Option<(PathBuf, f64)>> {
    let m = ctx.master()?;
    if m.width == 0 {
        return Ok(None);
    }
    Ok(Some((ctx.master_video()?, m.fps)))
}

/// The finished file: `out/<title>.m4a`, or `.mp4` with a picture.
pub fn out_path(ctx: &Ctx) -> PathBuf {
    let title = ctx
        .session
        .meta
        .title_at_start
        .as_deref()
        .unwrap_or_default();
    let mut name = ac_core::series::slugify(title);
    if name.is_empty() {
        name = "edit".into();
    }
    let ext = match ctx.master() {
        Ok(m) if m.width > 0 => "mp4",
        _ => "m4a",
    };
    if let Some(id) = ctx.film() {
        name = format!("{name}-{id}");
    }
    ctx.dir.join("out").join(format!("{name}.{ext}"))
}

/// Sets the rule for pauses without rendering: the longest pause kept (none leaves them as
/// recorded), and how much faster what lies beyond it plays (none drops it).
pub fn set_pauses(dir: &Path, max_s: Option<f64>, speed: Option<f64>) -> Result<()> {
    let mut cuts = load(dir)?;
    cuts.pause_max_s = max_s;
    cuts.pause_speed = speed;
    save(dir, &cuts)
}

/// Gives the pause that holds `at` a rule of its own, or with none takes it away.
pub fn set_pause_rule(dir: &Path, gap: [f64; 2], rule: Option<PauseRule>) -> Result<()> {
    let mut cuts = load(dir)?;
    cuts.pause_overrides
        .retain(|o| !(o.at >= gap[0] && o.at < gap[1]));
    cuts.pause_overrides.extend(rule);
    save(dir, &cuts)
}

/// Sets the loudness the render is brought to (LUFS), or with none leaves its level alone.
pub fn set_loudness(dir: &Path, lufs: Option<f64>) -> Result<()> {
    if lufs.is_some_and(|l| !(-40.0..=-5.0).contains(&l)) {
        return Err("loudness is -40 to -5 LUFS".into());
    }
    let mut cuts = load(dir)?;
    cuts.loudness = lufs;
    save(dir, &cuts)
}

/// How loud the project is wanted: as it says itself, else as the export at hand does.
pub(crate) fn wanted(ctx: &Ctx, cuts: &Cuts) -> Option<f64> {
    (cuts.loudness).or(ctx.config.render.asked.loudness)
}

/// [`set_pauses`], then renders `out/` again.
pub fn set_pause(ctx: &mut Ctx, max_s: Option<f64>, speed: Option<f64>) -> Result<PathBuf> {
    set_pauses(&ctx.place, max_s, speed)?;
    rendered(ctx)
}

/// The render as the edit stands (reads the chunks when pauses have a rule).
pub fn plan_for(ctx: &mut Ctx) -> Result<Vec<Seg>> {
    let cuts = load(&ctx.place)?;
    let chunks = if cuts.pause_max_s.is_some() || !cuts.pause_overrides.is_empty() {
        chunks(ctx, false)?.chunks
    } else {
        Vec::new()
    };
    Ok(plan(&cuts, &chunks, duration(ctx)?))
}

/// The file a place's cuts are in: when it was written says when they changed.
// ponytail: a video's own timeline is one file with its cuts, so its voice is made again after a
// change to its clips too; a second file if that is ever slow.
fn file(place: &Path) -> PathBuf {
    match crate::seq::films::own(place) {
        true => place.to_owned(),
        false => place.join(CUTS),
    }
}

/// Whether `out/` is missing or older than the edit.
pub fn out_stale(ctx: &Ctx) -> bool {
    let time = |p: PathBuf| fs::metadata(p).and_then(|m| m.modified()).ok();
    time(out_path(ctx)).is_none_or(|out| {
        [file(&ctx.place), crate::seq::films::file(&ctx.place)]
            .into_iter()
            .filter_map(time)
            .any(|changed| out < changed)
    })
}

/// Held while the project's voice or video is made: the editor and the assistant's commands
/// are programs of their own, and write the same files. Waits for the other to end.
pub fn alone(ctx: &Ctx) -> Result<fs::File> {
    let path = ctx.derived(".making");
    let err = |e: std::io::Error| format!("{}: {e}", path.display());
    fs::create_dir_all(path.parent().expect("has a parent")).map_err(err)?;
    let file = fs::File::create(&path).map_err(err)?;
    loop {
        match file.try_lock() {
            Ok(()) => return Ok(file), // let go of when the file is dropped
            Err(fs::TryLockError::Error(e)) => return Err(err(e)),
            Err(fs::TryLockError::WouldBlock) if ctx.stopping() => {
                return Err(ac_post::tool::STOPPED.into());
            }
            Err(fs::TryLockError::WouldBlock) => {
                std::thread::sleep(std::time::Duration::from_millis(200));
            }
        }
    }
}

/// The edit's sound (and picture) as the timeline and motion graphics build on it: a copy
/// of its own, since the export at [`out_path`] may have the timeline's sounds in it.
pub fn voice(ctx: &mut Ctx) -> Result<PathBuf> {
    let ext = if ctx.master()?.width > 0 {
        "mp4"
    } else {
        "m4a"
    };
    let out = ctx.made(&format!("voice.{ext}"));
    if stale(ctx, &out)? {
        render_to(ctx, &out)?;
        fs::write(out.with_extension("key"), made_of(ctx)?).map_err(|e| e.to_string())?;
    }
    Ok(out)
}

/// What sound a voice file was made of.
fn made_of(ctx: &mut Ctx) -> Result<String> {
    let source = source(ctx)?;
    Ok(crate::seq::slices::stamp(&source))
}

/// Whether the cuts or the sound they are made in changed since `out` was made.
fn stale(ctx: &mut Ctx, out: &Path) -> Result<bool> {
    let time = |p: &Path| fs::metadata(p).and_then(|m| m.modified()).ok();
    let (made, cuts) = (time(out), time(&file(&ctx.place)));
    let of = fs::read_to_string(out.with_extension("key"));
    Ok(made.is_none() || cuts > made || of.is_err() || of.ok() != Some(made_of(ctx)?))
}

/// The edit's sound as recorded, before the loudness is set: what the timeline's sounds
/// are mixed with, so their balance against the voice is the one heard while editing. The
/// loudness is set on the mix.
pub fn voice_raw(ctx: &mut Ctx) -> Result<(PathBuf, Option<f64>)> {
    let cuts = load(&ctx.place)?;
    let Some(loudness) = wanted(ctx, &cuts) else {
        return Ok((voice(ctx)?, None));
    };
    let out = ctx.made("voice-raw.m4a");
    if stale(ctx, &out)? {
        let src = source(ctx)?;
        let keep = plan_for(ctx)?;
        let part = out.with_extension("part.m4a");
        concat(ctx, &src, None, &keep, &part, &muted(&cuts), false)?;
        fs::rename(&part, &out).map_err(|e| format!("{}: {e}", out.display()))?;
        fs::write(out.with_extension("key"), made_of(ctx)?).map_err(|e| e.to_string())?;
    }
    Ok((out, Some(loudness)))
}

/// Renders the source minus every cut and long pause to [`out_path`].
pub fn render(ctx: &mut Ctx) -> Result<PathBuf> {
    let out = out_path(ctx);
    render_to(ctx, &out)?;
    Ok(out)
}

pub(super) fn render_to(ctx: &mut Ctx, out: &Path) -> Result<()> {
    let src = source(ctx)?;
    let keep = plan_for(ctx)?;
    fs::create_dir_all(out.parent().expect("has a parent")).map_err(|e| e.to_string())?;
    // Into a temporary file first: a render that is stopped halfway leaves the last good
    // one in place, not a file no player opens.
    let ext = out.extension().unwrap_or_default().to_string_lossy();
    let part = out.with_extension(format!("part.{ext}"));
    let cuts = load(&ctx.place)?;
    let picture = picture(ctx)?;
    let muted = muted(&cuts);
    // As loud as it is wanted: whole first, so that it is packed once.
    let raw = part.with_extension("raw.mp4"); // an m4a may not hold flac
    let done = match wanted(ctx, &cuts) {
        None => concat(ctx, &src, picture, &keep, &part, &muted, false),
        Some(l) => (ctx.part(0.0, 0.6, |ctx| {
            concat(ctx, &src, picture, &keep, &raw, &muted, true)
        }))
        .and_then(|()| {
            ctx.begin_task("edit", ctx.derived("logs/edit.log"));
            let of = (length(&keep), &["aac", "-b:a", "192k"][..]);
            let r = ctx.part(0.6, 1.0, |ctx| {
                crate::seq::bring(ctx, (&raw, 0.0), l, &part, of)
            });
            ctx.end();
            r.map(drop)
        }),
    };
    let _ = fs::remove_file(&raw);
    if let Err(e) = done {
        let _ = fs::remove_file(&part);
        return Err(e);
    }
    fs::rename(&part, out).map_err(|e| format!("{}: {e}", out.display()))
}

/// The first frame of a picture, held for `len` seconds.
pub(crate) fn still(len: f64) -> String {
    format!(
        "trim=end_frame=1,setpts=0,tpad=stop_mode=clone:stop_duration={len:.3},trim=duration={len:.3}"
    )
}

/// `ranges` of `src` joined, with a short fade at each join, to an AAC file: `muted`
/// stretches of the source silent. With `picture` (the video and its frame rate) the same
/// ranges of it go along. `whole`: nothing of the sound is lost, for what goes on with it.
pub(super) fn concat(
    ctx: &mut Ctx,
    src: &Path,
    picture: Option<(PathBuf, f64)>,
    ranges: &[Seg],
    out: &Path,
    muted: &[[f64; 2]],
    whole: bool,
) -> Result<()> {
    if ranges.is_empty() {
        return Err("nothing left to render".into());
    }
    let n = ranges.len();
    // Where the voice waits nothing is read: silence stands there.
    let heard: Vec<usize> = (0..n).filter(|i| !ranges[*i].waits()).collect();
    // One input split n ways (not n inputs): hundreds of silence cuts stay one decode, and
    // the graph goes in a file, past the Windows command-line limit.
    // ponytail: the sound is switched off and on at the edges, no fade; fade them if a
    // silenced stretch ever clicks.
    let quiet = if muted.is_empty() {
        String::new()
    } else {
        let when: Vec<String> = muted
            .iter()
            .map(|r| format!("between(t,{:.3},{:.3})", r[0], r[1]))
            .collect();
        format!("volume=0:enable='{}',", when.join("+"))
    };
    let mut graph = format!(
        "[0:a]{quiet}{},asplit={}{};\n",
        crate::seq::STEREO,
        heard.len(),
        heard.iter().map(|i| format!("[i{i}]")).collect::<String>()
    );
    for (i, r) in ranges.iter().enumerate() {
        let len = (r.end - r.start) / r.speed;
        if r.waits() {
            graph.push_str(&format!("anullsrc=r=48000:cl=stereo:d={len:.3}[k{i}];\n"));
            continue;
        }
        let fade = FADE_S.min(len / 2.0);
        let tempo = if r.speed == 1.0 {
            String::new()
        } else {
            format!("atempo={:.3},", r.speed)
        };
        graph.push_str(&format!(
            "[i{i}]atrim=start={:.3}:end={:.3},asetpts=PTS-STARTPTS,{tempo}afade=t=in:d={fade:.3},afade=t=out:st={:.3}:d={fade:.3}[k{i}];\n",
            r.start,
            r.end,
            len - fade
        ));
    }
    if let Some((_, fps)) = &picture {
        // ponytail: one decode split n ways, like the sound. If a long stream with very many
        // cuts runs out of memory, render it in batches and join those.
        graph.push_str(&format!(
            "[1:v]split={n}{};\n",
            (0..n).map(|i| format!("[p{i}]")).collect::<String>()
        ));
        for (i, r) in ranges.iter().enumerate() {
            if r.waits() {
                graph.push_str(&format!(
                    "[p{i}]trim=start={:.3}:end={:.3},{}[v{i}];\n",
                    r.start,
                    r.start + 3.0 / fps,
                    still((r.end - r.start) / r.speed)
                ));
                continue;
            }
            graph.push_str(&format!(
                "[p{i}]trim=start={:.3}:end={:.3},setpts=(PTS-STARTPTS)/{:.3}[v{i}];\n",
                r.start, r.end, r.speed
            ));
        }
        graph.push_str(&format!(
            "{}concat=n={n}:v=1:a=1[cv][ca];\n[cv]fps={fps:.3}[video];\n[ca]anull[out]\n",
            (0..n).map(|i| format!("[v{i}][k{i}]")).collect::<String>()
        ));
    } else {
        graph.push_str(&format!(
            "{}concat=n={n}:v=0:a=1[out]\n",
            (0..n).map(|i| format!("[k{i}]")).collect::<String>()
        ));
    }
    let filter = ctx.derived("edit.filter");
    fs::write(&filter, graph).map_err(|e| format!("{}: {e}", filter.display()))?;
    ctx.begin_task("edit", ctx.derived("logs/edit.log"));
    let total = length(ranges);
    let mut args: Vec<OsString> = vec!["-i".into(), src.into()];
    if let Some((video, _)) = &picture {
        args.extend(["-i".into(), video.into()]);
    }
    args.extend(["-/filter_complex".into(), filter.into()]);
    if picture.is_some() {
        args.extend(["-map".into(), "[video]".into()]);
        args.extend(crate::video_codec(ctx).into_iter().map(OsString::from));
    }
    args.extend(["-map", "[out]", "-movflags", "+faststart", "-c:a"].map(OsString::from));
    let codec: &[&str] = match whole {
        true => &["flac", "-strict", "-2"],
        false => &["aac", "-b:a", "192k"],
    };
    args.extend(codec.iter().map(OsString::from));
    args.push(out.into());
    let r = tool::ffmpeg(ctx, args, total).map(drop);
    ctx.end();
    r
}
