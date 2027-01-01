//! The sounds of the timeline mixed under the voice.

use super::*;

mod chain;
mod loud;
pub(crate) use chain::STEREO;
pub use chain::{BANDS, Even, STEPS, Step, factor, step, tone};
pub(crate) use loud::bring;
pub use loud::{Loud, hear, measured, one_side};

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

/// The graph that mixes the sounds under the voice (input `from`), to `[aout]`. `measured`: it
/// is brought to its loudness after this, so it is left [`loud::ROOM`] and not limited.
pub(super) fn sound(
    g: &mut String,
    seq: &Sequence,
    plan: &[Seg],
    length: f64,
    media: &[Option<(Media, Fit, Move)>],
    from: &str,
    measured: bool,
) {
    // Each sound is delayed to its place. Those of a track together, the ducked ones of it
    // pressed down by the voice, go through the track's own chain.
    let mut n = 0;
    let mut tracks: Vec<(&Track, Vec<String>, Vec<String>)> = Vec::new();
    let audio = |t: &&Track| t.kind == TrackKind::Audio && !t.off;
    for t in seq.tracks.iter().filter(audio) {
        let (mut plain, mut ducked) = (Vec::new(), Vec::new());
        let clips = seq.clips.iter().enumerate();
        for (i, c) in clips.filter(|(_, c)| c.track == t.id) {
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
            let rate = c.rate() * m.read.pace;
            let label = format!("s{n}");
            n += 1;
            let _ = writeln!(
                g,
                "amovie={}{}{},atrim=start={:.3}:duration={:.3},asetpts=PTS-STARTPTS,aresample=48000,{STEREO}{}{}{},volume={:.3},afade=t=in:d={fi:.3}{ci},afade=t=out:st={:.3}:d={fo:.3}{co},adelay={ms}:all=1[{label}];",
                quoted(&m.path),
                if c.repeat { ":loop=0" } else { "" },
                (m.read.sound).map_or(String::new(), |n| format!(":s=a\\\\:{n}")),
                m.from,
                dur * rate,
                paced_sound(c, rate, dur),
                chain::filters(&c.chain),
                chain::placed(c.pan),
                c.gain.max(0.0),
                dur - fo,
            );
            if c.duck {
                ducked.push(label)
            } else {
                plain.push(label)
            }
        }
        if !plain.is_empty() || !ducked.is_empty() {
            tracks.push((t, plain, ducked));
        }
    }
    let pressed = tracks.iter().filter(|t| !t.2.is_empty()).count();
    // The voice at its level; the ducking still hears it as it is. Silent after it ends,
    // to the video's end.
    let own = format!(
        "{}{}{}",
        chain::filters(&seq.voice_chain),
        chain::placed(seq.voice_pan),
        format_args!(
            ",volume={:.3},apad=whole_dur={length:.3}",
            if seq.voice_off {
                0.0
            } else {
                seq.voice.max(0.0)
            }
        ),
    );
    let whole = format!("[{from}]aresample=48000,{STEREO}");
    if pressed == 0 {
        let _ = writeln!(g, "{whole}{own}[voice];");
    } else {
        let keys: String = (0..pressed).map(|k| format!("[key{k}]")).collect();
        let _ = writeln!(
            g,
            "{whole},asplit=2[v0][k0];\n[k0]apad=whole_dur={length:.3},asplit={pressed}{keys};\n[v0]anull{own}[voice];"
        );
    }
    let mut mix = vec!["[voice]".to_owned()];
    let mut key = 0;
    let all = |of: &[String]| of.iter().map(|l| format!("[{l}]")).collect::<String>();
    for (i, (t, plain, ducked)) in tracks.iter().enumerate() {
        let mut ins = all(plain);
        let mut count = plain.len();
        if !ducked.is_empty() {
            let _ = writeln!(
                g,
                "{}amix=inputs={}:normalize=0[bed{i}];\n[bed{i}][key{key}]{DUCK}[down{i}];",
                all(ducked),
                ducked.len()
            );
            key += 1;
            count += 1;
            let _ = write!(ins, "[down{i}]");
        }
        let _ = writeln!(
            g,
            "{ins}amix=inputs={count}:normalize=0{}{},volume={:.3}[t{i}];",
            chain::filters(&t.chain),
            chain::placed(t.pan),
            t.gain.max(0.0),
        );
        mix.push(format!("[t{i}]"));
    }
    let end = match measured {
        true => format!("volume={:.5}", chain::factor(-loud::ROOM)),
        false => "alimiter=limit=0.95:level=0".to_owned(),
    };
    let _ = write!(
        g,
        "{}amix=inputs={}:normalize=0:duration=first{},volume={:.3},{end}[aout]",
        mix.concat(),
        mix.len(),
        chain::filters(&seq.whole.chain),
        seq.whole.gain.max(0.0),
    );
}

