//! The timeline: pictures, overlays and sounds laid over the edit on tracks
//! (`ai/timeline.json`), and its render. A clip's times are seconds of the recording, so it
//! stays with the words it was put on when the edit around it changes; it is drawn and
//! rendered at the edit's own times.
//!
//! The first video track holds the scenes: one after another, joined by transitions that
//! carry movement from one into the next (a whip, a push, a zoom through). Where it holds
//! nothing the recording's own picture shows, or black for a voice alone. Every other video
//! track is laid over it (titles, pictures in a box), and the audio tracks are mixed under
//! the voice, music ducking under it.

mod clip;
pub mod films;
pub mod keys;
pub mod ops;
mod picture;
mod punch;
mod shots;
pub(crate) mod slices;
mod sound;
mod ways;

pub use clip::*;
use keys::pt;
pub use keys::{Points, Pt};
use picture::*;
pub use punch::*;
pub use shots::*;
pub use slices::*;
pub use sound::*;
pub use ways::*;

use std::ffi::OsString;
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use ac_core::config::Encoder;
use ac_post::{Ctx, tool};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::edit::{self, Seg};
use crate::media::Reading;

pub const FILE: &str = "ai/timeline.json";
/// The low resolution render to watch while editing.
pub fn preview_path(ctx: &Ctx) -> PathBuf {
    ctx.made("seq/preview.mp4")
}
/// How far a moving picture zooms over its time on screen.
const ZOOM: f64 = 0.12;
/// The longest piece of the video made as one file, in seconds.
const PART_S: f64 = 10.0;
/// How many of those files are encoded at once.
// ponytail: fixed; with three videos encoding too this stays under a GeForce's sessions.
const SCENES_AT_ONCE: usize = 4;
const ONE_FORMAT: &str = "scale=out_range=tv:out_color_matrix=bt709,format=yuv420p,setparams=range=tv:color_primaries=bt709:color_trc=bt709:colorspace=bt709";

/// The timeline of a place (see [`films`]).
pub fn load(place: &Path) -> Result<Sequence> {
    let path = films::file(place);
    let Ok(text) = fs::read_to_string(&path) else {
        if films::own(place) {
            return Err("That timeline is gone".into());
        }
        return Ok(Sequence::default());
    };
    let mut seq: Sequence =
        serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?;
    // A timeline from before there was a voiceover track.
    if !seq.tracks.iter().any(|t| t.id == VOICEOVER) {
        let at = seq.tracks.iter().position(|t| t.kind == TrackKind::Audio);
        let track = tracks().into_iter().find(|t| t.id == VOICEOVER);
        seq.tracks.splice(
            at.unwrap_or(seq.tracks.len())..at.unwrap_or(seq.tracks.len()),
            track,
        );
    }
    Ok(seq)
}

pub fn save(place: &Path, seq: &Sequence) -> Result<()> {
    let path = films::file(place);
    let mut seq = seq.clone();
    if films::own(place) {
        // Its cuts are changed by `edit` alone: whoever saves the clips may have old ones.
        seq.cut = load(place)?.cut;
    }
    let seq = &seq;
    // A note is no change to the video: what was made of the timeline is still right, and
    // that is told by when this file was written.
    let when = fs::metadata(&path).and_then(|m| m.modified()).ok();
    let same = load(place).is_ok_and(|was| was.plain() == seq.plain());
    ac_post::write_json(&path, seq)?;
    if let (true, Some(when)) = (same, when) {
        let file = fs::File::options().write(true).open(&path);
        let _ = file.and_then(|f| f.set_modified(when));
    }
    Ok(())
}

type Result<T> = std::result::Result<T, String>;

/// What a clip plays, found by whoever knows the library.
#[derive(Debug, Clone, PartialEq)]
pub struct Media {
    pub path: PathBuf,
    /// Seconds into the file where the clip's source begins (an asset that is a scene of
    /// a longer film).
    pub from: f64,
    pub kind: MediaKind,
    /// How the file is read, in place of what it says itself.
    pub read: Reading,
}

