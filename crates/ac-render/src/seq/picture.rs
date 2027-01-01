//! The filters of the picture: the scenes, and what lies over them.

use super::*;

/// The frame a second of the edit falls on.
pub(super) fn frame_of(t: f64, fps: f64) -> u64 {
    (t * fps).round().max(0.0) as u64
}

/// The scenes track as one silent video of the edit's length, in `dir`: a file a shot,
/// each starting with the transition into it and carrying its overlays, joined without
/// encoding again. A file that did not change is not made again. Returns the video, and
/// each file's name with its seconds of the edit.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(super) fn scenes(
    ctx: &mut Ctx,
    (seq, plan, length): (&Sequence, &[Seg], f64),
    shots: &[Shot],
    media: &[Option<(Media, Fit, Move)>],
    // The recording's picture and how long it is: past that a gap is black.
    base: Option<(&Path, f64)>,
    look: &Look,
    dir: &Path,
    // Only the files showing in these stretches of the edit, and they are not joined.
    only: Option<&[(f64, f64)]>,
) -> Result<(PathBuf, Vec<(String, f64, f64)>)> {
    let under = |s: &Shot| base.filter(|b| s.from < b.1 - 0.05).map(|b| b.0);
    fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let fps = look.fps;
    let mut list = String::new();
    let mut made = Vec::new();
    // A long shot is made in pieces, so a change in it encodes only the pieces it touches.
    // A gif plays from its start, so it stays whole.
    let step = frame_of(PART_S, fps).max(1);
    let mut pieces = Vec::new();
    for (k, shot) in shots.iter().enumerate() {
        let gif = matches!(shot.what, What::Clip(i) if media[i].as_ref().is_some_and(|m| m.0.kind == MediaKind::Gif));
        let (first, end) = (frame_of(shot.from, fps), frame_of(shot.to, fps));
        let mut at = first;
        while at < end {
            let mut next = if gif { end } else { (at + step).min(end) };
            if end - next < step / 4 {
                next = end; // no sliver at the end
            }
            pieces.push((k, at - first, next - at));
            at = next;
        }
    }
    if let Some(only) = only {
        pieces.retain(|&(k, skip, frames)| {
            let a = (frame_of(shots[k].from, fps) + skip) as f64 / fps;
            let b = a + frames as f64 / fps;
            only.iter().any(|&(x, y)| a < y && b > x)
        });
    }
    let codec = look.codec(ctx);
    // The files still to make.
    let mut jobs: Vec<(Vec<OsString>, PathBuf)> = Vec::new();
    for &(k, skip, frames) in &pieces {
        let shot = &shots[k];
        let len = frames as f64 / fps;
        let w0 = skip as f64 / fps;
        let from = frame_of(shot.from, fps) as f64 / fps + w0;
        // A shot is on screen from its start until the transition out of it is over.
        let tail = shots
            .get(k + 1)
            .and_then(|s| s.into)
            .map_or(0.0, |(_, d)| d);
        let span = shot.to - shot.from + tail;
        let mine = |s: &Shot| match s.what {
            What::Clip(i) => media[i].as_ref(),
            What::Gap => None,
        };
        let clip = |s: &Shot| match s.what {
            What::Clip(i) => Some(&seq.clips[i]),
            What::Gap => None,
        };
        let mut parts = vec![part(
            clip(shot),
            shot,
            mine(shot),
            under(shot),
            w0,
            len,
            span,
            look,
            0,
        )];
        let mut graph = parts[0].chain.clone();
        let into = shot.into.filter(|_| skip == 0);
        if let (Some((x, d)), Some(prev)) = (into, k.checked_sub(1).map(|j| &shots[j])) {
            let pspan = prev.to - prev.from + d;
            parts.push(part(
                clip(prev),
                prev,
                mine(prev),
                under(prev),
                prev.to - prev.from,
                d,
                pspan,
                look,
                1,
            ));
            let (x, blur) = whip_blur(x, d).unwrap_or((x.to_owned(), String::new()));
            let _ = write!(
                graph,
                ";{};[p1][p0]xfade=transition={x}:duration={d:.4}:offset=0{blur}[p0x]",
                parts[1].chain
            );
        }
        let last = if into.is_some() && k > 0 {
            "[p0x]"
        } else {
            "[p0]"
        };
        let (last, over) = overlays(
            &mut graph,
            &last[1..last.len() - 1],
            (from, from + len),
            seq,
            plan,
            length,
            media,
            look,
        );
        // Every file in one format: they are joined as they are, and a reader that meets
        // another range or colour part way through starts its filters over, times and all.
        let _ = write!(graph, ";[{last}]{ONE_FORMAT}[out]");
        let last = "[out]".to_owned();
        let key = format!(
            "{w}x{h}@{fps} {frames} {codec:?} {graph} {over} {}",
            parts
                .iter()
                .map(|p| p.stamp.as_str())
                .collect::<Vec<_>>()
                .join(" | "),
            w = look.w,
            h = look.h
        );
        let name = format!("{}.mp4", hash(&key));
        let file = dir.join(&name);
        if !file.exists() && !jobs.iter().any(|j| j.1 == file) {
            let mut args: Vec<OsString> = Vec::new();
            for p in &parts {
                args.extend(p.args.iter().map(OsString::from));
            }
            args.extend([
                "-filter_complex".into(),
                graph.into(),
                "-map".into(),
                last.into(),
            ]);
            args.extend(codec.iter().map(OsString::from));
            args.extend([
                "-g".into(),
                fps.round().to_string().into(),
                "-r".into(),
                fps.to_string().into(),
                "-frames:v".into(),
                frames.to_string().into(),
                "-an".into(),
            ]);
            jobs.push((args, file));
        }
        let _ = writeln!(list, "file '{name}'");
        made.push((name, from, from + len));
    }
    tool::ffmpeg_many(ctx, jobs, SCENES_AT_ONCE)?;
    let out = dir.join("scenes.mp4");
    if only.is_some() {
        return Ok((out, made));
    }
    // Shots no longer on the timeline leave the cache.
    for e in fs::read_dir(dir).into_iter().flatten().flatten() {
        let n = e.file_name().to_string_lossy().into_owned();
        if n.ends_with(".mp4") && n != "scenes.mp4" && !made.iter().any(|m| m.0 == n) {
            let _ = fs::remove_file(e.path());
        }
    }
    fs::write(dir.join("list.txt"), list).map_err(|e| e.to_string())?;
    tool::ffmpeg_in(
        ctx,
        Some(dir),
        [
            "-f",
            "concat",
            "-safe",
            "0",
            "-i",
            "list.txt",
            "-c",
            "copy",
            "scenes.mp4",
        ],
        0.0,
    )?;
    Ok((out, made))
}

