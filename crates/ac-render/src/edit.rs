//! Editing a project into one file. The source is never touched: every cut is a range of
//! source seconds in `.trash/cuts.json`, grouped in operations that undo one at a time, and
//! `out/<title>.m4a` is rendered again from the source after each change. The audio an
//! operation removed is kept beside it in `.trash/` to listen to.
//!
//! Pauses are no cuts: `pause_max_s` is a setting, and the ranges it removes (or, with
//! `pause_speed`, plays faster) are worked out from the chunks at every render, so they
//! follow later cuts and rebuilt chunks. [`plan`] is the render as a list of stretches.
//!
//! Edits are made on chunks, not on words.json: the audio split at every pause and each
//! piece transcribed on its own (`derived/chunks.json`). Whisper over a whole recording
//! merges a phrase said again into one, so retakes go missing from words.json (a third of
//! the owner's redos did) and its word times drift; a chunk keeps every attempt, and its
//! edges are real pauses, so cuts never land inside a word.
//!
//! Once a project has its chunks (its lines), they are its transcript: [`transcript`]
//! writes `words.json`, `transcript.srt`, `transcript.txt`, the index and the library from
//! them after every change, so every file reads what the editor shows. Only
//! `words.whisper.json` keeps the whole recording as it was heard in one go.

mod fillers;
mod finds;
mod hear;
mod lines;
mod sounds;
mod takes;
mod voice;
mod waits;
mod who;

pub use fillers::*;
pub use finds::*;
pub use hear::*;
pub use lines::*;
pub use sounds::*;
pub use takes::*;
pub use voice::*;
pub use waits::*;
pub use who::*;

use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};

use ac_post::{
    Ctx, Person, SegmentKind, Segments, Sentence, Word, Words, read_json, tool, write_json,
};
use serde::{Deserialize, Serialize};

use crate::{Result, seq};

const CUTS: &str = ".trash/cuts.json";
const CHUNKS: &str = "chunks.json";
/// Fade at each join, so no cut clicks.
const FADE_S: f64 = 0.01;
/// A pause this long, this quiet, ends a chunk.
const CHUNK_GAP_S: f64 = 0.3;
const CHUNK_NOISE_DB: f64 = -50.0;
/// Shorter sounds (a click, a breath) are no chunk.
const CHUNK_MIN_S: f64 = 0.15;
/// A cut starts at most this far into the pause before a chunk, so no onset is clipped.
const LEAD_S: f64 = 0.1;
/// Retakes: a chunk that starts like an earlier one within this many seconds ...
const RETAKE_WINDOW_S: f64 = 60.0;
/// ... compared over this many opening words (Dice ratio of a loose longest common
/// subsequence) ...
const RETAKE_LOOK: usize = 6;
const RETAKE_MIN_RATIO: f64 = 0.6;
/// ... where two words are alike when this much of their letters agree (सागत, स्वागत).
const WORD_MIN_RATIO: f64 = 0.7;
/// A chunk this unsure, of at most two words, is listed as a possible mumble.
const MUMBLE_P: f64 = 0.45;
/// A chunk Whisper thinks this likely is no speech is breath or room noise: Whisper still
/// writes words for it (करते हैं, हुआ है), at 0.84 to 0.94 on the owner's diary, where
/// speech was at most 0.68.
const NOISE_P: f64 = 0.8;
/// ...and is this much quieter than the recording's usual chunk: on the voice alone
/// (`post.clean`) short real words ("और छोड़ते हैं", "यानि") also score 0.9 but are as loud
/// as the rest, while invented ones sit 9 to 28 dB below.
const NOISE_QUIET_DB: f64 = 8.0;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Cuts {
    pub schema_version: u32,
    /// Pauses between kept speech are shortened to this at render (`edit silences`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pause_max_s: Option<f64>,
    /// What a pause has beyond `pause_max_s` plays this many times faster; none drops it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pause_speed: Option<f64>,
    /// Pauses with a rule of their own.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pause_overrides: Vec<PauseRule>,
    /// The render is brought to this loudness (LUFS, such as -16); none leaves the level.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub loudness: Option<f64>,
    /// Where the voice waits, by the second of the recording.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub waits: Vec<Wait>,
    /// Stretches that play at another speed.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub speeds: Vec<Pace>,
    pub ops: Vec<Op>,
    /// The `retake` events already made into edits, so one undone stays undone.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub marked: Vec<String>,
}