impl Media {
    /// The second of the file that a second of the clip's source is.
    pub fn at(&self, second: f64) -> f64 {
        self.from + second * self.read.pace
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MediaKind {
    Image,
    Gif,
    Video,
    Audio,
}

/// Where the timeline's export goes: beside the edit's own file, `<name>-video.mp4`.
pub fn out_path(ctx: &Ctx) -> PathBuf {
    let edit = edit::out_path(ctx);
    let stem = edit.file_stem().unwrap_or_default().to_string_lossy();
    edit.with_file_name(format!("{stem}-video.mp4"))
}

/// The formats an export can be written as, besides .mp4.
pub const FORMATS: [&str; 4] = ["mov", "mkv", "webm", "gif"];

/// How much of an export's bar is the video itself; the rest is [`also_as`], which for some
/// formats encodes it again, slowly.
pub fn main_part(ctx: &Ctx) -> f64 {
    match load(&ctx.place).ok().and_then(|s| s.format).as_deref() {
        Some("webm") => 0.3,
        Some("gif") => 0.8,
        _ => 1.0,
    }
}

/// The export `file`, `length` seconds long, once more in the format the timeline names, next to it. Nothing when
/// it names none.
pub fn also_as(ctx: &mut Ctx, file: &Path, length: f64) -> Result<()> {
    let Some(format) = load(&ctx.place)?
        .format
        .filter(|f| FORMATS.contains(&f.as_str()))
    else {
        return Ok(());
    };
    let how: &[&str] = match format.as_str() {
        "webm" => &[
            "-c:v",
            "libvpx-vp9",
            "-crf",
            "32",
            "-b:v",
            "0",
            "-row-mt",
            "1",
            "-c:a",
            "libopus",
        ],
        "gif" => &[
            "-vf",
            "fps=15,scale=640:-2:flags=lanczos,split[a][b];[a]palettegen[p];[b][p]paletteuse",
            "-an",
        ],
        _ => &["-c", "copy"],
    };
    let out = file.with_extension(&format);
    let mut args: Vec<OsString> = vec!["-i".into(), file.into()];
    args.extend(how.iter().map(OsString::from));
    args.push(out.into());
    ctx.begin_task(&format, ctx.derived("logs/seq.log"));
    let done = tool::ffmpeg(ctx, args, length).map(drop);
    ctx.end();
    done
}

/// What each clip plays (none: on a track that is off, or not found), its titles drawn for
/// a frame `width` wide, and the names of those not found.
#[allow(clippy::type_complexity)]
fn prepare(
    ctx: &mut Ctx,
    seq: &Sequence,
    width: u32,
    resolve: &dyn Fn(&Clip) -> Option<Media>,
) -> Result<(Vec<Option<(Media, Fit, Move)>>, Vec<String>)> {
    let mut titles = std::collections::HashMap::new();
    // A title the page drew itself has its picture already.
    let undrawn = |c: &&Clip| !c.text.trim().is_empty() && c.file.is_none();
    let words = |id: &str| (seq.tracks.iter()).any(|t| t.id == id && t.kind == TrackKind::Words);
    for c in seq
        .clips
        .iter()
        .filter(undrawn)
        .filter(|c| !words(&c.track))
    {
        titles.insert(c.id.clone(), title(ctx, &c.text, width)?);
    }
    let mut missing = Vec::new();
    let media: Vec<Option<(Media, Fit, Move)>> = seq
        .clips
        .iter()
        .map(|c| {
            let off = seq
                .tracks
                .iter()
                .find(|t| t.id == c.track)
                .is_none_or(|t| t.off || t.kind == TrackKind::Words);
            if off {
                return None;
            }
            let m = titles
                .get(&c.id)
                .map(|p| Media {
                    path: p.clone(),
                    from: 0.0,
                    kind: MediaKind::Image,
                    read: Reading::default(),
                })
                .or_else(|| resolve(c));
            if m.is_none() {
                missing.push(if c.label.is_empty() {
                    c.id.clone()
                } else {
                    c.label.clone()
                });
            }
            m.map(|m| {
                let from = m.at(c.from);
                (Media { from, ..m }, c.fit, c.motion)
            })
        })
        .collect();
    Ok((media, missing))
}

/// The clips heard or seen: those on a track that is on. Captions are burned in by [`crate::burned`].
fn on(seq: &Sequence) -> impl Iterator<Item = (&Clip, TrackKind)> {
    seq.clips.iter().filter_map(|c| {
        let t = seq.tracks.iter().find(|t| t.id == c.track)?;
        (!t.off && t.kind != TrackKind::Words).then_some((c, t.kind))
    })
}

/// What the timeline adds to a video cut from a recording with its own picture, to tell one
/// exported with it as it was; none: nothing is added. (The made video of a recording of
/// sound alone has the timeline in it already.)
pub fn added(ctx: &Ctx) -> Option<String> {
    let seq = load(&ctx.place).ok()?;
    let cuts = edit::load(&ctx.place).unwrap_or_default();
    let (muted, loudness) = (edit::muted(&cuts), cuts.loudness);
    let none = seq.untouched() && seq.punch.is_none() && on(&seq).next().is_none();
    if !ctx.master().is_ok_and(|m| m.width > 0) || (none && muted.is_empty() && loudness.is_none())
    {
        return None;
    }
    let tracks = (seq.tracks.iter()).filter(|t| !t.off && t.kind != TrackKind::Words);
    let tracks: Vec<&Track> = tracks.collect();
    let clips: Vec<&Clip> = on(&seq).map(|(c, _)| c).collect();
    let voice = (
        seq.voice_off,
        seq.voice_pan,
        &seq.voice_chain,
        &seq.voice_keys,
    );
    let mix = (voice, seq.room, &seq.whole);
    let plain = Sequence {
        voice: 1.0,
        ..seq.clone()
    }
    .untouched();
    serde_json::to_string(&(seq.voice, tracks, clips, &seq.punch))
        .ok()
        .map(|s| match plain {
            true => s,
            false => s + &serde_json::to_string(&mix).unwrap_or_default(),
        })
        .map(|s| match (muted.is_empty(), loudness) {
            (true, None) => hash(&s),
            (_, None) => hash(&format!("{s} {muted:?}")),
            (_, Some(l)) => hash(&format!("{s} {muted:?} {l}")),
        })
}

/// Whether the timeline has pictures to lay over a video.
pub fn pictured(ctx: &Ctx) -> bool {
    load(&ctx.place).is_ok_and(|seq| seen(&seq))
}

/// Whether it changes what is seen: pictures of its own, or the recording's closer.
fn seen(seq: &Sequence) -> bool {
    seq.punch.is_some() || on(seq).any(|(_, k)| k == TrackKind::Video)
}

fn beside(file: &Path) -> PathBuf {
    let ext = file.extension().unwrap_or_default().to_string_lossy();
    file.with_extension(format!("part.{ext}"))
}

fn finish(made: Result<()>, part: &Path, out: &Path) -> Result<()> {
    if let Err(e) = made {
        let _ = fs::remove_file(part);
        return Err(e);
    }
    fs::rename(part, out).map_err(|e| format!("{}: {e}", out.display()))
}

/// Lays the whole timeline over `file`, a video of `plan` of the recording, `frame` in size:
/// its sounds as [`mix`] does, and its pictures, scenes and titles, which need the picture
/// encoded again.
pub fn over(
    ctx: &mut Ctx,
    file: &Path,
    plan: &[Seg],
    frame: (u32, u32),
    fps: f64,
    // Filters that go over all of it: words burned in.
    burn: &[String],
    resolve: &dyn Fn(&Clip) -> Option<Media>,
) -> Result<Vec<String>> {
    let seq = load(&ctx.place)?.sounded();
    if !seen(&seq) {
        return mix(ctx, file, plan, None, resolve);
    }
    let (media, missing) = prepare(ctx, &seq, frame.0, resolve)?;
    let length = edit::length(plan);
    let look = Look {
        w: frame.0,
        h: frame.1,
        fps,
        draft: false,
        burn: burn.join(","),
    };
    let scenes_track = seq
        .tracks
        .iter()
        .rev()
        .find(|t| t.kind == TrackKind::Video && !t.off)
        .map(|t| t.id.clone())
        .unwrap_or_default();
    let mut shots = shots(&seq, &scenes_track, plan, length);
    for s in &mut shots {
        if let What::Clip(i) = s.what
            && media[i].is_none()
        {
            s.what = What::Gap;
        }
    }
    if let Some(p) = seq.punch.as_ref() {
        shots = punched(shots, p, plan, fps);
    }
    let work = file.with_file_name("timeline");
    ctx.begin_task("scenes", ctx.derived("logs/seq.log"));
    let made = ctx.part(0.0, 0.9, |ctx| {
        scenes(
            ctx,
            (&seq, plan, length),
            &shots,
            &media,
            Some((file, length)),
            &look,
            &work,
            None,
        )
    });
    ctx.end();
    let (scenes_file, _) = made?;
    let audio = work.join("sound.m4a");
    ctx.begin_task("export", ctx.derived("logs/seq.log"));
    let r = ctx
        .part(0.9, 0.98, |ctx| {
            let of = (&seq, plan, length);
            mixed(ctx, of, &media, file, None, "192k", &audio)
        })
        .and_then(|()| {
            ctx.part(0.98, 1.0, |ctx| {
                mux(ctx, &scenes_file, &audio, length, file)
            })
        });
    ctx.end();
    r?;
    let _ = fs::remove_dir_all(&work);
    Ok(missing)
}

/// Renders the timeline over the edit: low resolution to [`PREVIEW`] when `draft`, else at
/// its full size to [`out_path`]. `resolve` finds what each clip plays; a clip it cannot
/// find is left out and named in what is returned.
pub fn render(
    ctx: &mut Ctx,
    draft: bool,
    resolve: &dyn Fn(&Clip) -> Option<Media>,
) -> Result<(PathBuf, Vec<String>)> {
    make(ctx, draft, resolve, None).map(|(out, missing, _)| (out, missing))
}

/// The made video of a recording of sound alone, at full size, only in the stretches that
/// hold `want` (seconds of the recording): what an export of a short needs, in place of
/// the whole of it.
pub fn slices(
    ctx: &mut Ctx,
    want: &[(f64, f64)],
    resolve: &dyn Fn(&Clip) -> Option<Media>,
) -> Result<Slices> {
    make(ctx, false, resolve, Some(want))?
        .2
        .ok_or_else(|| "nothing was made".into())
}

fn make(
    ctx: &mut Ctx,
    draft: bool,
    resolve: &dyn Fn(&Clip) -> Option<Media>,
    want: Option<&[(f64, f64)]>,
) -> Result<(PathBuf, Vec<String>, Option<Slices>)> {
    let _alone = edit::alone(ctx)?;
    let of = (made_of(&ctx.place), seen_of(&ctx.place)); // as read: a change while it renders is not in it
    let seq = load(&ctx.place)?.sounded();
    let recorded = ctx.master()?.duration_s;
    let picture = ctx.master()?.width > 0;
    // A recording of sound alone: its made video is also the picture videos are cut from. An
    // export makes that one only when there is none: shorts have their own stretches made
    // ([`slices`]), and the small one is what is watched.
    let laid = !picture
        && want.is_none()
        && (draft || (ctx.film().is_none() && !ctx.made("seq/picture.json").exists()));
    // How the one bar is shared out, by how long each part takes.
    let whole = if draft || want.is_some() {
        1.0
    } else {
        main_part(ctx)
    };
    let (heard, seen, mixed_at) = match (picture, laid) {
        (true, _) => (0.3, 0.9, 1.0),
        (false, true) => (0.02, 0.43, 0.52),
        (false, false) => (0.02, 0.84, 1.0),
    };
    // The voice: the edit as it stands, with its picture if it has one.
    let voice = match picture {
        true => Some(ctx.part(0.0, heard * 0.9 * whole, edit::voice)?),
        false => None,
    };
    let (raw, loudness) = ctx.part(
        if picture { heard * 0.9 * whole } else { 0.0 },
        heard * whole,
        edit::voice_raw,
    )?;
    let plan = with_tail(edit::plan_for(ctx)?, recorded, seq.tail);
    let length = edit::length(&plan);
    let look = Look::of(&seq, draft);
    let (media, missing) = prepare(ctx, &seq, seq.size[0], resolve)?;
    let scenes_track = seq
        .tracks
        .iter()
        .rev()
        .find(|t| t.kind == TrackKind::Video && !t.off)
        .map(|t| t.id.clone())
        .unwrap_or_default();
    let mut shots = shots(&seq, &scenes_track, &plan, length);
    // A clip with nothing found plays as a gap.
    for s in &mut shots {
        if let What::Clip(i) = s.what
            && media[i].is_none()
        {
            s.what = What::Gap;
        }
    }
    if let Some(p) = seq.punch.as_ref().filter(|_| picture) {
        shots = punched(shots, p, &plan, look.fps);
    }
    let cache = ctx.made(if draft { "seq/draft" } else { "seq/full" });
    // The stretches of the edit that are wanted, with a little around them.
    let only: Option<Vec<(f64, f64)>> = want.map(|want| {
        want.iter()
            .map(|&(a, b)| (edit_at(&plan, a) - 0.3, edit_at(&plan, b) + 0.3))
            .collect()
    });
    ctx.begin_task("scenes", ctx.derived("logs/seq.log"));
    let made = ctx.part(heard * whole, seen * whole, |ctx| {
        scenes(
            ctx,
            (&seq, &plan, length),
            &shots,
            &media,
            voice.as_deref().map(|v| (v, length - seq.tail)),
            &look,
            &cache,
            only.as_deref(),
        )
    });
    ctx.end();
    let (scenes_file, made) = made?;

    let out = if draft {
        preview_path(ctx)
    } else {
        out_path(ctx)
    };
    fs::create_dir_all(out.parent().expect("has a parent")).map_err(|e| e.to_string())?;
    let audio = cache.with_extension("m4a");
    ctx.begin_task(
        if draft { "preview" } else { "export" },
        ctx.derived("logs/seq.log"),
    );
    let joined = seen + (mixed_at - seen) * 0.8;
    let r = ctx
        .part(seen * whole, joined * whole, |ctx| {
            let bitrate = if draft { "128k" } else { "192k" };
            let of = (&seq, &plan[..], length);
            mixed(ctx, of, &media, &raw, loudness, bitrate, &audio)
        })
        .and_then(|()| match want {
            Some(_) => Ok(()),
            None => ctx.part(joined * whole, mixed_at * whole, |ctx| {
                mux(ctx, &scenes_file, &audio, length, &out)
            }),
        });
    ctx.end();
    r?;
    let mut only_these = None;
    if want.is_some() {
        only_these = Some(Slices {
            width: look.w,
            height: look.h,
            fps: look.fps,
            of: of.0,
            files: in_runs(ctx, &cache, &made)?,
            sound: own(ctx, "m4a"),
            plan,
        });
        let sound = &only_these.as_ref().expect("just made").sound;
        fs::copy(&audio, sound).map_err(|e| format!("{}: {e}", sound.display()))?;
    } else if laid {
        ctx.part(mixed_at * whole, whole, |ctx| {
            let of_it = (scenes_file.as_path(), audio.as_path());
            lay_back(ctx, of_it, &made, &plan, &look, draft, of)
        })?;
    } else if !picture {
        // Made while videos were cut from the full one.
        let _ = fs::remove_dir_all(ctx.made("seq/pieces"));
    }
    if !draft && want.is_none() {
        ctx.part(whole, 1.0, |ctx| also_as(ctx, &out, length))?;
    }
    Ok((out, missing, only_these))
}

/// A file of [`Slices`], each export its own: one may still be reading the last.
fn own(ctx: &Ctx, ext: &str) -> PathBuf {
    static MADE: AtomicUsize = AtomicUsize::new(0);
    let n = MADE.fetch_add(1, Ordering::Relaxed);
    ctx.made(&format!("seq/part-{n}.{ext}"))
}

/// The scenes files `made` in `dir`, those that follow each other joined into one.
fn in_runs(ctx: &mut Ctx, dir: &Path, made: &[(String, f64, f64)]) -> Result<Vec<Slice>> {
    let mut files = Vec::new();
    for run in made.chunk_by(|a, b| (b.1 - a.2).abs() < 0.001) {
        let list: String = run.iter().map(|m| format!("file '{}'\n", m.0)).collect();
        fs::write(dir.join("part.txt"), list).map_err(|e| e.to_string())?;
        let path = std::path::absolute(own(ctx, "mp4")).map_err(|e| e.to_string())?;
        let mut args: Vec<OsString> =
            ["-f", "concat", "-safe", "0", "-i", "part.txt", "-c", "copy"]
                .map(OsString::from)
                .into();
        args.push(path.clone().into());
        tool::ffmpeg_in(ctx, Some(dir), args, 0.0)?;
        let (from, to) = (run[0].1, run[run.len() - 1].2);
        files.push(Slice { from, to, path });
    }
    Ok(files)
}

/// Where the made video's picture and sound lie on the recording.
const PICTURE: &str = "seq/picture.mp4";
/// The same, from the preview: small, to watch and plan with until the full one is made.
const PICTURE_DRAFT: &str = "seq/picture-draft.mp4";

/// An expression of the second of a piece (from the recording's `r0`) at the second `T`
/// of the edit from `e0`: each kept stretch (at `e` in the edit) moved back to where it was
/// recorded. Halved at each step: ffmpeg takes no more than some 50 terms in a row.
fn recorded_at(stretches: &[(f64, &Seg)], e0: f64, r0: f64) -> String {
    match stretches {
        [] => "T".into(),
        [(e, s)] => format!("{:.4}+(T-({:.4}))*{:.4}", s.start - r0, e - e0, s.speed),
        _ => {
            let (a, b) = stretches.split_at(stretches.len() / 2);
            format!(
                "if(lt(T,{:.4}),{},{})",
                b[0].0 - e0,
                recorded_at(a, e0, r0),
                recorded_at(b, e0, r0)
            )
        }
    }
}

/// The plan with its long stretches in pieces, so a recording with few cuts still has short
/// groups to make on their own.
fn chunked(plan: &[Seg]) -> Vec<Seg> {
    let mut out = Vec::new();
    for s in plan {
        let step = 10.0 * s.speed;
        let mut at = s.start;
        while s.end - at > step * 1.5 {
            out.push(Seg {
                start: at,
                end: at + step,
                ..*s
            });
            at += step;
        }
        out.push(Seg { start: at, ..*s });
    }
    out
}

/// Each stretch of the edit with the second it starts at.
fn starts(plan: &[Seg]) -> Vec<(f64, &Seg)> {
    let mut e = 0.0;
    plan.iter()
        .map(|s| {
            let at = e;
            e += (s.end - s.start) / s.speed;
            (at, s)
        })
        .collect()
}

/// The stretches [`lay_back`] makes together: short groups, so a change on the timeline
/// encodes only the ones it shows in. A place where the voice waits is a group of its own.
fn groups(stretches: &[(f64, &Seg)]) -> Vec<std::ops::Range<usize>> {
    let mut groups = Vec::new();
    let mut first = 0;
    for i in 1..=stretches.len() {
        let waits = |i: usize| stretches[i].1.waits();
        if i == stretches.len()
            || waits(i) != waits(i - 1)
            || stretches[i].0 - stretches[first].0 >= 30.0
        {
            groups.push(first..i);
            first = i;
        }
    }
    groups
}

/// Lays the made video back on the recording's time: what the edit cut holds its last
/// frame in silence. Videos (shorts, clips, the full one) are then cut from it as from a
/// recorded picture ([`ac_post::Ctx::shown`]). Made in pieces, each
/// a whole number of frames and samples long, joined without encoding the picture again.
// ponytail: made again in whole with each export; per piece by its stretches if exports get long.
#[allow(clippy::too_many_arguments)]
fn lay_back(
    ctx: &mut Ctx,
    (video, audio): (&Path, &Path),
    shots: &[(String, f64, f64)],
    plan: &[Seg],
    look: &Look,
    draft: bool,
    (of, seen): (String, String),
) -> Result<()> {
    // The recording's length, and past it when the video goes on.
    let recorded = ctx.master()?.duration_s;
    let length = plan.last().map_or(recorded, |s| s.end.max(recorded));
    let out = ctx.made(if draft { PICTURE_DRAFT } else { PICTURE });
    let work = ctx.made(if draft {
        "seq/pieces-draft"
    } else {
        "seq/pieces"
    });
    fs::create_dir_all(&work).map_err(|e| e.to_string())?;
    let fps = look.fps;
    let frame = |t: f64| (t * fps).round() / fps;
    let rate = 48000.0;
    let chunks = chunked(plan);
    let stretches = starts(&chunks);
    let groups: Vec<&[(f64, &Seg)]> = groups(&stretches)
        .into_iter()
        .map(|g| &stretches[g])
        .filter(|g| !g[0].1.waits()) // the frame before it is held for that moment
        .collect();
    let codec = look.codec(ctx);
    let (mut list, mut sounds) = (String::new(), String::new());
    let mut used = Vec::new();
    let listed = |p: &Path| format!("file '{}'\n", p.to_string_lossy().replace('\\', "/"));
    ctx.begin_task("picture", ctx.derived("logs/seq.log"));
    for (k, g) in groups.iter().enumerate() {
        ctx.set_progress(k as f64 / groups.len() as f64);
        let r0 = if k == 0 { 0.0 } else { frame(g[0].1.start) };
        let r1 = groups
            .get(k + 1)
            .map_or(frame(length), |n| frame(n[0].1.start));
        let frames = ((r1 - r0) * fps).round().max(1.0) as u64;
        let samples = (frames as f64 * rate / fps).round() as u64;
        let (e0, last) = (g[0].0, g[g.len() - 1]);
        let e1 = last.0 + (last.1.end - last.1.start) / last.1.speed;
        let at = recorded_at(g, e0, r0);
        let seen = format!(
            "[0:v]setpts=PTS-STARTPTS,setpts='({at})/TB',fps={fps}:start_time=0,tpad=stop_mode=clone:stop=-1,trim=end_frame={frames}[v]"
        );
        let heard = format!(
            "[0:a]asetpts=PTS-STARTPTS,asetpts='({at})/TB',aresample={rate}:async=1:first_pts=0,apad,atrim=end_sample={samples}[a]"
        );
        let under: String = shots
            .iter()
            .filter(|s| s.2 > e0 && s.1 < e1)
            .map(|s| format!("{} {:.4} ", s.0, s.1 - e0))
            .collect();
        let name = format!(
            "{}.mkv",
            hash(&format!(
                "{seen} {under} {e0:.4} {e1:.4} {}x{} {codec:?} g",
                look.w, look.h
            ))
        );
        let pictured = work.join(&name);
        let sounded = work.join(format!("{k}.wav"));
        let made = [
            (!pictured.exists()).then_some((video, e0, &seen, "[v]", &pictured)),
            Some((audio, e0, &heard, "[a]", &sounded)),
        ];
        for (from, ss, graph, map, out) in made.into_iter().flatten() {
            let filter = work.join("piece.filter");
            fs::write(&filter, graph).map_err(|e| e.to_string())?;
            let part = beside(out);
            let mut args: Vec<OsString> = vec![
                "-ss".into(),
                format!("{ss:.4}").into(),
                "-t".into(),
                format!("{:.4}", e1 - e0).into(),
                "-i".into(),
                from.into(),
                "-/filter_complex".into(),
                filter.into(),
                "-map".into(),
                map.into(),
            ];
            if map == "[v]" {
                args.extend(codec.iter().map(OsString::from));
                // A keyframe a second, so a player that jumps at a cut gets there at once.
                args.extend(["-g".into(), OsString::from(fps.round().to_string())]);
            } else {
                args.extend(["-c:a", "pcm_s16le"].map(OsString::from));
            }
            args.push(part.clone().into());
            let r = tool::ffmpeg(ctx, args, 0.0);
            if let Err(e) = finish(r.map(drop), &part, out) {
                ctx.end();
                return Err(e);
            }
        }
        list.push_str(&listed(&pictured));
        sounds.push_str(&listed(&sounded));
        used.push(name);
    }
    let list_file = work.join("pieces.txt");
    let same = fs::read_to_string(&list_file).is_ok_and(|was| was == list);
    fs::write(&list_file, list).map_err(|e| e.to_string())?;
    let sound_file = work.join("sounds.txt");
    fs::write(&sound_file, sounds).map_err(|e| e.to_string())?;
    let bitrate = if draft { "128k" } else { "192k" };
    let r = join(ctx, &list_file, &sound_file, bitrate, &out);
    ctx.end();
    r?;
    for e in fs::read_dir(&work).into_iter().flatten().flatten() {
        let n = e.file_name().to_string_lossy().into_owned();
        if n.ends_with(".mkv") && !used.contains(&n) {
            let _ = fs::remove_file(e.path());
        }
    }
    // The editor's small copy for scrubbing was of the picture before.
    if !same {
        let _ = fs::remove_file(ctx.dir.join("media/scrub.mp4"));
    }
    let about = serde_json::json!({
        "path": out.strip_prefix(&ctx.dir).unwrap_or(&out), "width": look.w, "height": look.h, "fps": look.fps, "draft": draft, "of": of, "seen": seen,
    });
    fs::write(ctx.made("seq/picture.json"), about.to_string()).map_err(|e| e.to_string())?;
    if draft {
        // The full one is not looked at any more, and is large.
        let _ = fs::remove_file(ctx.made(PICTURE));
    }
    Ok(())
}

/// The pieces listed in `list` and their sounds as one file, the picture as it is.
fn join(ctx: &mut Ctx, list: &Path, sounds: &Path, bitrate: &str, out: &Path) -> Result<()> {
    let part = out.with_extension("part.mp4");
    let args: Vec<OsString> = ["-f", "concat", "-safe", "0", "-i"]
        .map(OsString::from)
        .into_iter()
        .chain([list.into()])
        .chain(["-f", "concat", "-safe", "0", "-i"].map(OsString::from))
        .chain([sounds.into()])
        .chain(
            [
                "-map",
                "0:v",
                "-map",
                "1:a",
                "-c:v",
                "copy",
                "-c:a",
                "aac",
                "-b:a",
                bitrate,
                "-movflags",
                "+faststart",
            ]
            .map(OsString::from),
        )
        .chain([part.clone().into()])
        .collect();
    let r = tool::ffmpeg(ctx, args, 0.0);
    finish(r.map(drop), &part, out)
}

/// Whether the preview is missing or older than the timeline or the edit.
pub fn preview_stale(ctx: &Ctx) -> bool {
    let time = |p: PathBuf| fs::metadata(p).and_then(|m| m.modified()).ok();
    let Some(made) = time(preview_path(ctx)) else {
        return true;
    };
    let cuts = ctx.dir.join(".trash/cuts.json");
    [
        Some(films::file(&ctx.place)),
        ctx.film().is_none().then_some(cuts),
    ]
    .into_iter()
    .flatten()
    .filter_map(time)
    .any(|t| t > made)
}

#[cfg(test)]
mod tests;