/// Lays the overlays showing between `from` and `to` (seconds of the edit) over the video
/// labelled `under`, which starts at `from`. Returns the label of the result, and what the
/// overlays' files are, for the cache.
#[allow(clippy::too_many_arguments)]
pub(super) fn overlays(
    g: &mut String,
    under: &str,
    (from, to): (f64, f64),
    seq: &Sequence,
    plan: &[Seg],
    length: f64,
    media: &[Option<(Media, Fit, Move)>],
    look: &Look,
) -> (String, String) {
    let (w, h, fps) = (look.w, look.h, look.fps);
    let mut v = under.to_owned();
    let mut stamps = String::new();
    let video: Vec<&Track> = seq
        .tracks
        .iter()
        .filter(|t| t.kind == TrackKind::Video && !t.off)
        .collect();
    // Bottom up: what lies in front on the scenes track (the video track nearest the bottom
    // of the list), then the tracks above it, each lane over the one under it.
    let mut n = 0;
    for (up, track) in video.iter().rev().enumerate() {
        let mut here = lanes(seq, &track.id, plan, length);
        here.sort_by_key(|&(_, lane)| lane);
        for (i, lane) in here {
            if up == 0 && lane == 0 {
                continue; // a scene: it is the picture underneath
            }
            let c = &seq.clips[i];
            let Some((m, _, motion)) = &media[i] else {
                continue;
            };
            let (a, b) = (edit_at(plan, c.start), edit_at(plan, c.end).min(length));
            let dur = b - a;
            if dur < 1.0 / fps || a >= to || b <= from {
                continue;
            }
            stamps.push_str(&stamp(&m.path));
            let a = a - from; // on this stretch's own clock
            let src = match m.kind {
                MediaKind::Image => format!(
                    "movie={},{}loop=loop=-1:size=1,settb=1/{fps},setpts=N/{fps}/TB",
                    quoted(&m.path),
                    m.read.filters()
                ),
                // An animated PNG cannot be sought back, as `movie`'s loop does: its
                // frames are held and played round.
                MediaKind::Gif if m.path.extension().is_some_and(|x| x == "apng") => format!(
                    "movie={},loop=loop=-1:size=32767,setpts=N/FRAME_RATE/TB,fps={fps}",
                    quoted(&m.path)
                ),
                MediaKind::Gif => format!("movie={}:loop=0,fps={fps}", quoted(&m.path)),
                // It is sought to a whole picture before that second, and what is too early
                // is left out.
                _ => format!(
                    "movie={}:seek_point={:.3},trim=start={:.4},setpts=PTS-STARTPTS,{}{}fps={fps}",
                    quoted(&m.path),
                    m.from,
                    m.from,
                    m.read.filters(),
                    paced(c.rate() * m.read.pace),
                ),
            };
            // A scene in front of another fills the frame, as it would underneath.
            let whole = [0.0, 0.0, 1.0, if up == 0 { 1.0 } else { 0.0 }];
            let [px, py, pw, ph] = match c.place {
                Some(p) if up > 0 || p[3] > 0.0 => p,
                Some(p) => [p[0], p[1], p[2], p[2]],
                None if up == 0 => whole,
                None => [0.0, 0.0, 1.0, 1.0],
            };
            let bw = even(pw, w);
            // A turned or tilted one needs its height to stay centred: without one, the
            // frame's shape.
            let spun = c.rotate != 0.0 || c.tilt != [0.0; 2];
            let ph = if spun && ph <= 0.0 { pw } else { ph };
            let bh = even(ph, h);
            let size = if ph > 0.0 {
                format!("scale={bw}:{bh}:force_original_aspect_ratio=increase,crop={bw}:{bh}")
            } else {
                format!("scale={bw}:-2")
            };
            // An animation fades as it moves.
            let soft = |own: f64, anim: &Option<String>| match anim {
                Some(_) => own.max(ANIM_S * 0.7),
                None => own,
            };
            let fi = soft(c.fade_in, &c.anim_in).min(dur / 2.0);
            let fo = soft(c.fade_out, &c.anim_out).min(dur / 2.0);
            let mut fades = String::new();
            let mut keys = c.keys.clone();
            keys.sort_by(|p, q| p.at.total_cmp(&q.at));
            let (mut x, mut y) = (
                format!("{}", (px * f64::from(w)).round()),
                format!("{}", (py * f64::from(h)).round()),
            );
            if !keys.is_empty() {
                let along = |f: &dyn Fn(&Key) -> f64| -> Vec<(f64, f64)> {
                    keys.iter().map(|k| (a + k.at, f(k))).collect()
                };
                x = format!(
                    "'{}'",
                    eased(&along(&|k| (k.x * f64::from(w)).round()), "t")
                );
                y = format!(
                    "'{}'",
                    eased(&along(&|k| (k.y * f64::from(h)).round()), "t")
                );
            }
            let grade = c.grade.filters(w);
            let turn = tilted(c.tilt, (bw, bh)) + &turned(c.rotate);
            let cut = cut_and_flip(c);
            let (dx, dy, zoom) = animated(c, (a - from, b - from), (f64::from(w), f64::from(h)));
            // Turned or zoomed, its picture is another size than its box: kept on its middle.
            let resized = spun || zoom.is_some();
            let bare = |e: &str| e.trim_matches('\'').to_owned();
            if resized || !dx.is_empty() || !dy.is_empty() {
                let (mid_x, mid_y) = if resized {
                    (format!("-(w-{bw})/2"), format!("-(h-{bh})/2"))
                } else {
                    (String::new(), String::new())
                };
                x = format!("'{}{dx}{mid_x}'", bare(&x));
                y = format!("'{}{dy}{mid_y}'", bare(&y));
            }
            let grow = zoom.map_or_else(String::new, |k| {
                format!(
                    ",scale=w='max(2,trunc(iw*{k}/2)*2)':h='max(2,trunc(ih*{k}/2)*2)':eval=frame"
                )
            });
            // Its move needs a box of a known shape.
            let mv = if ph > 0.0 {
                moving(*motion, 0.0, dur, fps, bw, bh)
            } else {
                String::new()
            };
            // ponytail: geq for changing opacity is slow on a big overlay; a lut by time if it shows.
            if keys.iter().any(|k| (k.opacity - c.opacity).abs() > 0.001) {
                let o: Vec<(f64, f64)> = keys
                    .iter()
                    .map(|k| (k.at, k.opacity.clamp(0.0, 1.0)))
                    .collect();
                let _ = write!(
                    fades,
                    ",geq=lum='lum(X,Y)':cb='cb(X,Y)':cr='cr(X,Y)':a='alpha(X,Y)*({})'",
                    eased(&o, "T")
                );
            } else if c.opacity < 1.0 {
                let _ = write!(fades, ",colorchannelmixer=aa={:.3}", c.opacity.max(0.0));
            }
            if fi > 0.0 {
                let _ = write!(fades, ",fade=t=in:st=0:d={fi:.3}:alpha=1");
            }
            if fo > 0.0 {
                let _ = write!(fades, ",fade=t=out:st={:.3}:d={fo:.3}:alpha=1", dur - fo);
            }
            let _ = write!(
                g,
                ";{src},tpad=stop_mode=clone:stop_duration={dur:.3},trim=duration={dur:.3}{cut},{size}{mv},format=yuva420p{grade}{fades}{turn}{grow},setpts=PTS+({a:.4})/TB[o{n}];[{v}][o{n}]overlay=x={x}:y={y}:eof_action=pass[v{n}]",
            );
            v = format!("v{n}");
            n += 1;
        }
    }
    (v, stamps)
}