/// The rule of one pause: the one that holds source second `at`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PauseRule {
    pub at: f64,
    /// Longest it stays; none keeps it as recorded.
    pub max_s: Option<f64>,
    /// As [`Cuts::pause_speed`].
    pub speed: Option<f64>,
}

/// Seconds of the recording that play `speed` times as fast.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Pace {
    pub from: f64,
    pub to: f64,
    pub speed: f64,
}

/// One edit: what was removed and why. Undo removes the whole operation.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Op {
    pub id: u32,
    pub why: String,
    pub ranges: Vec<[f64; 2]>,
    /// Puts `ranges` back in, whatever earlier edits cut of them.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub restore: bool,
    /// Silences `ranges` where they are: the sound goes, the time stays.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub mute: bool,
}

/// What an edit does with its ranges.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    #[default]
    Cut,
    Restore,
    Mute,
}

/// A stretch of the source in the render, played `speed` times faster.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Seg {
    pub start: f64,
    pub end: f64,
    pub speed: f64,
}

/// Where a second of the recording comes in the edit; one that was cut, where the cut is.
pub fn on_edit(plan: &[Seg], t: f64) -> f64 {
    let until = |s: &Seg| (t.min(s.end) - s.start) / s.speed;
    plan.iter().take_while(|s| s.start < t).map(until).sum()
}

/// How long the stretches play.
pub fn length(plan: &[Seg]) -> f64 {
    plan.iter().map(|s| (s.end - s.start) / s.speed).sum()
}

impl Op {
    pub fn len(&self) -> f64 {
        self.ranges.iter().map(|r| r[1] - r[0]).sum()
    }

    fn trash(&self, dir: &Path) -> PathBuf {
        let why = ac_core::series::slugify(&self.why);
        dir.join(format!(".trash/{:03}-{why}.m4a", self.id))
    }
}

/// `derived/chunks.json`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Chunks {
    pub language: String,
    pub model: String,
    /// What Fix terms last read all the lines with (see [`terms`]); none: it did not.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub terms: String,
    pub chunks: Vec<Chunk>,
    /// The people who speak (see [`who`]).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub people: Vec<Person>,
}

/// What a line is, where it is not something said.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LineKind {
    /// A sound written down for those who cannot hear it: `[applause]`.
    Sound,
}

/// Speech between two pauses, transcribed on its own.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Chunk {
    pub start: f64,
    pub end: f64,
    pub text: String,
    /// Whisper's average token probability.
    pub p: f64,
    /// Whisper's probability that this is no speech.
    #[serde(default)]
    pub no_speech: f64,
    /// Loudness against the recording's median chunk, dB (older files: none, counted quiet).
    #[serde(default = "quiet")]
    pub db: f64,
    /// Its words, in source seconds (older files: none).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub words: Vec<ChunkWord>,
    /// Heard from a clip past the recording's end: the line goes where the clip goes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub heard: Option<Heard>,
    /// Who says it (see [`who`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub who: Option<u32>,
    /// Its language, where it is another than the recording's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lang: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<LineKind>,
}

/// The clip a line was heard from.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Heard {
    pub clip: String,
    /// The second of the recording at which the clip's file would begin.
    pub offset: f64,
    /// The stretch of the file that was heard.
    pub from: f64,
    pub to: f64,
}

/// A clip past the recording's end with sound of its own.
#[derive(Debug, Clone)]
pub struct Said {
    pub id: String,
    /// On the voiceover track: heard without being asked.
    pub voice: bool,
    pub start: f64,
    pub end: f64,
    /// The second of its file it begins with, as the clip plays it: at half the speed, its
    /// tenth second is the twentieth.
    pub from: f64,
    pub speed: f64,
}