/// How the voice presses down what goes down when you speak. The page has the same numbers
/// (`DUCK` in `app/src/editor/audio/even.js`).
const DUCK: &str = "sidechaincompress=threshold=0.015:ratio=6:attack=40:release=500:mix=0.6";

/// Whether [`mix`] has anything to put into the edit's sound.
pub fn mixes(ctx: &Ctx) -> bool {
    load(&ctx.place)
        .map(|s| s.sounded())
        .is_ok_and(|seq| !seq.untouched() || on(&seq).any(|(_, k)| k == TrackKind::Audio))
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
    if seq.untouched() && seq.clips.is_empty() {
        return Ok(Vec::new());
    }
    let (media, missing) = prepare(ctx, &seq, seq.size[0], resolve)?;
    let length = edit::length(plan);
    // Beside the video it is for: several export at once.
    let audio = file.with_extension("mix.m4a");
    let (from, loudness) = match &voice {
        Some((v, l)) => (v.as_path(), *l),
        None => (file, None),
    };
    ctx.begin_task("export", ctx.derived("logs/seq.log"));
    let of = (&seq, plan, length);
    let r = (ctx.part(0.0, 0.9, |ctx| {
        mixed(ctx, of, &media, from, loudness, "192k", &audio)
    }))
    .and_then(|()| ctx.part(0.9, 1.0, |ctx| mux(ctx, file, &audio, length, file)));
    ctx.end();
    for gone in ["m4a", "key", "filter"] {
        let _ = fs::remove_file(audio.with_extension(gone));
    }
    r?;
    Ok(missing)
}

/// The voice (the sound of `voice`) with the timeline's sounds under it, to `out`, as loud as
/// it is wanted.
pub(super) fn mixed(
    ctx: &mut Ctx,
    of: (&Sequence, &[Seg], f64),
    media: &[Option<(Media, Fit, Move)>],
    voice: &Path,
    loudness: Option<f64>,
    bitrate: &str,
    out: &Path,
) -> Result<()> {
    let mut graph = String::new();
    sound(
        &mut graph,
        of.0,
        of.1,
        of.2,
        media,
        "0:a",
        loudness.is_some(),
    );
    // Mixed already, of the same sounds: a short exported after the whole video.
    let plays: Vec<String> = media.iter().flatten().map(|m| stamp(&m.0.path)).collect();
    let key = hash(&format!(
        "{graph} {bitrate} {loudness:?} {} {plays:?}",
        stamp(voice)
    ));
    let known = out.with_extension("key");
    if out.exists() && fs::read_to_string(&known).is_ok_and(|k| k == key) {
        return Ok(());
    }
    let _ = fs::remove_file(&known);
    match loudness {
        None => blend(ctx, of, media, voice, false, &["aac", "-b:a", bitrate], out)?,
        Some(target) => {
            let raw = out.with_extension("flac");
            let made = (ctx.part(0.0, 0.4, |ctx| {
                blend(ctx, of, media, voice, true, &[], &raw)
            }))
            .and_then(|()| {
                ctx.part(0.4, 1.0, |ctx| {
                    loud::bring(ctx, (&raw, loud::ROOM), target, out, (of.2, bitrate))
                })
            });
            let _ = fs::remove_file(&raw);
            loud::keep(ctx, made?.0)?;
        }
    }
    fs::write(&known, key).map_err(|e| e.to_string())
}

/// The mix itself, written to `out`: as `codec` says, or whole (flac) when that is empty.
fn blend(
    ctx: &mut Ctx,
    (seq, plan, length): (&Sequence, &[Seg], f64),
    media: &[Option<(Media, Fit, Move)>],
    voice: &Path,
    measured: bool,
    codec: &[&str],
    out: &Path,
) -> Result<()> {
    let mut graph = String::new();
    sound(&mut graph, seq, plan, length, media, "0:a", measured);
    let filter = out.with_extension("filter");
    fs::write(&filter, graph).map_err(|e| e.to_string())?;
    let mut args: Vec<OsString> = vec![
        "-i".into(),
        voice.into(),
        "-/filter_complex".into(),
        filter.into(),
        "-map".into(),
        "[aout]".into(),
        "-c:a".into(),
    ];
    match codec {
        [] => args.extend(["flac", "-sample_fmt", "s32"].map(OsString::from)),
        some => args.extend(some.iter().map(OsString::from)),
    }
    args.extend(["-t".into(), format!("{length:.3}").into(), out.into()]);
    tool::ffmpeg(ctx, args, length).map(drop)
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
        "0:v?".into(),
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
