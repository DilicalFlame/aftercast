//! The sounds of the timeline mixed under the voice.

use super::*;
use std::collections::HashMap;

mod apart;
mod chain;
mod duck;
mod loud;
mod needs;
mod places;
mod repairs;
mod room;
pub use apart::tracks_apart;
pub(crate) use chain::STEREO;
pub use chain::{BANDS, Even, STEPS, Step, factor, step, tone};
pub use duck::Ducking;
pub(crate) use loud::bring;
pub use loud::{Loud, hear, measured, one_side};
pub use needs::{Needs, needs};
pub use places::{names as places, place};
pub use repairs::{Repairs, mend};
pub use room::room;
pub(crate) use room::samples;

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

/// What is heard beside the clips: where words are, in seconds of the edit, and the room's sound
/// with how much of it there is when.
#[derive(Default)]
pub(super) struct Beside {
    pub(super) spoken: Vec<(f64, f64)>,
    pub(super) room: Option<(PathBuf, Vec<Pt>)>,
    /// The folder of the places a sound can be put in.
    pub(super) places: PathBuf,
}

impl Beside {
    fn of(ctx: &mut Ctx, seq: &Sequence, plan: &[Seg]) -> Result<Self> {
        let spoken = match seq.clips.iter().any(|c| c.duck) {
            true => duck::spoken(&ctx.place, &ctx.dir, plan, seq),
            false => Vec::new(),
        };
        let room = match seq.room {
            true => room::room(ctx)?.map(|file| (file, room::holes(&ctx.place, plan))),
            false => None,
        };
        let chains = seq.clips.iter().map(|c| &c.chain);
        let chains = chains.chain(seq.tracks.iter().map(|t| &t.chain));
        for step in chains.chain([&seq.voice_chain, &seq.whole.chain]).flatten() {
            if let Some((name, _)) = step.place() {
                places::place(&ctx.home, name)?;
            }
        }
        Ok(Self {
            spoken,
            room,
            places: places::folder(&ctx.home),
        })
    }
}

/// How loud, and where between the speakers: as it is set, or along its points (`at` counts in
/// the sound's own time). `under` goes on top, in dB. `n` keeps the names in the graph apart.
fn placed(n: &str, (gain, pan): (f64, f64), keys: [&[Pt]; 2], under: &[Pt]) -> String {
    let [gains, pans] = keys;
    // So that a line is followed in steps too small to hear.
    const FINE: &str = ",asetnsamples=n=256:p=0";
    let mut f = String::new();
    if pans.is_empty() {
        f.push_str(&chain::placed(pan));
    } else {
        let p = keys::expr(pans, "t");
        let _ = write!(
            f,
            "{FINE},channelsplit=channel_layout=stereo[{n}l][{n}r];\n[{n}l]volume='1-clip({p},0,1)':eval=frame[{n}L];\n[{n}r]volume='1+clip({p},-1,0)':eval=frame[{n}R];\n[{n}L][{n}R]join=inputs=2:channel_layout=stereo"
        );
    }
    if gains.is_empty() {
        let _ = write!(f, ",volume={:.3}", gain.max(0.0));
    }
    let lines: Vec<String> = [gains, under]
        .iter()
        .filter(|l| !l.is_empty())
        .map(|l| keys::expr(l, "t"))
        .collect();
    if !lines.is_empty() {
        let _ = write!(
            f,
            "{FINE},volume='pow(10,({})/20)':eval=frame",
            lines.join("+")
        );
    }
    f
}

/// A strip's points, in seconds of the edit.
fn on_edit(plan: &[Seg], keys: &Points, name: &str) -> Vec<Pt> {
    let of = |p: &Pt| Pt {
        at: edit_at(plan, p.at),
        ..*p
    };
    keys.of(name).iter().map(of).collect()
}

/// A file that plays again and again counts its time from nothing each round: counted on.
const ROUND: &str = ",asetpts=N/SR/TB";