/// Has the lines heard from `clips` go where the clips went, and leave with them: moved,
/// trimmed and deleted. Returns the clips still to be heard: the voiceover's, and `also`.
pub fn follow(chunks: &mut Vec<Chunk>, clips: &[Said], also: &[String]) -> Vec<usize> {
    chunks.retain_mut(|c| {
        let Some(h) = &mut c.heard else { return true };
        let Some(s) = clips.iter().find(|s| s.id == h.clip) else {
            return false;
        };
        let shift = s.start - s.from - h.offset;
        if shift.abs() > 0.0005 {
            h.offset += shift;
            (c.start, c.end) = (c.start + shift, c.end + shift);
            for w in &mut c.words {
                (w.s, w.e) = (w.s + shift, w.e + shift);
            }
        }
        h.from = h.from.max(s.from);
        h.to = h.to.min(s.from + s.end - s.start);
        let middle = (c.start + c.end) / 2.0;
        middle >= s.start && middle < s.end
    });
    let heard = |s: &Said| {
        let to = s.from + s.end - s.start;
        chunks
            .iter()
            .filter_map(|c| c.heard.as_ref())
            .any(|h| h.clip == s.id && s.from >= h.from - 0.2 && to <= h.to + 0.2)
    };
    // A line or more trimmed back into a clip is heard again only when none covers it.
    clips
        .iter()
        .enumerate()
        .filter(|(_, s)| (s.voice || also.contains(&s.id)) && !heard(s))
        .map(|(n, _)| n)
        .collect()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChunkWord {
    pub w: String,
    pub s: f64,
    pub e: f64,
    pub p: f64,
}

fn quiet() -> f64 {
    -99.0
}

impl Chunk {
    /// A sound that was written down, not speech.
    pub fn is_sound(&self) -> bool {
        self.kind == Some(LineKind::Sound)
    }

    /// Something was said: neither breath nor a sound that was written down.
    pub fn is_said(&self) -> bool {
        !self.is_noise() && !self.is_sound()
    }

    /// Breath or room noise that Whisper wrote words for, or a line whose words were all
    /// taken away by hand (nothing was said there).
    pub fn is_noise(&self) -> bool {
        self.text.trim().is_empty() || (self.no_speech >= NOISE_P && self.db < -NOISE_QUIET_DB)
    }
}

/// The cuts of a place (see `seq::films`).
pub fn load(place: &Path) -> Result<Cuts> {
    if seq::films::own(place) {
        return Ok(seq::load(place)?.cut.unwrap_or_default());
    }
    let path = place.join(CUTS);
    if path.exists() {
        read_json(&path)
    } else {
        Ok(Cuts {
            schema_version: 1,
            ..Cuts::default()
        })
    }
}

pub fn save(place: &Path, cuts: &Cuts) -> Result<()> {
    if seq::films::own(place) {
        let mut seq = seq::load(place)?;
        seq.cut = Some(cuts.clone());
        return write_json(place, &seq);
    }
    let path = place.join(CUTS);
    fs::create_dir_all(path.parent().expect("has a parent")).map_err(|e| e.to_string())?;
    write_json(&path, cuts)
}

/// Every range the edits cut, sorted and merged: what decides which chunks are still in.
/// Edits apply in order, so a restore puts back what earlier ones cut. The render also
/// shortens the pauses, see [`plan`].
pub fn removed(cuts: &Cuts) -> Vec<[f64; 2]> {
    let mut out: Vec<[f64; 2]> = Vec::new();
    for op in cuts.ops.iter().filter(|o| !o.mute) {
        if op.restore {
            let back = merge(op.ranges.clone());
            out = out.iter().flat_map(|r| kept_in(*r, &back)).collect();
        } else {
            out.extend(op.ranges.iter().copied());
            out = merge(out);
        }
    }
    out
}

/// Every range the edits silence, sorted and merged.
pub fn muted(cuts: &Cuts) -> Vec<[f64; 2]> {
    merge(
        cuts.ops
            .iter()
            .filter(|o| o.mute)
            .flat_map(|o| o.ranges.iter().copied())
            .collect(),
    )
}

/// The render: the source less the cuts, and with `pause_max_s` set (or a pause's own
/// rule) less the middle of every long pause between the speech that is left, or that
/// middle played faster. Where the voice waits, a moment of it that lasts.
pub fn plan(cuts: &Cuts, chunks: &[Chunk], duration: f64) -> Vec<Seg> {
    let cut = removed(cuts);
    let mut dropped = cut.clone();
    let waits: Vec<[f64; 2]> = cuts.waits.iter().map(Wait::span).collect();
    // What plays at another pace than it was recorded. A wait someone cut out is gone with it.
    let mut fast: Vec<([f64; 2], f64)> = (cuts.waits.iter())
        .flat_map(|w| less(&[w.span()], &cut).into_iter().map(|r| (r, w.speed())))
        .collect();
    // A wait within a stretch of another speed stays a wait, and parts it.
    for p in &cuts.speeds {
        let parts = less(&less(&[[p.from, p.to]], &cut), &waits);
        fast.extend(parts.into_iter().map(|r| (r, p.speed)));
    }
    let paced: Vec<[f64; 2]> = cuts.speeds.iter().map(|p| [p.from, p.to]).collect();
    for gap in gaps(chunks, &cut, duration) {
        let own = cuts
            .pause_overrides
            .iter()
            .find(|o| o.at >= gap[0] && o.at < gap[1]);
        let (max_s, speed) = match own {
            Some(o) => (o.max_s, o.speed),
            None => (cuts.pause_max_s, cuts.pause_speed),
        };
        let Some(max_s) = max_s else { continue };
        let middle = less(&less(&middle(gap, &cut, max_s), &waits), &paced);
        match speed.filter(|s| *s > 1.0) {
            Some(s) => fast.extend(middle.into_iter().map(|m| (m, s))),
            None => dropped.extend(middle),
        }
    }
    fast.sort_by(|a, b| a.0[0].total_cmp(&b.0[0]));
    let mut out = Vec::new();
    for k in kept(duration, &merge(dropped)) {
        let mut at = k[0];
        for (f, speed) in (fast.iter()).filter(|(f, _)| f[0] >= k[0] - 1e-9 && f[1] <= k[1] + 1e-9)
        {
            out.push(Seg {
                start: at,
                end: f[0],
                speed: 1.0,
            });
            out.push(Seg {
                start: f[0],
                end: f[1],
                speed: *speed,
            });
            at = f[1];
        }
        out.push(Seg {
            start: at,
            end: k[1],
            speed: 1.0,
        });
    }
    out.retain(|s| s.end - s.start > 0.001);
    out
}

pub fn merge(mut all: Vec<[f64; 2]>) -> Vec<[f64; 2]> {
    all.sort_by(|a, b| a[0].total_cmp(&b[0]));
    let mut out: Vec<[f64; 2]> = Vec::new();
    for r in all {
        match out.last_mut() {
            Some(last) if r[0] <= last[1] => last[1] = last[1].max(r[1]),
            _ => out.push(r),
        }
    }
    out
}

/// What is left of `0..duration`.
pub fn kept(duration: f64, removed: &[[f64; 2]]) -> Vec<[f64; 2]> {
    kept_in([0.0, duration], removed)
}

/// What is left of `of`; both sorted and merged.
pub fn less(of: &[[f64; 2]], removed: &[[f64; 2]]) -> Vec<[f64; 2]> {
    of.iter().flat_map(|r| kept_in(*r, removed)).collect()
}

/// What is left of `span`; `removed` is sorted and merged.
fn kept_in(span: [f64; 2], removed: &[[f64; 2]]) -> Vec<[f64; 2]> {
    let mut out = Vec::new();
    let mut at = span[0];
    for r in removed.iter().filter(|r| r[1] > span[0]) {
        if r[0] > at {
            out.push([at, r[0].min(span[1])]);
        }
        at = at.max(r[1]);
    }
    if at < span[1] {
        out.push([at, span[1]]);
    }
    out.retain(|r| r[1] - r[0] > 0.001);
    out
}

fn inside(t: f64, ranges: &[[f64; 2]]) -> bool {
    ranges.iter().any(|r| t >= r[0] && t < r[1])
}

/// `7:18.5`, `1:02:03.0`.
pub fn clock(t: f64) -> String {
    let tenths = (t * 10.0).round() as u64;
    let (s, m, h) = (tenths % 600, tenths / 600 % 60, tenths / 36000);
    let s = format!("{}.{}", s / 10, s % 10);
    if h > 0 {
        format!("{h}:{m:02}:{s:0>4}")
    } else {
        format!("{m}:{s:0>4}")
    }
}

/// Seconds from `438.2`, `7:18.2` or `1:07:18.2`.
fn seconds(text: &str) -> Option<f64> {
    text.split(':')
        .try_fold(0.0, |acc, part| {
            Some(acc * 60.0 + part.parse::<f64>().ok()?)
        })
        .filter(|t| t.is_finite() && *t >= 0.0)
}

/// Chunk number `n` (from 1) of `C12`.
pub fn chunk_number(text: &str, chunks: &[Chunk]) -> Result<usize> {
    let n: usize = text
        .strip_prefix(['C', 'c'])
        .and_then(|n| n.parse().ok())
        .ok_or_else(|| format!("{text}: want a chunk like C12"))?;
    if n == 0 || n > chunks.len() {
        return Err(format!("{text}: there are chunks C1 to C{}", chunks.len()));
    }
    Ok(n)
}

/// Where cutting chunks `first..=last` (from 1) starts and ends: from just before the
/// first to just before the chunk after the last, so the pause before stays and the cut
/// pieces' pauses go with them.
pub fn chunk_span(chunks: &[Chunk], first: usize, last: usize, duration: f64) -> [f64; 2] {
    let lead = |n: usize| {
        let c = &chunks[n - 1];
        let before = if n > 1 { chunks[n - 2].end } else { 0.0 };
        c.start - LEAD_S.min((c.start - before) / 2.0)
    };
    let end = if last < chunks.len() {
        lead(last + 1)
    } else {
        duration
    };
    [lead(first).max(0.0), end]
}

/// `C12`, `C12-C15`, or times `7:18.0-7:30.9` / `438.0-450.9`.
pub fn parse_range(text: &str, chunks: &[Chunk], duration: f64) -> Result<[f64; 2]> {
    let (a, b) = text.split_once('-').unwrap_or((text, text));
    let r = if a.starts_with(['C', 'c']) {
        let (first, last) = (chunk_number(a, chunks)?, chunk_number(b, chunks)?);
        if first > last {
            return Err(format!("{text}: {a} comes after {b}"));
        }
        chunk_span(chunks, first, last, duration)
    } else {
        let t = |s: &str| seconds(s).ok_or_else(|| format!("{s}: not a time or C<n>"));
        [t(a)?, t(b)?]
    };
    if r[0] >= r[1] || r[1] > duration + 0.5 {
        return Err(format!(
            "{text}: {:.2}-{:.2} is not a range inside 0-{duration:.2}",
            r[0], r[1]
        ));
    }
    Ok([r[0], r[1].min(duration)])
}

/// The stretch of a line on one side of `at`, to be cut: from where the line begins to there,
/// or from there to its end. `words`: in the middle of a word it goes to the word's nearer
/// edge, so that no word is cut in half.
pub fn beside(chunks: &[Chunk], at: f64, start: bool, words: bool) -> Result<[f64; 2]> {
    let line = chunks.iter().find(|c| at > c.start && at < c.end);
    let line = line.ok_or("Put the playhead inside something you said")?;
    let word = line.words.iter().find(|w| words && at > w.s && at < w.e);
    let to = word.map_or(at, |w| if at - w.s < w.e - at { w.s } else { w.e });
    let cut = match start {
        true => [line.start, to],
        false => [to, line.end],
    };
    if cut[1] - cut[0] < 0.02 {
        return Err("There is nothing on that side".into());
    }
    Ok(cut)
}

/// Adds an operation without rendering (the editor renders on export).
pub fn push(dir: &Path, why: &str, ranges: Vec<[f64; 2]>, kind: Kind) -> Result<Op> {
    let mut cuts = load(dir)?;
    let op = Op {
        id: cuts.ops.iter().map(|o| o.id).max().unwrap_or(0) + 1,
        why: why.to_owned(),
        ranges,
        restore: kind == Kind::Restore,
        mute: kind == Kind::Mute,
    };
    cuts.ops.push(op.clone());
    save(dir, &cuts)?;
    Ok(op)
}

/// Takes marked bad while recording (`retake` events) become cuts, each once. Returns how
/// many were added.
pub fn marked_retakes(ctx: &Ctx) -> Result<usize> {
    let mut cuts = load(&ctx.dir)?;
    let mut added = 0;
    for e in &ctx.events {
        let ac_core::event::EventKind::Retake { from, to, .. } = &e.kind else {
            continue;
        };
        if cuts.marked.contains(&e.id) {
            continue;
        }
        cuts.marked.push(e.id.clone());
        let at = |t| ac_core::time::rec_t(&ctx.recordings, t);
        let (Some(a), Some(b)) = (at(*from), at(*to)) else {
            continue;
        };
        if b - a < 0.1 {
            continue;
        }
        cuts.ops.push(Op {
            id: cuts.ops.iter().map(|o| o.id).max().unwrap_or(0) + 1,
            why: "retake marked while recording".into(),
            ranges: vec![[a, b]],
            restore: false,
            mute: false,
        });
        added += 1;
    }
    if !cuts.marked.is_empty() {
        save(&ctx.dir, &cuts)?;
    }
    Ok(added)
}

/// Removes an operation (the last one when `id` is none) without rendering.
pub fn pop(dir: &Path, id: Option<u32>) -> Result<Op> {
    let mut cuts = load(dir)?;
    let i = match id {
        Some(id) => cuts.ops.iter().position(|o| o.id == id),
        None => cuts.ops.len().checked_sub(1),
    }
    .ok_or_else(|| match id {
        Some(id) => format!("no edit #{id}"),
        None => "nothing to undo".to_owned(),
    })?;
    let op = cuts.ops.remove(i);
    let _ = fs::remove_file(op.trash(dir));
    save(dir, &cuts)?;
    Ok(op)
}

/// Set by the editor for the commands a model runs in it: the page plays the edit as it
/// stands and renders at Export, so a cut need not wait for a render of the whole file.
pub const NO_RENDER_ENV: &str = "AFTERCAST_NO_RENDER";

/// [`render`], unless [`NO_RENDER_ENV`] puts it off.
fn rendered(ctx: &mut Ctx) -> Result<PathBuf> {
    if std::env::var_os(NO_RENDER_ENV).is_some() {
        return Ok(out_path(ctx));
    }
    render(ctx)
}

/// Adds an operation, keeps its audio in `.trash/` and renders `out/` again.
pub fn cut(ctx: &mut Ctx, why: &str, ranges: Vec<[f64; 2]>) -> Result<(Op, PathBuf)> {
    let op = push(&ctx.dir, why, ranges, Kind::Cut)?;
    let src = source(ctx)?;
    let whole: Vec<Seg> = op.ranges.iter().map(|r| seg(*r)).collect();
    concat(ctx, &src, None, &whole, &op.trash(&ctx.dir), &[], false)?;
    let out = rendered(ctx)?;
    Ok((op, out))
}

fn seg(r: [f64; 2]) -> Seg {
    Seg {
        start: r[0],
        end: r[1],
        speed: 1.0,
    }
}

/// Removes an operation (the last one when `id` is none) and renders `out/` again.
pub fn undo(ctx: &mut Ctx, id: Option<u32>) -> Result<(Op, PathBuf)> {
    let op = pop(&ctx.dir, id)?;
    let out = rendered(ctx)?;
    Ok((op, out))
}

#[cfg(test)]
mod tests;