/// A title's picture: its words drawn once, white on a clear frame as wide as the timeline.
pub(super) fn title(ctx: &mut Ctx, text: &str, w: u32) -> Result<PathBuf> {
    let font = ctx.config.overlay.font_sans.clone();
    let out = ctx.derived(&format!(
        "seq/titles/{}.png",
        hash(&format!("{text}\n{font}\n{w}"))
    ));
    if out.exists() {
        return Ok(out);
    }
    fs::create_dir_all(out.parent().expect("has a parent")).map_err(|e| e.to_string())?;
    let face = font_file(&font).map_or_else(
        || format!("font='{font}'"),
        |f| format!("fontfile={}", quoted(&f)),
    );
    let size = w / 18;
    let step = size * 3 / 2;
    let lines: Vec<&str> = text.trim().lines().map(str::trim).collect();
    let h = (step * lines.len() as u32 + size / 2).div_ceil(2) * 2;
    // Each line drawn alone, so each is centred and no line break is drawn as a glyph.
    let mut draw = Vec::new();
    for (i, line) in lines.iter().enumerate() {
        let words = out.with_extension(format!("{i}.txt"));
        fs::write(&words, line).map_err(|e| e.to_string())?;
        draw.push(format!(
            "drawtext=textfile={}:{face}:fontsize={size}:fontcolor=white:x=(w-tw)/2:y={}:shadowcolor=black@0.55:shadowx=2:shadowy=3",
            quoted(&words),
            size / 4 + step * i as u32
        ));
    }
    let draw = draw.join(",");
    let args: Vec<OsString> = [
        "-f".into(),
        "lavfi".into(),
        "-i".into(),
        format!("color=c=black@0.0:s={w}x{h},format=rgba"),
        "-vf".into(),
        draw,
        "-frames:v".into(),
        "1".into(),
    ]
    .into_iter()
    .map(OsString::from)
    .chain([out.clone().into()])
    .collect();
    tool::ffmpeg(ctx, args, 0.0)?;
    Ok(out)
}

