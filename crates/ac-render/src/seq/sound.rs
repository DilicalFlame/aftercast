//! The sounds of the timeline mixed under the voice.

use super::*;

/// Its speed and its pitch, `dur` seconds of it. What stretches it keeps some back at the
/// end, so it is given more than it is asked for.
fn paced_sound(c: &Clip, rate: f64, dur: f64) -> String {
    let mut pitch = 2_f64.powf(c.pitch.clamp(-24.0, 24.0) / 12.0);
    let mut out = String::new();
    let mut tempo = rate;
    if c.tape && rate != 1.0 {
        let hertz = (48000.0 * rate).round();
        out = format!(",asetrate={hertz},aresample=48000");
        tempo = 1.0;
    }
    if (tempo - 1.0).abs() < 1e-4 {
        tempo = 1.0;
    }
    if (pitch - 1.0).abs() < 1e-4 {
        pitch = 1.0;
    }
    if (tempo, pitch) != (1.0, 1.0) {
        let _ = write!(
            out,
            ",apad=pad_dur=1,rubberband=tempo={tempo:.5}:pitch={pitch:.5}:window=short,atrim=duration={dur:.3}"
        );
    }
    out
}

/// How long two sounds cross, and the curve they do it in.
pub(super) type Crossing = Option<(f64, &'static str)>;

/// Where a sound crosses the one before it on its track, and the one after it: they overlap,
/// and neither lies whole within the other.
pub(super) fn crossings(clips: &[Clip], i: usize, plan: &[Seg]) -> (Crossing, Crossing) {
    let of = |c: &Clip| (edit_at(plan, c.start), edit_at(plan, c.end));
    let (c, (a, b)) = (&clips[i], of(&clips[i]));
    let (mut into, mut out) = (None, None);
    for (j, o) in clips.iter().enumerate() {
        if j == i || o.track != c.track {
            continue;
        }
        let (x, y) = of(o);
        if x < a && y > a + 0.005 && y < b {
            into = c.cross.curve().map(|k| (y - a, k));
        } else if a < x && b > x + 0.005 && b < y {
            out = o.cross.curve().map(|k| (b - x, k));
        }
    }
    (into, out)
}

/// The graph that mixes the sounds under the voice (input `from`), to `[aout]`.
pub(super) fn sound(
    g: &mut String,
    seq: &Sequence,
    plan: &[Seg],
    length: f64,
    media: &[Option<(Media, Fit, Move)>],
    from: &str,
    loudness: Option<f64>,
) {
    // Sounds: each delayed to its place; the ducked ones together, pressed down by the voice.
    let mut plain = Vec::new();
    let mut ducked = Vec::new();
    for t in seq
        .tracks
        .iter()
        .filter(|t| t.kind == TrackKind::Audio && !t.off)
    {
        for (i, c) in seq
            .clips
            .iter()
            .enumerate()
            .filter(|(_, c)| c.track == t.id)
        {
            let Some((m, _, _)) = &media[i] else { continue };
            let (a, b) = (edit_at(plan, c.start), edit_at(plan, c.end).min(length));
            let dur = b - a;
            if dur < 0.02 {
                continue;
            }
            let (into, out) = crossings(&seq.clips, i, plan);
            let side = |own: f64, least: f64, over: Option<(f64, &str)>| match over {
                Some((len, curve)) => (len.min(dur), format!(":curve={curve}")),
                None => (own.max(least).min(dur / 2.0), String::new()),
            };
            let (fi, ci) = side(c.fade_in, 0.01, into);
            let (fo, co) = side(c.fade_out, 0.02, out);
            let ms = (a * 1000.0).round();
            let pan = if c.pan.abs() > 0.01 {
                format!(",stereotools=balance_out={:.3}", c.pan.clamp(-1.0, 1.0))
            } else {
                String::new()
            };
            let rate = c.rate() * m.read.pace;
            let label = format!("s{}", plain.len() + ducked.len());
            let _ = writeln!(
                g,
                "amovie={}{}{},atrim=start={:.3}:duration={:.3},asetpts=PTS-STARTPTS,aresample=48000,aformat=channel_layouts=stereo{},volume={:.3}{pan},afade=t=in:d={fi:.3}{ci},afade=t=out:st={:.3}:d={fo:.3}{co},adelay={ms}:all=1[{label}];",
                quoted(&m.path),
                if c.repeat { ":loop=0" } else { "" },
                (m.read.sound).map_or(String::new(), |n| format!(":s=a\\\\:{n}")),
                m.from,
                dur * rate,
                paced_sound(c, rate, dur),
                (c.gain * t.gain).max(0.0),
                dur - fo,
            );
            if c.duck {
                ducked.push(label)
            } else {
                plain.push(label)
            }
        }
    }
    // The voice at its level; the ducking still hears it as it is. Silent after it ends,
    // to the video's end.
    let level = format!(
        "volume={:.3},apad=whole_dur={length:.3}",
        seq.voice.max(0.0)
    );
    let voice = if ducked.is_empty() {
        format!("[{from}]aresample=48000,aformat=channel_layouts=stereo,{level}[voice];")
    } else {
        format!(
            "[{from}]aresample=48000,aformat=channel_layouts=stereo,asplit=2[v0][key0];\n[key0]apad=whole_dur={length:.3}[key];\n[v0]{level}[voice];"
        )
    };
    let _ = writeln!(g, "{voice}");
    let mut mix = vec!["[voice]".to_owned()];
    if !ducked.is_empty() {
        let ins: String = ducked.iter().map(|l| format!("[{l}]")).collect();
        let _ = writeln!(
            g,
            "{ins}amix=inputs={}:normalize=0[bed];\n[bed][key]sidechaincompress=threshold=0.015:ratio=6:attack=40:release=500:mix=0.6[ducked];",
            ducked.len()
        );
        mix.push("[ducked]".into());
    }
    mix.extend(plain.iter().map(|l| format!("[{l}]")));
    let level = loudness.map_or("alimiter=limit=0.95:level=0".to_owned(), |l| {
        format!("loudnorm=I={l:.1}:TP=-1.5:LRA=11,aresample=48000")
    });
    let _ = write!(
        g,
        "{}amix=inputs={}:normalize=0:duration=first,{level}[aout]",
        mix.concat(),
        mix.len()
    );
}

/// Whether [`mix`] has anything to put into the edit's sound.
pub fn mixes(ctx: &Ctx) -> bool {
    load(&ctx.place)
        .map(|s| s.sounded())
        .is_ok_and(|seq| seq.voice != 1.0 || on(&seq).any(|(_, k)| k == TrackKind::Audio))
}

/// Puts the timeline's sounds and the voice's level into `file`, which plays `plan` of the
/// recording. Its picture, if it has one, is copied.
pub fn mix(
    ctx: &mut Ctx,
    file: &Path,
    plan: &[Seg],
    voice: Option<(PathBuf, Option<f64>)>,
    resolve: &dyn Fn(&Clip) -> Option<Media>,
) -> Result<Vec<String>> {
    let mut seq = load(&ctx.place)?.sounded();
    let audio: Vec<String> = on(&seq)
        .filter(|(_, k)| *k == TrackKind::Audio)
        .map(|(c, _)| c.id.clone())
        .collect();
    seq.clips.retain(|c| audio.contains(&c.id));
    if seq.voice == 1.0 && seq.clips.is_empty() {
        return Ok(Vec::new());
    }
    let (media, missing) = prepare(ctx, &seq, seq.size[0], resolve)?;
    let length = edit::length(plan);
    let mut graph = String::new();
    let (from, loudness) = match &voice {
        Some((_, l)) => ("1:a", *l),
        None => ("0:a", None),
    };
    sound(&mut graph, &seq, plan, length, &media, from, loudness);
    // Beside the video it is for: several export at once.
    let filter = file.with_extension("filter");
    fs::create_dir_all(filter.parent().expect("has a parent")).map_err(|e| e.to_string())?;
    fs::write(&filter, graph).map_err(|e| e.to_string())?;
    let part = beside(file);
    let mut args: Vec<OsString> = vec!["-i".into(), file.into()];
    if let Some((v, _)) = &voice {
        args.extend(["-i".into(), v.into()]);
    }
    let rest: [OsString; 17] = [
        "-/filter_complex".into(),
        filter.into(),
        "-map".into(),
        "0:v?".into(),
        "-map".into(),
        "[aout]".into(),
        "-c:v".into(),
        "copy".into(),
        "-c:a".into(),
        "aac".into(),
        "-b:a".into(),
        "192k".into(),
        "-t".into(),
        format!("{length:.3}").into(),
        "-movflags".into(),
        "+faststart".into(),
        part.clone().into(),
    ];
    args.extend(rest);
    ctx.begin_task("export", ctx.derived("logs/seq.log"));
    let r = tool::ffmpeg(ctx, args, length);
    ctx.end();
    finish(r.map(drop), &part, file)?;
    Ok(missing)
}

/// The voice (the sound of `voice`) with the timeline's sounds under it, to `out`.
pub(super) fn mixed(
    ctx: &mut Ctx,
    (seq, plan, length): (&Sequence, &[Seg], f64),
    media: &[Option<(Media, Fit, Move)>],
    voice: &Path,
    loudness: Option<f64>,
    bitrate: &str,
    out: &Path,
) -> Result<()> {
    let mut graph = String::new();
    sound(&mut graph, seq, plan, length, media, "0:a", loudness);
    // Mixed already, of the same sounds: a short exported after the whole video.
    let plays: Vec<String> = media.iter().flatten().map(|m| stamp(&m.0.path)).collect();
    let key = hash(&format!("{graph} {bitrate} {} {plays:?}", stamp(voice)));
    let known = out.with_extension("key");
    if out.exists() && fs::read_to_string(&known).is_ok_and(|k| k == key) {
        return Ok(());
    }
    let _ = fs::remove_file(&known);
    let filter = out.with_extension("filter");
    fs::write(&filter, graph).map_err(|e| e.to_string())?;
    let args: Vec<OsString> = vec![
        "-i".into(),
        voice.into(),
        "-/filter_complex".into(),
        filter.into(),
        "-map".into(),
        "[aout]".into(),
        "-c:a".into(),
        "aac".into(),
        "-b:a".into(),
        bitrate.into(),
        "-t".into(),
        format!("{length:.3}").into(),
        out.into(),
    ];
    tool::ffmpeg(ctx, args, length)?;
    fs::write(&known, key).map_err(|e| e.to_string())
}

/// The picture of `video` and the sound of `audio` in one file, neither encoded again.
pub(super) fn mux(
    ctx: &mut Ctx,
    video: &Path,
    audio: &Path,
    length: f64,
    out: &Path,
) -> Result<()> {
    let part = beside(out);
    let args: Vec<OsString> = vec![
        "-i".into(),
        video.into(),
        "-i".into(),
        audio.into(),
        "-map".into(),
        "0:v".into(),
        "-map".into(),
        "1:a".into(),
        "-c".into(),
        "copy".into(),
        "-t".into(),
        format!("{length:.3}").into(),
        "-movflags".into(),
        "+faststart".into(),
        part.clone().into(),
    ];
    let r = tool::ffmpeg(ctx, args, length);
    finish(r.map(drop), &part, out)
}