/// The graph that mixes the sounds under the voice (input `from`), to `[aout]`. `measured`: it
/// is brought to its loudness after this, so it is left [`loud::ROOM`] and not limited.
pub(super) fn sound(
    g: &mut String,
    (seq, plan, length): (&Sequence, &[Seg], f64),
    media: &[Option<(Media, Fit, Move)>],
    from: &str,
    measured: bool,
    beside: &Beside,
) {
    let strip = |n: &str, level: (f64, f64), keys: &Points| {
        let line = |name: &str| on_edit(plan, keys, name);
        placed(n, level, [&line("gain"), &line("pan")], &[])
    };
    // A chain that rings on must go on being fed after the last of its sounds.
    let rings_on = |chain: &[Step]| match chain::tail(chain) > 0.0 {
        true => format!(",apad=whole_dur={length:.3}"),
        false => String::new(),
    };
    // Each sound is delayed to its place; those of a track together go through its chain.
    let mut n = 0;
    let mut mix = vec!["[voice]".to_owned()];
    // What goes through which group; none: straight to the whole.
    let mut to: HashMap<Option<&str>, Vec<String>> = HashMap::new();
    let audio = |t: &&Track| t.kind == TrackKind::Audio && !t.off;
    for (k, t) in seq.tracks.iter().filter(audio).enumerate() {
        let (mut ins, mut count) = (String::new(), 0);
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
            let under = match c.duck && !seq.speaks(c) {
                true => keys::within(&duck::line(&beside.spoken, &c.ducking), a, b),
                false => Vec::new(),
            };
            let line = [c.keys.of("gain"), c.keys.of("pan")];
            let fades = format!(
                ",afade=t=in:d={fi:.3}{ci},afade=t=out:st={:.3}:d={fo:.3}{co}",
                dur - fo
            );
            // What rings on does so after the sound has faded.
            let tail = chain::tail(&c.chain);
            let (first, last) = match tail > 0.0 {
                true => (format!("{fades},apad=pad_dur={tail:.3}"), String::new()),
                false => (String::new(), fades),
            };
            let _ = writeln!(
                g,
                "amovie={}{}{}{}{},atrim=start={:.3}:duration={:.3},asetpts=PTS-STARTPTS,aresample=48000,{STEREO}{}{}{first}{}{}{last},adelay={ms}:all=1[s{n}];",
                quoted(&m.path),
                if c.repeat { ":loop=0" } else { "" },
                (m.read.sound).map_or(String::new(), |n| format!(":s=a\\\\:{n}")),
                if c.repeat { ROUND } else { "" },
                // An MP3 begins a little late by its own count: what its coder put before it.
                match m
                    .path
                    .extension()
                    .is_some_and(|e| e.eq_ignore_ascii_case("mp3"))
                {
                    true => ",asetpts=PTS-STARTPTS",
                    false => "",
                },
                m.from,
                dur * rate,
                Repairs::of(&c.chain).within(m.from),
                paced_sound(c, rate, dur),
                chain::filters(&c.chain, &format!("c{n}"), &beside.places),
                placed(&format!("c{n}"), (c.gain, c.pan), line, &under),
            );
            let _ = write!(ins, "[s{n}]");
            n += 1;
            count += 1;
        }
        if count > 0 {
            let _ = writeln!(
                g,
                "{ins}amix=inputs={count}:normalize=0{}{}{}[t{k}];",
                rings_on(&t.chain),
                chain::filters(&t.chain, &format!("p{k}"), &beside.places),
                strip(&format!("p{k}"), (t.gain, t.pan), &t.keys),
            );
            to.entry(seq.group_of(t).map(|g| g.id.as_str()))
                .or_default()
                .push(format!("[t{k}]"));
        }
    }
    // The groups, each after those that go through it.
    let depth = |t: &Track| std::iter::successors(Some(t), |t| seq.group_of(t)).count();
    let mut buses: Vec<&Track> = (seq.tracks.iter())
        .filter(|t| t.kind == TrackKind::Bus)
        .collect();
    buses.sort_by_key(|t| std::cmp::Reverse(depth(t)));
    for (k, t) in buses.into_iter().enumerate() {
        let Some(ins) = to.remove(&Some(t.id.as_str())) else {
            continue;
        };
        let level = match t.off {
            true => ",volume=0".to_owned(),
            false => strip(&format!("g{k}"), (t.gain, t.pan), &t.keys),
        };
        let _ = writeln!(
            g,
            "{}amix=inputs={}:normalize=0{}{}{level}[b{k}];",
            ins.concat(),
            ins.len(),
            rings_on(&t.chain),
            chain::filters(&t.chain, &format!("g{k}"), &beside.places),
        );
        to.entry(seq.group_of(t).map(|g| g.id.as_str()))
            .or_default()
            .push(format!("[b{k}]"));
    }
    mix.extend(to.remove(&None).unwrap_or_default());
    // The voice at its level, with the room where it has no sound. Silent after it ends, to
    // the video's end.
    let _ = write!(g, "[{from}]aresample=48000,{STEREO}");
    if let Some((file, when)) = beside.room.as_ref().filter(|r| !r.1.is_empty()) {
        let _ = write!(
            g,
            "[v0];\namovie={}:loop=0{ROUND},atrim=duration={length:.3},aresample=48000,{STEREO},asetnsamples=n=256:p=0,volume='{}':eval=frame[room];\n[v0][room]amix=inputs=2:normalize=0:duration=first",
            quoted(file),
            keys::expr(when, "t"),
        );
    }
    let level = match seq.voice_off {
        true => ",volume=0".to_owned(),
        false => strip("pv", (seq.voice, seq.voice_pan), &seq.voice_keys),
    };
    let _ = writeln!(
        g,
        "{}{}{level},apad=whole_dur={length:.3}[voice];",
        rings_on(&seq.voice_chain),
        chain::filters(&seq.voice_chain, "pv", &beside.places),
    );
    let end = match measured {
        true => format!("volume={:.5}", chain::factor(-loud::ROOM)),
        false => "alimiter=limit=0.95:level=0:latency=1".to_owned(),
    };
    let _ = write!(
        g,
        "{}amix=inputs={}:normalize=0:duration=first{}{},{end}[aout]",
        mix.concat(),
        mix.len(),
        chain::filters(&seq.whole.chain, "pw", &beside.places),
        strip("pw", (seq.whole.gain, 0.0), &seq.whole.keys),
    );
}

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
    let mut seq = part::for_plan(ctx, plan)?;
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
    let (packed, ext) = sound_codec(ctx);
    let audio = file.with_extension(format!("mix.{ext}"));
    let (from, loudness) = match &voice {
        Some((v, l)) => (v.as_path(), *l),
        None => (file, None),
    };
    ctx.begin_task("export", ctx.derived("logs/seq.log"));
    let of = (&seq, plan, length);
    let r = (ctx.part(0.0, 0.9, |ctx| {
        mixed(ctx, of, &media, from, loudness, packed, &audio)
    }))
    .and_then(|()| ctx.part(0.9, 1.0, |ctx| mux(ctx, file, &audio, length, file)));
    ctx.end();
    for gone in [ext, "key", "filter"] {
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
    packed: &[&str],
    out: &Path,
) -> Result<()> {
    let mut graph = String::new();
    let beside = Beside::of(ctx, of.0, of.1)?;
    sound(&mut graph, of, media, "0:a", loudness.is_some(), &beside);
    // Mixed already, of the same sounds: a short exported after the whole video.
    let plays: Vec<String> = media.iter().flatten().map(|m| stamp(&m.0.path)).collect();
    let key = hash(&format!(
        "{graph} {packed:?} {loudness:?} {} {plays:?}",
        stamp(voice)
    ));
    let known = out.with_extension("key");
    if out.exists() && fs::read_to_string(&known).is_ok_and(|k| k == key) {
        return Ok(());
    }
    let _ = fs::remove_file(&known);
    match loudness {
        None => blend(ctx, of, media, voice, false, packed, out)?,
        Some(target) => {
            let raw = out.with_extension("flac");
            let made = (ctx.part(0.0, 0.4, |ctx| {
                blend(ctx, of, media, voice, true, &[], &raw)
            }))
            .and_then(|()| {
                ctx.part(0.4, 1.0, |ctx| {
                    loud::bring(ctx, (&raw, loud::ROOM), target, out, (of.2, packed))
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
    of: (&Sequence, &[Seg], f64),
    media: &[Option<(Media, Fit, Move)>],
    voice: &Path,
    measured: bool,
    codec: &[&str],
    out: &Path,
) -> Result<()> {
    let mut graph = String::new();
    let (length, beside) = (of.2, Beside::of(ctx, of.0, of.1)?);
    sound(&mut graph, of, media, "0:a", measured, &beside);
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