/// A bold face of `name` among the installed fonts, else a bold one Windows has: ffmpeg
/// builds without fontconfig cannot find a font by name (and some crash trying).
pub(super) fn font_file(name: &str) -> Option<PathBuf> {
    let want = name.replace(' ', "").to_lowercase();
    let dirs = [
        std::env::var_os("LOCALAPPDATA").map(|d| PathBuf::from(d).join("Microsoft/Windows/Fonts")),
        std::env::var_os("WINDIR").map(|d| PathBuf::from(d).join("Fonts")),
    ];
    let files: Vec<PathBuf> = dirs
        .into_iter()
        .flatten()
        .filter_map(|d| fs::read_dir(d).ok())
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("ttf") || e.eq_ignore_ascii_case("otf"))
        })
        .collect();
    let named = |p: &&PathBuf, part: &str| {
        let n = p
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .to_lowercase();
        n.starts_with(part)
    };
    let bold = |p: &&PathBuf| p.to_string_lossy().to_lowercase().contains("bold");
    files
        .iter()
        .filter(|p| named(p, &want))
        .max_by_key(|p| (bold(p), std::cmp::Reverse(p.as_os_str().len())))
        .or_else(|| {
            files
                .iter()
                .find(|p| named(p, "segoeuib") || named(p, "arialbd"))
        })
        .cloned()
}
