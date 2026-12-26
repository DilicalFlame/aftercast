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

use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};

use ac_post::{Ctx, SegmentKind, Segments, Sentence, Word, Words, read_json, tool, write_json};
use serde::{Deserialize, Serialize};

use crate::Result;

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

#[derive(Debug, Default, Serialize, Deserialize)]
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

/// One edit: what was removed and why. Undo removes the whole operation.
#[derive(Debug, Clone, Serialize, Deserialize)]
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
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Seg {
    pub start: f64,
    pub end: f64,
    pub speed: f64,
}

/// How long the stretches play.
/// Where a second of the recording comes in the edit; one that was cut, where the cut is.
pub fn on_edit(plan: &[Seg], t: f64) -> f64 {
    let until = |s: &Seg| (t.min(s.end) - s.start) / s.speed;
    plan.iter().take_while(|s| s.start < t).map(until).sum()
}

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
#[derive(Debug, Serialize, Deserialize)]
pub struct Chunks {
    pub language: String,
    pub model: String,
    /// What Fix terms last read all the lines with (see [`terms`]); none: it did not.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub terms: String,
    pub chunks: Vec<Chunk>,
}

/// Speech between two pauses, transcribed on its own.
#[derive(Debug, Clone, Serialize, Deserialize)]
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
    /// The second of its file it begins with.
    pub from: f64,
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
    /// Breath or room noise that Whisper wrote words for, or a line whose words were all
    /// taken away by hand (nothing was said there).
    pub fn is_noise(&self) -> bool {
        self.text.trim().is_empty() || (self.no_speech >= NOISE_P && self.db < -NOISE_QUIET_DB)
    }
}

pub fn load(dir: &Path) -> Result<Cuts> {
    let path = dir.join(CUTS);
    if path.exists() {
        read_json(&path)
    } else {
        Ok(Cuts {
            schema_version: 1,
            ..Cuts::default()
        })
    }
}

fn save(dir: &Path, cuts: &Cuts) -> Result<()> {
    let path = dir.join(CUTS);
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
/// middle played faster.
pub fn plan(cuts: &Cuts, chunks: &[Chunk], duration: f64) -> Vec<Seg> {
    let cut = removed(cuts);
    let mut dropped = cut.clone();
    let mut fast: Vec<([f64; 2], f64)> = Vec::new();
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
        let middle = middle(gap, &cut, max_s);
        match speed.filter(|s| *s > 1.0) {
            Some(s) => fast.extend(middle.into_iter().map(|m| (m, s))),
            None => dropped.extend(middle),
        }
    }
    let mut out = Vec::new();
    for k in kept(duration, &merge(dropped)) {
        let mut at = k[0];
        for (f, speed) in fast.iter().filter(|(f, _)| f[0] >= k[0] && f[1] <= k[1]) {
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
    concat(ctx, &src, None, &whole, &op.trash(&ctx.dir), &[], None)?;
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

/// The sound the edit is cut from: the voice alone (stage `clean`) when it is on, else the
/// recording.
pub fn source(ctx: &Ctx) -> Result<PathBuf> {
    let vocals = ctx.media("vocals.flac");
    if ctx.config.post.clean && vocals.exists() {
        return Ok(vocals);
    }
    ctx.master_video()
}

pub fn duration(ctx: &Ctx) -> Result<f64> {
    Ok(ctx.master()?.duration_s)
}

/// The recording's picture and its frame rate; none for audio alone.
fn picture(ctx: &Ctx) -> Result<Option<(PathBuf, f64)>> {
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
    let mut cuts = load(dir)?;
    cuts.loudness = lufs;
    save(dir, &cuts)
}

/// [`set_pauses`], then renders `out/` again.
pub fn set_pause(ctx: &mut Ctx, max_s: Option<f64>, speed: Option<f64>) -> Result<PathBuf> {
    set_pauses(&ctx.dir, max_s, speed)?;
    rendered(ctx)
}

/// The render as the edit stands (reads the chunks when pauses have a rule).
pub fn plan_for(ctx: &mut Ctx) -> Result<Vec<Seg>> {
    let cuts = load(&ctx.dir)?;
    let chunks = if cuts.pause_max_s.is_some() || !cuts.pause_overrides.is_empty() {
        chunks(ctx, false)?.chunks
    } else {
        Vec::new()
    };
    Ok(plan(&cuts, &chunks, duration(ctx)?))
}

/// Whether `out/` is missing or older than the edit.
pub fn out_stale(ctx: &Ctx) -> bool {
    let time = |p: PathBuf| fs::metadata(p).and_then(|m| m.modified()).ok();
    time(out_path(ctx)).is_none_or(|out| {
        [CUTS, crate::seq::FILE]
            .into_iter()
            .filter_map(|f| time(ctx.dir.join(f)))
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
    let out = ctx.derived(&format!("voice.{ext}"));
    let time = |p: &Path| fs::metadata(p).and_then(|m| m.modified()).ok();
    if time(&out).is_none_or(|made| time(&ctx.dir.join(CUTS)).is_some_and(|c| made < c)) {
        render_to(ctx, &out)?;
    }
    Ok(out)
}

/// The edit's sound as recorded, before the loudness is set: what the timeline's sounds
/// are mixed with, so their balance against the voice is the one heard while editing. The
/// loudness is set on the mix.
pub fn voice_raw(ctx: &mut Ctx) -> Result<(PathBuf, Option<f64>)> {
    let cuts = load(&ctx.dir)?;
    let Some(loudness) = cuts.loudness else {
        return Ok((voice(ctx)?, None));
    };
    let out = ctx.derived("voice-raw.m4a");
    let time = |p: &Path| fs::metadata(p).and_then(|m| m.modified()).ok();
    if time(&out).is_none_or(|made| time(&ctx.dir.join(CUTS)).is_some_and(|c| made < c)) {
        let src = source(ctx)?;
        let keep = plan_for(ctx)?;
        let part = out.with_extension("part.m4a");
        concat(ctx, &src, None, &keep, &part, &muted(&cuts), None)?;
        fs::rename(&part, &out).map_err(|e| format!("{}: {e}", out.display()))?;
    }
    Ok((out, Some(loudness)))
}

/// Renders the source minus every cut and long pause to [`out_path`].
pub fn render(ctx: &mut Ctx) -> Result<PathBuf> {
    let out = out_path(ctx);
    render_to(ctx, &out)?;
    Ok(out)
}

fn render_to(ctx: &mut Ctx, out: &Path) -> Result<()> {
    let src = source(ctx)?;
    let keep = plan_for(ctx)?;
    fs::create_dir_all(out.parent().expect("has a parent")).map_err(|e| e.to_string())?;
    // Into a temporary file first: a render that is stopped halfway leaves the last good
    // one in place, not a file no player opens.
    let ext = out.extension().unwrap_or_default().to_string_lossy();
    let part = out.with_extension(format!("part.{ext}"));
    let cuts = load(&ctx.dir)?;
    let picture = picture(ctx)?;
    let muted = muted(&cuts);
    if let Err(e) = concat(ctx, &src, picture, &keep, &part, &muted, cuts.loudness) {
        let _ = fs::remove_file(&part);
        return Err(e);
    }
    fs::rename(&part, out).map_err(|e| format!("{}: {e}", out.display()))
}

/// `ranges` of `src` joined, with a short fade at each join, to an AAC file: `muted`
/// stretches of the source silent, the whole brought to `loudness` LUFS. With `picture`
/// (the video and its frame rate) the same ranges of it go along.
fn concat(
    ctx: &mut Ctx,
    src: &Path,
    picture: Option<(PathBuf, f64)>,
    ranges: &[Seg],
    out: &Path,
    muted: &[[f64; 2]],
    loudness: Option<f64>,
) -> Result<()> {
    if ranges.is_empty() {
        return Err("nothing left to render".into());
    }
    let n = ranges.len();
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
        "[0:a]{quiet}asplit={n}{};\n",
        (0..n).map(|i| format!("[i{i}]")).collect::<String>()
    );
    for (i, r) in ranges.iter().enumerate() {
        let len = (r.end - r.start) / r.speed;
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
    // loudnorm works at 192 kHz and leaves its output there.
    let level = loudness.map_or(String::new(), |l| {
        format!(",loudnorm=I={l:.1}:TP=-1.5:LRA=11,aresample=48000")
    });
    if let Some((_, fps)) = &picture {
        // ponytail: one decode split n ways, like the sound. If a long stream with very many
        // cuts runs out of memory, render it in batches and join those.
        graph.push_str(&format!(
            "[1:v]split={n}{};\n",
            (0..n).map(|i| format!("[p{i}]")).collect::<String>()
        ));
        for (i, r) in ranges.iter().enumerate() {
            graph.push_str(&format!(
                "[p{i}]trim=start={:.3}:end={:.3},setpts=(PTS-STARTPTS)/{:.3}[v{i}];\n",
                r.start, r.end, r.speed
            ));
        }
        graph.push_str(&format!(
            "{}concat=n={n}:v=1:a=1[cv][ca];\n[cv]fps={fps:.3}[video];\n[ca]anull{level}[out]\n",
            (0..n).map(|i| format!("[v{i}][k{i}]")).collect::<String>()
        ));
    } else {
        graph.push_str(&format!(
            "{}concat=n={n}:v=0:a=1{level}[out]\n",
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
    args.extend(
        [
            "-map",
            "[out]",
            "-c:a",
            "aac",
            "-b:a",
            "192k",
            "-movflags",
            "+faststart",
        ]
        .map(OsString::from),
    );
    args.push(out.into());
    let r = tool::ffmpeg(ctx, args, total).map(drop);
    ctx.end();
    r
}

/// ffmpeg's silencedetect over the speech (the voice alone with `post.clean`), or the stretch
/// `within` of it: the pauses at least `min_s` long, in source seconds.
fn detect(
    ctx: &mut Ctx,
    min_s: f64,
    noise_db: f64,
    within: Option<[f64; 2]>,
) -> Result<Vec<[f64; 2]>> {
    source(ctx)?;
    let src = ctx.speech();
    ctx.begin_task("pauses", ctx.derived("logs/edit.log"));
    let mut args: Vec<OsString> = Vec::new();
    let offset = within.map_or(0.0, |w| w[0]);
    if let Some(w) = within {
        args.extend([
            "-ss".into(),
            format!("{:.3}", w[0]).into(),
            "-t".into(),
            format!("{:.3}", w[1] - w[0]).into(),
        ]);
    }
    args.extend::<[OsString; 7]>([
        "-i".into(),
        src.into(),
        "-af".into(),
        format!("silencedetect=noise={noise_db}dB:d={min_s}").into(),
        "-f".into(),
        "null".into(),
        "-".into(),
    ]);
    let total = within.map_or(duration(ctx)?, |w| w[1] - w[0]);
    let log = tool::ffmpeg(ctx, args, total);
    ctx.end();
    Ok(detected(&log?)
        .into_iter()
        .map(|p| [p[0] + offset, p[1] + offset])
        .collect())
}

/// The pauses between the speech the cuts in `removed` left, from the start to `duration`.
/// Breath and noise are part of a pause, and so is a cut inside one.
pub fn gaps(chunks: &[Chunk], removed: &[[f64; 2]], duration: f64) -> Vec<[f64; 2]> {
    let mut gaps = Vec::new();
    let mut at = 0.0;
    // Lines heard past the recording's end (see [`hear_file`]) lie in no pause of it.
    for c in chunks
        .iter()
        .filter(|c| !c.is_noise() && c.start < duration)
    {
        // The parts of the chunk no cut took: a cut by times can take half a chunk.
        let mut from = c.start;
        for r in removed.iter().filter(|r| r[1] > c.start && r[0] < c.end) {
            if r[0] > from {
                gaps.push([at, from]);
                at = r[0];
            }
            from = from.max(r[1]);
        }
        if from < c.end {
            gaps.push([at, from]);
            at = c.end;
        }
    }
    gaps.push([at, duration]);
    gaps
}

/// silencedetect's `silence_start: a` ... `silence_end: b` pairs.
fn detected(log: &str) -> Vec<[f64; 2]> {
    let mut out = Vec::new();
    let mut start = None;
    for line in log.lines() {
        let num = |key: &str| {
            let rest = &line[line.find(key)? + key.len()..];
            rest.split_whitespace().next()?.parse::<f64>().ok()
        };
        if let Some(t) = num("silence_start: ") {
            start = Some(t);
        } else if let (Some(a), Some(b)) = (start, num("silence_end: ")) {
            out.push([a, b]);
            start = None;
        }
    }
    out
}

/// Cuts that save less than this are not worth a join.
const MIN_SAVE_S: f64 = 0.1;

/// The middle of a pause longer than `max_s`, less what `removed` already took of it: the
/// first and the last `max_s / 2` of what is left stay.
fn middle(gap: [f64; 2], removed: &[[f64; 2]], max_s: f64) -> Vec<[f64; 2]> {
    let ms = |t: f64| (t * 1000.0).round() / 1000.0;
    let quiet = kept_in(gap, removed);
    let total: f64 = quiet.iter().map(|q| q[1] - q[0]).sum();
    let mut out = Vec::new();
    if total - max_s < MIN_SAVE_S {
        return out;
    }
    // Positions along the quiet that is left, as if the cuts were already closed.
    let (from, to) = (max_s / 2.0, total - max_s / 2.0);
    let mut at = 0.0;
    for q in quiet {
        let len = q[1] - q[0];
        let (a, b) = (from.max(at), to.min(at + len));
        if b > a {
            out.push([ms(q[0] + a - at), ms(q[0] + b - at)]);
        }
        at += len;
    }
    out
}

/// The sounds between pauses, from `start` to `end`.
fn voiced(pauses: &[[f64; 2]], start: f64, end: f64) -> Vec<[f64; 2]> {
    let mut out = Vec::new();
    let mut at = start;
    let duration = end;
    for p in pauses {
        if p[0] - at >= CHUNK_MIN_S {
            out.push([at, p[0]]);
        }
        at = p[1];
    }
    if duration - at >= CHUNK_MIN_S {
        out.push([at, duration]);
    }
    out
}

/// `derived/chunks.json`, made on first use (or `redo`): ~5x faster than real time on the
/// GPU with Whisper large-v3.
pub fn chunks(ctx: &mut Ctx, redo: bool) -> Result<Chunks> {
    let path = ctx.derived(CHUNKS);
    if path.exists() && !redo {
        return read_json(&path);
    }
    let pauses = detect(ctx, CHUNK_GAP_S, CHUNK_NOISE_DB, None)?;
    let spans = voiced(&pauses, 0.0, duration(ctx)?);
    let mut all = transcribe(ctx, &spans, true)?;
    fix_terms(ctx, &mut all.chunks)?;
    all.terms = terms_key(ctx);
    save_lines(ctx, &all)?;
    Ok(all)
}

/// What Fix terms reads the lines with, as a short mark; empty when it is off.
fn terms_key(ctx: &Ctx) -> String {
    use std::hash::{DefaultHasher, Hash, Hasher};
    if !ctx.config.post.correct {
        return String::new();
    }
    let mut h = DefaultHasher::new();
    ac_post::terms_key(ctx).hash(&mut h);
    format!("{:016x}", h.finish())
}

/// Fix terms (`post.correct`) over all the lines, when they were not yet read with these
/// terms and this model: for lines from before it reached them, new terms, another model.
pub fn terms(ctx: &mut Ctx) -> Result<()> {
    let key = terms_key(ctx);
    let mut all = chunks(ctx, false)?;
    if key.is_empty() || all.terms == key {
        return Ok(());
    }
    fix_terms(ctx, &mut all.chunks)?;
    all.terms = key;
    save_lines(ctx, &all)
}

/// Fix terms on `lines`, as stage `correct` does it on the pipeline's transcript: a word
/// that sounds like one of the project's terms is that term where the sentence says so.
/// Each fix is kept with the spelling findings, corrected, to see and to put back.
fn fix_terms(ctx: &mut Ctx, lines: &mut [Chunk]) -> Result<()> {
    if !ctx.config.post.correct {
        return Ok(());
    }
    let mut words = Words {
        language: String::new(),
        model: String::new(),
        segments: lines.iter().map(|c| sentence(c, None)).collect(),
    };
    let fixed = take_terms(lines, &ac_post::fix_terms(ctx, &mut words)?);
    crate::spell::term_fixes(&ctx.dir, &fixed)
}

/// Writes the terms Fix terms chose into the lines: for each, when the word starts, what it
/// read and what it reads now.
fn take_terms(lines: &mut [Chunk], fixes: &[ac_post::Correction]) -> Vec<(f64, String, String)> {
    let mut fixed = Vec::new();
    for f in fixes {
        let at = lines.iter_mut().find_map(|c| {
            let i = c.words.iter().position(|w| w.s == f.t)?;
            Some((c, i))
        });
        if let Some((line, i)) = at {
            let (from, to) = (ac_post::bare(&f.from), ac_post::bare(&f.to));
            crate::spell::rewrite(line, i, to);
            fixed.push((f.t, from.to_owned(), to.to_owned()));
        }
    }
    fixed
}

/// Writes the lines, and the transcript files from them.
pub fn save_lines(ctx: &mut Ctx, all: &Chunks) -> Result<()> {
    write_json(&ctx.derived(CHUNKS), all)?;
    transcript(ctx).map(drop)
}

/// Writes a line as the owner typed it: in the lines, and so in every file written from
/// them (see [`transcript`]). Words that stay keep their times; a word written over another
/// takes its time, and a word written in takes the room between its neighbours.
pub fn rewrite_line(ctx: &mut Ctx, n: usize, text: &str) -> Result<()> {
    let path = ctx.derived(CHUNKS);
    let mut lines: Chunks = read_json(&path)?;
    let chunk = n
        .checked_sub(1)
        .and_then(|i| lines.chunks.get_mut(i))
        .ok_or("no such line")?;
    let tokens: Vec<&str> = text.split_whitespace().collect();
    // No words left: nothing was said there. The line stays in its place, as noise.
    chunk.words = if tokens.is_empty() {
        Vec::new()
    } else {
        retime(chunk, &tokens)
    };
    chunk.text = tokens.join(" ");
    write_json(&path, &lines)?;
    transcript(ctx).map(drop)
}

/// A word written in is heard for at least this long, or its neighbours make room.
const MIN_WORD_S: f64 = 0.12;

/// The words of `tokens` on the times of the line's words.
fn retime(chunk: &Chunk, tokens: &[&str]) -> Vec<ChunkWord> {
    let key = |w: &str| ac_post::bare(w).to_lowercase();
    let old = &chunk.words;
    // Longest run of words the two share, in order: `keep[j]` is the old word of token j.
    let (a, b) = (old.len(), tokens.len());
    let mut lcs = vec![vec![0u32; b + 1]; a + 1];
    for i in (0..a).rev() {
        for j in (0..b).rev() {
            lcs[i][j] = if key(&old[i].w) == key(tokens[j]) {
                lcs[i + 1][j + 1] + 1
            } else {
                lcs[i + 1][j].max(lcs[i][j + 1])
            };
        }
    }
    let mut keep = vec![None; b];
    let (mut i, mut j) = (0, 0);
    while i < a && j < b {
        if key(&old[i].w) == key(tokens[j]) {
            keep[j] = Some(i);
            (i, j) = (i + 1, j + 1);
        } else if lcs[i + 1][j] >= lcs[i][j + 1] {
            i += 1;
        } else {
            j += 1;
        }
    }
    let mut out: Vec<ChunkWord> = Vec::with_capacity(b);
    let mut j = 0;
    while j < b {
        if let Some(i) = keep[j] {
            out.push(ChunkWord {
                w: tokens[j].to_owned(),
                ..old[i].clone()
            });
            j += 1;
            continue;
        }
        // A run of typed words: over the old words between the kept ones around it, or
        // with none there, in the room between those.
        let end = (j..b).find(|&k| keep[k].is_some()).unwrap_or(b);
        let before = j.checked_sub(1).and_then(|k| keep[k]);
        let after = keep.get(end).copied().flatten();
        let first = before.map_or(0, |i| i + 1);
        let last = after.unwrap_or(a);
        let (from, to) = if first < last {
            (old[first].s, old[last - 1].e)
        } else {
            (
                before.map_or(chunk.start, |i| old[i].e),
                after.map_or(chunk.end, |i| old[i].s),
            )
        };
        // Words written in where the neighbours leave no room for them: the neighbours
        // share theirs, each word of the group as long as its letters.
        let tight = first >= last && to - from < MIN_WORD_S * (end - j) as f64;
        let (lo, hi, from, to) = if tight {
            if before.is_some() {
                out.pop();
            }
            (
                j - usize::from(before.is_some()),
                end + usize::from(after.is_some()),
                before.map_or(from, |i| old[i].s),
                after.map_or(to, |i| old[i].e),
            )
        } else {
            (j, end, from, to)
        };
        let run = &tokens[lo..hi];
        let all: usize = run.iter().map(|t| t.chars().count()).sum();
        let mut at = from;
        for t in run {
            let len = (to - from).max(0.0) * t.chars().count() as f64 / all.max(1) as f64;
            out.push(ChunkWord {
                w: (*t).to_owned(),
                s: crate::round_ms(at),
                e: crate::round_ms(at + len),
                p: 1.0,
            });
            at += len;
        }
        j = hi;
    }
    out
}

/// Writes the transcript from the lines: `words.json`, `transcript.srt` and
/// `transcript.txt`, then the index and the library. Each line is a sentence of it, with
/// every attempt at a sentence (the times are the source's, whatever the edit cuts).
/// Nothing from privacy or redacted ranges. True when the files changed; a project without
/// lines keeps the transcript the pipeline wrote.
pub fn transcript(ctx: &mut Ctx) -> Result<bool> {
    let Ok(lines) = read_json::<Chunks>(&ctx.derived(CHUNKS)) else {
        return Ok(false);
    };
    let old: Option<Words> = read_json(&ctx.derived("words.json")).ok();
    let mut hidden = ctx.privacy(duration(ctx)?);
    if let Ok(segs) = read_json::<Segments>(&ctx.derived("segments.json")) {
        let redacted = segs
            .segments
            .iter()
            .filter(|s| s.kind == SegmentKind::Redacted);
        hidden.extend(redacted.map(|s| (s.start, s.end)));
    }
    let words = ac_post::without(sentences(&lines, old.as_ref()), &hidden);
    let json = |w: &Words| serde_json::to_value(w).ok();
    if old.as_ref().and_then(json) == json(&words) {
        return Ok(false);
    }
    ac_post::write_outputs(ctx, &words)?;
    ac_post::reindex(ctx)?;
    Ok(true)
}

/// The lines as a transcript. What the pipeline found for a sentence (its emotion, how it
/// sounds) goes to the lines said then: to each, the sentence it shares most time with.
fn sentences(lines: &Chunks, old: Option<&Words>) -> Words {
    let segments = lines
        .chunks
        .iter()
        .filter(|c| !c.is_noise() && !c.text.trim().is_empty())
        .map(|c| {
            let then = old
                .into_iter()
                .flat_map(|o| &o.segments)
                .map(|s| (s.end.min(c.end) - s.start.max(c.start), s))
                .filter(|(shared, _)| *shared > 0.0)
                .max_by(|a, b| a.0.total_cmp(&b.0))
                .map(|(_, s)| s);
            sentence(c, then)
        })
        .collect();
    Words {
        language: lines.language.clone(),
        model: lines.model.clone(),
        segments,
    }
}

/// A line as a sentence of the transcript, with what was found for sentence `then`.
fn sentence(c: &Chunk, then: Option<&Sentence>) -> Sentence {
    Sentence {
        start: c.start,
        end: c.end,
        text: c.text.trim().to_owned(),
        words: c
            .words
            .iter()
            .map(|w| Word {
                w: w.w.clone(),
                start: w.s,
                end: w.e,
                p: Some(w.p),
            })
            .collect(),
        emotion: then.and_then(|s| s.emotion.clone()),
        voice: then.and_then(|s| s.voice.clone()),
    }
}

/// Pauses at least this long and this quiet split a chunk again (`edit split`): a speaker
/// who restarts without stopping still draws breath.
const SPLIT_GAP_S: f64 = 0.08;
const SPLIT_NOISE_DB: f64 = -45.0;

/// Splits chunk `n` (from 1) at its short pauses, transcribing each part on its own, for a
/// retake that starts inside a chunk. Later chunks are numbered on; cuts are times, so
/// they stay. Returns the new chunks' numbers.
pub fn split(ctx: &mut Ctx, n: usize) -> Result<std::ops::RangeInclusive<usize>> {
    let mut all = chunks(ctx, false)?;
    chunk_number(&format!("C{n}"), &all.chunks)?;
    let c = all.chunks[n - 1].clone();
    let pauses = detect(ctx, SPLIT_GAP_S, SPLIT_NOISE_DB, Some([c.start, c.end]))?;
    let spans = voiced(&pauses, c.start, c.end);
    if spans.len() < 2 {
        return Err(format!("C{n} has no pause inside to split at"));
    }
    let mut parts = transcribe(ctx, &spans, false)?.chunks;
    fix_terms(ctx, &mut parts)?;
    let count = parts.len();
    all.chunks.splice(n - 1..n, parts);
    save_lines(ctx, &all)?;
    Ok(n..=n + count - 1)
}

/// The words of a sound laid on the timeline, written into the transcript at the seconds it
/// plays (`at`, of the recording, past its end too): `file` from its second `from`. The
/// lines that were there are replaced, every other line stays. Returns how many came.
pub fn hear_file(
    ctx: &mut Ctx,
    file: &Path,
    from: f64,
    at: [f64; 2],
    clip: Option<&str>,
) -> Result<usize> {
    let mut all = chunks(ctx, false)?;
    let length = at[1] - at[0];
    if length < CHUNK_MIN_S {
        return Err("too short to hear".into());
    }
    let wav = ctx.derived("heard.wav");
    ctx.begin_task("pauses", ctx.derived("logs/edit.log"));
    let (ss, t) = (format!("{from:.3}"), format!("{length:.3}"));
    let mut args: Vec<OsString> = vec!["-ss".into(), ss.into(), "-t".into(), t.into()];
    args.extend(["-i".into(), file.into()]);
    args.extend(["-vn", "-ac", "1", "-ar", "16000"].map(OsString::from));
    args.extend(["-y".into(), wav.clone().into()]);
    let cut = tool::ffmpeg(ctx, args, length);
    let quiet = cut.and_then(|_| {
        let filter = format!("silencedetect=noise={CHUNK_NOISE_DB}dB:d={CHUNK_GAP_S}");
        let mut args: Vec<OsString> = vec!["-i".into(), wav.clone().into(), "-af".into()];
        args.extend([filter.into(), "-f".into(), "null".into(), "-".into()]);
        tool::ffmpeg(ctx, args, length)
    });
    ctx.end();
    let spans = voiced(&detected(&quiet?), 0.0, length);
    let heard = if spans.is_empty() {
        Ok(Vec::new())
    } else {
        transcribe_in(ctx, &wav, Vec::new(), &spans, false).map(|c| c.chunks)
    };
    let _ = fs::remove_file(&wav);
    let mut parts = heard?;
    fix_terms(ctx, &mut parts)?;
    for c in &mut parts {
        (c.start, c.end) = (c.start + at[0], c.end + at[0]);
        for w in &mut c.words {
            (w.s, w.e) = (w.s + at[0], w.e + at[0]);
        }
        c.heard = clip.map(|id| Heard {
            clip: id.to_owned(),
            offset: at[0] - from,
            from,
            to: from + length,
        });
    }
    let count = parts.len();
    all.chunks.retain(|c| {
        let middle = (c.start + c.end) / 2.0;
        middle < at[0] || middle >= at[1]
    });
    all.chunks.extend(parts);
    all.chunks.sort_by(|a, b| a.start.total_cmp(&b.start));
    save_lines(ctx, &all)?;
    Ok(count)
}

/// Hears the speech from `span[0]` to `span[1]` again, widened to whole lines, with its
/// pauses found afresh: for a stretch a model got wrong, or to try another model on it (the
/// one `ctx` names). Later chunks are numbered on; cuts are times, so they stay. Returns how
/// many lines the stretch has now.
pub fn rehear(ctx: &mut Ctx, span: [f64; 2]) -> Result<usize> {
    let mut all = chunks(ctx, false)?;
    let c = &all.chunks;
    // The lines the stretch touches: none when it lies in a pause.
    let first = c.iter().position(|c| c.end > span[0]).unwrap_or(c.len());
    let last = c
        .iter()
        .rposition(|c| c.start < span[1])
        .map_or(0, |i| i + 1);
    let last = last.max(first);
    let (mut a, mut b) = (span[0].max(0.0), span[1].min(duration(ctx)?));
    if first < last {
        (a, b) = (a.min(c[first].start), b.max(c[last - 1].end));
    }
    if b - a < CHUNK_MIN_S {
        return Err("too short a stretch to hear".into());
    }
    let pauses = detect(ctx, CHUNK_GAP_S, CHUNK_NOISE_DB, Some([a, b]))?;
    let spans = voiced(&pauses, a, b);
    if spans.is_empty() {
        return Err("nothing but silence there".into());
    }
    let mut parts = transcribe(ctx, &spans, false)?.chunks;
    fix_terms(ctx, &mut parts)?;
    let count = parts.len();
    all.chunks.splice(first..last, parts);
    save_lines(ctx, &all)?;
    Ok(count)
}

fn backend(ctx: &Ctx) -> &'static str {
    match ctx.config.post.transcriber {
        ac_core::config::Transcriber::Groq => "groq",
        _ => "faster-whisper",
    }
}

/// Whether the chunks are missing or were made from other audio, or by another model or
/// language, than the project has now.
pub fn chunks_stale(ctx: &Ctx) -> bool {
    let path = ctx.derived(CHUNKS);
    let Ok(have) = read_json::<Chunks>(&path) else {
        return true;
    };
    let time = |p: PathBuf| fs::metadata(p).and_then(|m| m.modified()).ok();
    let model = match backend(ctx) {
        "groq" => format!("groq:{}", ctx.whisper_model()),
        _ => ctx.whisper_model().to_owned(),
    };
    have.model != model
        || (ctx.language() != "auto" && have.language != ctx.language())
        || time(ctx.speech()) > time(path)
}

/// Each span of the source transcribed on its own (transcribe.py --chunks). With `resume`
/// the spans heard are kept in `derived/chunks.part.jsonl` as they come, so a run that was
/// stopped goes on from there (as long as the audio, the model and the language are the same).
fn transcribe(ctx: &mut Ctx, spans: &[[f64; 2]], resume: bool) -> Result<Chunks> {
    let speech = ctx.speech();
    let mute = ac_post::mute(ctx)?;
    transcribe_in(ctx, &speech, mute, spans, resume)
}

/// [`transcribe`] of any sound file, its times that file's own.
fn transcribe_in(
    ctx: &mut Ctx,
    speech: &Path,
    mute: Vec<OsString>,
    spans: &[[f64; 2]],
    resume: bool,
) -> Result<Chunks> {
    let tasks = ctx.derived("chunks.tasks.json");
    let out = ctx.derived("chunks.out.json");
    let part = ctx.derived("chunks.part.jsonl");
    write_json(&tasks, &serde_json::json!({ "chunks": spans }))?;
    let script = tool::write_helpers(&ctx.home)?.join("transcribe.py");
    let python = ctx.home.python(&ctx.config.paths.python);
    let models = ctx.home.models_dir();
    let mut args: Vec<OsString> = vec![
        script.into(),
        "--backend".into(),
        backend(ctx).into(),
        "--chunks".into(),
        tasks.clone().into(),
        "--model".into(),
        ctx.whisper_model().into(),
        "--compute".into(),
        ctx.config.post.whisper_compute_type.clone().into(),
        "--language".into(),
        ctx.language().into(),
        "--in".into(),
        speech.into(),
        "--out".into(),
        out.clone().into(),
    ];
    if models.exists() {
        args.extend(["--models".into(), models.into()]);
    }
    args.extend(mute);
    if resume {
        let audio = fs::metadata(ctx.speech()).ok();
        let key = format!(
            "{} {} {} {} {:?}",
            backend(ctx),
            ctx.whisper_model(),
            ctx.language(),
            audio.as_ref().map_or(0, fs::Metadata::len),
            audio.and_then(|m| m.modified().ok()),
        );
        args.extend([
            "--resume".into(),
            part.clone().into(),
            "--resume-key".into(),
            key.into(),
        ]);
    }
    ctx.begin_task("chunks", ctx.derived("logs/edit.log"));
    let r = tool::run_lines(ctx, &python.to_string_lossy(), args, |line| {
        if let Some(f) = line
            .strip_prefix("progress ")
            .and_then(|f| f.trim().parse().ok())
        {
            ctx.set_progress(f);
        }
    });
    ctx.end();
    let found = r.and_then(|()| read_json(&out));
    let _ = fs::remove_file(&tasks);
    let _ = fs::remove_file(&out);
    if resume && found.is_ok() {
        let _ = fs::remove_file(&part);
    }
    found
}

/// The speech chunks still in the edit, with their numbers (from 1).
fn kept_chunks<'a>(chunks: &'a [Chunk], removed: &[[f64; 2]]) -> Vec<(usize, &'a Chunk)> {
    chunks
        .iter()
        .enumerate()
        .filter(|(_, c)| !c.is_noise() && !inside((c.start + c.end) / 2.0, removed))
        .map(|(i, c)| (i + 1, c))
        .collect()
}

/// The edit as it stands, one chunk a line: `C12 7:18.0 text`, and `(p.31)` before the
/// text of a chunk Whisper was unsure of (often a mumble).
pub fn text(chunks: &[Chunk], removed: &[[f64; 2]], from: usize, to: usize) -> String {
    let mut out = String::new();
    for (n, c) in kept_chunks(chunks, removed) {
        if n < from || n > to {
            continue;
        }
        let unsure = if c.p < MUMBLE_P {
            format!(" (p{:.2})", c.p).replace("p0.", "p.")
        } else {
            String::new()
        };
        out.push_str(&format!(
            "C{n} {}{unsure} {}\n",
            clock(c.start),
            c.text.trim()
        ));
    }
    out
}

/// Lowercase, no punctuation; Devanagari spelt loosely (no nukta, chandrabindu as
/// anusvara), since Whisper writes the same word both ways (जहां, जहाँ).
fn norm(word: &str) -> String {
    word.chars()
        .filter(|c| c.is_alphanumeric() || ('\u{900}'..='\u{97f}').contains(c))
        .filter(|c| !matches!(c, '\u{964}' | '\u{965}' | '\u{93c}'))
        .map(|c| if c == '\u{901}' { '\u{902}' } else { c })
        .flat_map(char::to_lowercase)
        .collect()
}

/// 2 * LCS / (|a| + |b|), with `same` deciding when two items match.
fn ratio<T>(a: &[T], b: &[T], same: impl Fn(&T, &T) -> bool) -> f64 {
    let mut prev = vec![0usize; b.len() + 1];
    for x in a {
        let mut row = vec![0usize; b.len() + 1];
        for (j, y) in b.iter().enumerate() {
            row[j + 1] = if same(x, y) {
                prev[j] + 1
            } else {
                row[j].max(prev[j + 1])
            };
        }
        prev = row;
    }
    2.0 * prev[b.len()] as f64 / (a.len() + b.len()).max(1) as f64
}

fn alike(a: &String, b: &String) -> bool {
    if a == b {
        return true;
    }
    let (x, y): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    x.len() > 2 && y.len() > 2 && ratio(&x, &y, |p, q| p == q) >= WORD_MIN_RATIO
}

fn words_of(text: &str) -> Vec<String> {
    text.split_whitespace()
        .map(norm)
        .filter(|w| !w.is_empty())
        .collect()
}

/// Whether `later` starts the way `earlier` does: the first words agree and the opening
/// words mostly do.
fn starts_like(earlier: &[String], later: &[String]) -> bool {
    if earlier.len() < 2 || later.len() < 2 || !alike(&earlier[0], &later[0]) {
        return false;
    }
    let n = RETAKE_LOOK.min(earlier.len()).min(later.len());
    ratio(&earlier[..n], &later[..n], alike) >= RETAKE_MIN_RATIO
}

/// Whether `earlier` is a false start of `next`, the chunk right after it: one or two words
/// ("लेकिन" before "लेकिन फिर", "इस बार" before "इस बात का एक और पक्ष है").
// ponytail: only the first word is compared, so two short sentences that open with the same
// word are listed too; they are candidates to judge, compare more words if that gets noisy.
fn false_start(earlier: &[String], next: &[String]) -> bool {
    matches!(earlier.len(), 1 | 2) && next.first().is_some_and(|w| alike(&earlier[0], w))
}

/// A sentence (or part of one) said again: cutting chunks `first..=last` keeps the later
/// take, which starts at chunk `keep`.
#[derive(Debug, Serialize)]
pub struct Retake {
    pub first: usize,
    pub last: usize,
    pub keep: usize,
    /// `retake`, or `false_start` for a word or two before the chunk that starts with them.
    pub kind: &'static str,
}

/// Places where the speaker starts again the way an earlier chunk started: each cut runs
/// from that chunk to just before the latest chunk within [`RETAKE_WINDOW_S`] that starts
/// like it (a sentence tried three times loses the first two), and one or two words said
/// before the chunk that starts with them. Chunks already cut are skipped. Candidates for a person or a model to confirm, not cuts.
pub fn retakes(chunks: &[Chunk], removed: &[[f64; 2]]) -> Vec<Retake> {
    let kept = kept_chunks(chunks, removed);
    let words: Vec<Vec<String>> = kept.iter().map(|(_, c)| words_of(&c.text)).collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < kept.len() {
        let later = (i + 1..kept.len())
            .take_while(|&j| kept[j].1.start - kept[i].1.start <= RETAKE_WINDOW_S)
            .filter(|&j| {
                starts_like(&words[i], &words[j])
                    || (j == i + 1 && false_start(&words[i], &words[j]))
            })
            .last();
        match later {
            Some(j) => {
                out.push(Retake {
                    first: kept[i].0,
                    last: kept[j - 1].0,
                    keep: kept[j].0,
                    kind: if j == i + 1 && words[i].len() <= 2 {
                        "false_start"
                    } else {
                        "retake"
                    },
                });
                i = j;
            }
            None => i += 1,
        }
    }
    out
}

/// Short chunks Whisper was unsure of: often a mumble or a sound to cut.
pub fn mumbles(chunks: &[Chunk], removed: &[[f64; 2]]) -> Vec<usize> {
    kept_chunks(chunks, removed)
        .into_iter()
        .filter(|(_, c)| c.p < MUMBLE_P && words_of(&c.text).len() <= 2)
        .map(|(n, _)| n)
        .collect()
}

/// Words that say "take it again": a chunk of nothing else is a cue to cut.
const CUES: [&str; 6] = ["दोबारा", "दुबारा", "again", "retake", "फिरसे", "onemoretime"];

/// Chunks that only say "again" ("दुबारा, दुबारा").
pub fn cues(chunks: &[Chunk], removed: &[[f64; 2]]) -> Vec<usize> {
    kept_chunks(chunks, removed)
        .into_iter()
        .filter(|(_, c)| {
            let w = words_of(&c.text);
            !w.is_empty()
                && (w.iter().all(|w| CUES.contains(&w.as_str()))
                    || CUES.contains(&w.concat().as_str()))
        })
        .map(|(n, _)| n)
        .collect()
}

/// Chunks spoken at under [`SLOW_RATIO`] of the usual letters a second: Whisper may have
/// left speech out of them.
pub fn slow(chunks: &[Chunk], removed: &[[f64; 2]]) -> Vec<usize> {
    let kept = kept_chunks(chunks, removed);
    let rate = |c: &Chunk| words_of(&c.text).concat().chars().count() as f64 / (c.end - c.start);
    let mut rates: Vec<f64> = kept.iter().map(|(_, c)| rate(c)).collect();
    rates.sort_by(f64::total_cmp);
    let Some(median) = rates.get(rates.len() / 2) else {
        return Vec::new();
    };
    kept.into_iter()
        .filter(|(_, c)| c.end - c.start >= SLOW_MIN_S && rate(c) < SLOW_RATIO * median)
        .map(|(n, _)| n)
        .collect()
}

const SLOW_RATIO: f64 = 0.6;
const SLOW_MIN_S: f64 = 1.5;

/// A word Whisper was unsure of.
#[derive(Debug, Serialize)]
pub struct Unsure {
    /// `S12.3`: segment and word, from 1.
    pub at: String,
    pub start: f64,
    pub p: f64,
    pub word: String,
    pub sentence: String,
}

/// Words with confidence under `below`, in time order.
pub fn unsure(words: &Words, below: f64) -> Vec<Unsure> {
    let mut out = Vec::new();
    for (i, s) in words.segments.iter().enumerate() {
        for (k, w) in s.words.iter().enumerate() {
            if let Some(p) = w.p.filter(|p| *p < below) {
                out.push(Unsure {
                    at: format!("S{}.{}", i + 1, k + 1),
                    start: w.start,
                    p,
                    word: w.w.trim().to_owned(),
                    sentence: s.text.trim().to_owned(),
                });
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_rewritten_line_keeps_the_times_of_the_words_that_stay() {
        let w = |w: &str, s: f64, e: f64| ChunkWord {
            w: w.into(),
            s,
            e,
            p: 0.5,
        };
        let chunk = Chunk {
            start: 10.0,
            end: 14.0,
            text: "so we rite a pauser today".into(),
            p: 0.9,
            no_speech: 0.0,
            db: 0.0,
            words: vec![
                w("so", 10.0, 10.2),
                w("we", 10.3, 10.5),
                w("rite", 10.6, 11.0),
                w("a", 11.1, 11.2),
                w("pauser", 11.3, 12.0),
                w("today", 13.0, 13.5),
            ],
            heard: None,
        };
        // Two words written over others; "parser in Rust" shares the time of the one it replaces.
        let got = retime(
            &chunk,
            &"So we write a parser in Rust today."
                .split(' ')
                .collect::<Vec<_>>(),
        );
        let at = |i: usize| (got[i].w.as_str(), got[i].s, got[i].e);
        assert_eq!(at(0), ("So", 10.0, 10.2));
        assert_eq!(at(2), ("write", 10.6, 11.0));
        assert_eq!(at(4), ("parser", 11.3, 11.65));
        assert_eq!(at(5), ("in", 11.65, 11.767));
        assert_eq!(at(6), ("Rust", 11.767, 12.0));
        assert_eq!(at(7), ("today.", 13.0, 13.5));
        assert_eq!((got[2].p, got[0].p), (1.0, 0.5));
        // A missed word written in between two that touch: the three share the time.
        let got = retime(
            &chunk,
            &"so we rite a pauser just today"
                .split(' ')
                .collect::<Vec<_>>(),
        );
        let at = |i: usize| (got[i].w.as_str(), got[i].s, got[i].e);
        assert_eq!(at(3), ("a", 11.1, 11.2));
        assert_eq!(at(5), ("just", 12.0, 13.0)); // there was room: it takes it
        let got = retime(
            &chunk,
            &"so we rite a new pauser today"
                .split(' ')
                .collect::<Vec<_>>(),
        );
        let at = |i: usize| (got[i].w.as_str(), got[i].s, got[i].e);
        assert_eq!(at(3), ("a", 11.1, 11.19));
        assert_eq!(at(4), ("new", 11.19, 11.46));
        assert_eq!(at(5), ("pauser", 11.46, 12.0));
        // A line without words (older files) gets them across its length.
        let bare = Chunk {
            words: Vec::new(),
            ..chunk
        };
        let got = retime(&bare, &["ab", "cd"]);
        assert_eq!((got[0].s, got[0].e, got[1].e), (10.0, 12.0, 14.0));
    }

    use serde_json::json;

    /// Chunks 1 s long, 1 s apart; a text ending in `?` is unsure, one starting with `~`
    /// is noise, one starting with `!` scores as no speech but is loud (a short real word).
    fn chunks(texts: &[&str]) -> Vec<Chunk> {
        texts
            .iter()
            .enumerate()
            .map(|(i, t)| Chunk {
                start: 2.0 * i as f64 + 1.0,
                end: 2.0 * i as f64 + 2.0,
                text: t.trim_start_matches(['~', '!']).into(),
                p: if t.ends_with('?') { 0.2 } else { 0.9 },
                no_speech: if t.starts_with(['~', '!']) { 0.9 } else { 0.1 },
                db: if t.starts_with('~') { -20.0 } else { 0.0 },
                words: Vec::new(),
                heard: None,
            })
            .collect()
    }

    #[test]
    fn kept_is_the_rest_of_removed() {
        let op = |id, ranges: &[[f64; 2]], restore| Op {
            id,
            why: "a".into(),
            ranges: ranges.to_vec(),
            restore,
            mute: false,
        };
        let mut cuts = Cuts {
            schema_version: 1,
            ops: vec![
                op(1, &[[2.0, 3.0], [8.0, 12.0]], false),
                op(2, &[[2.5, 4.0]], false),
            ],
            ..Cuts::default()
        };
        let r = removed(&cuts);
        assert_eq!(r, [[2.0, 4.0], [8.0, 12.0]]);
        assert_eq!(kept(10.0, &r), [[0.0, 2.0], [4.0, 8.0]]);
        // A restore puts back what earlier edits cut; a later cut takes it again.
        cuts.ops.push(op(3, &[[3.0, 9.0]], true));
        assert_eq!(removed(&cuts), [[2.0, 3.0], [9.0, 12.0]]);
        cuts.ops.push(op(4, &[[5.0, 6.0]], false));
        assert_eq!(removed(&cuts), [[2.0, 3.0], [5.0, 6.0], [9.0, 12.0]]);
        // A silenced stretch stays in.
        cuts.ops.push(Op {
            mute: true,
            ..op(5, &[[0.5, 1.0], [0.8, 1.5]], false)
        });
        assert_eq!(removed(&cuts).len(), 3);
        assert_eq!(muted(&cuts), [[0.5, 1.5]]);
    }

    #[test]
    fn ranges_from_times_and_chunks() {
        let c = chunks(&["a", "b", "c"]);
        assert_eq!(
            parse_range("7:18.5-7:20", &c, 900.0).unwrap(),
            [438.5, 440.0]
        );
        // C2 runs from just before it to just before C3; the last runs to the end.
        assert_eq!(parse_range("C2", &c, 900.0).unwrap(), [2.9, 4.9]);
        assert_eq!(parse_range("C1-C3", &c, 7.0).unwrap(), [0.9, 7.0]);
        assert!(parse_range("C4", &c, 900.0).is_err());
        assert!(parse_range("C3-C2", &c, 900.0).is_err());
        assert!(parse_range("5-4", &c, 900.0).is_err());
        assert_eq!(clock(438.25), "7:18.3");
        assert_eq!(clock(3725.0), "1:02:05.0");
    }

    #[test]
    fn a_redo_keeps_the_last_take() {
        // The owner's welcome, said four ways; then a stumble and its redo.
        let c = chunks(&[
            "प्रणाम मैं प्रकृति",
            "स्वागत है आपका Saturday Diaries",
            "Episode 8 सागत है आपका",
            "सागत है आपका सैटर्डे डाइरीज के एपिसोड आठ में",
            "उम्मीद है आप सब बहतर होंगे",
            "या फिर...",
            "और",
            "या फिर",
            "उन जीत या हारो को ऐसे पकड़ लेते हैं",
        ]);
        let r = retakes(&c, &[]);
        let got: Vec<(usize, usize, usize)> = r.iter().map(|r| (r.first, r.last, r.keep)).collect();
        assert_eq!(got, [(2, 3, 4), (6, 7, 8)]);
        // Once cut, they are no longer candidates.
        let cut: Vec<[f64; 2]> = r
            .iter()
            .map(|r| chunk_span(&c, r.first, r.last, 100.0))
            .collect();
        assert!(retakes(&c, &cut).is_empty());
        assert_eq!(
            text(&c, &cut, 1, 5),
            "C1 0:01.0 प्रणाम मैं प्रकृति\nC4 0:07.0 सागत है आपका सैटर्डे डाइरीज के एपिसोड आठ में\nC5 0:09.0 उम्मीद है आप सब बहतर होंगे\n"
        );
    }

    #[test]
    fn a_word_or_two_before_the_same_start_is_a_false_start() {
        let c = chunks(&[
            "बहुत...",
            "बहुत बड़ी न सही",
            "लेकिन",
            "लेकिन फिर",
            "इस बार",
            "इस बात का एक और पक्ष है",
            "तो",
            "और यह अलग बात है",
        ]);
        let got: Vec<(usize, usize, usize)> = retakes(&c, &[])
            .iter()
            .map(|r| (r.first, r.last, r.keep))
            .collect();
        assert_eq!(got, [(1, 1, 2), (3, 3, 4), (5, 5, 6)]);
    }

    #[test]
    fn pauses_follow_the_cuts() {
        // Speech at 1-2, 3-4, 5-6, 7-8. With chunk 2 and 3 cut (2.9-6.9) the pause runs from
        // 2 to 7 and 0.6 s of what the cut left of it (2-2.9, 6.9-7) stays.
        let c = chunks(&["a", "b", "c", "d"]);
        let spans = |cuts: &Cuts| -> Vec<(f64, f64, f64)> {
            plan(cuts, &c, 9.0)
                .iter()
                .map(|s| (s.start, s.end, s.speed))
                .collect()
        };
        let mut cuts = Cuts {
            schema_version: 1,
            pause_max_s: Some(0.6),
            ops: vec![Op {
                id: 1,
                why: "retake".into(),
                ranges: vec![chunk_span(&c, 2, 3, 9.0)],
                restore: false,
                mute: false,
            }],
            ..Cuts::default()
        };
        assert_eq!(
            spans(&cuts),
            [
                (0.0, 0.3, 1.0),
                (0.7, 2.3, 1.0),
                (2.7, 2.9, 1.0),
                (6.9, 8.3, 1.0),
                (8.7, 9.0, 1.0)
            ]
        );
        // Played faster, the middle of a pause stays in: 0.4 s of it at 4x.
        cuts.pause_speed = Some(4.0);
        let fast = plan(&cuts, &c, 9.0);
        assert_eq!((fast[1].start, fast[1].end, fast[1].speed), (0.3, 0.7, 4.0));
        // A second of the recording in the edit: cut ones stand where the cut is.
        let two =
            [(0.0, 2.0, 1.0), (4.0, 8.0, 2.0)].map(|(start, end, speed)| Seg { start, end, speed });
        assert_eq!(
            [1.0, 3.0, 6.0, 9.0].map(|t| on_edit(&two, t)),
            [1.0, 2.0, 3.0, 4.0]
        );
        assert!((length(&fast) - (0.3 + 0.1 + 1.6 + 0.1 + 0.2 + 1.4 + 0.1 + 0.3)).abs() < 1e-9);
        // One pause with its own rule: the first stays as recorded.
        cuts.pause_speed = None;
        cuts.pause_overrides = vec![PauseRule {
            at: 0.5,
            max_s: None,
            speed: None,
        }];
        assert_eq!(spans(&cuts)[0], (0.0, 2.3, 1.0));
        // No rule, no pauses cut.
        let plain = Cuts {
            pause_max_s: None,
            pause_overrides: Vec::new(),
            ..cuts
        };
        assert_eq!(spans(&plain), [(0.0, 2.9, 1.0), (6.9, 9.0, 1.0)]);
        // A cut by times through the middle of chunk 2: both halves are speech still.
        assert_eq!(
            gaps(&c, &[[3.4, 3.6]], 9.0),
            [
                [0.0, 1.0],
                [2.0, 3.0],
                [3.4, 3.6],
                [4.0, 5.0],
                [6.0, 7.0],
                [8.0, 9.0]
            ]
        );
    }

    #[test]
    fn cues_and_slow_chunks() {
        let mut c = chunks(&["दुबारा, दुबारा", "फिर से", "एक बात और कहनी है", "again"]);
        assert_eq!(cues(&c, &[]), [1, 2, 4]);
        assert!(slow(&c, &[]).is_empty());
        // Two seconds for two letters: something was left out.
        c[2].end = c[2].start + 2.0;
        c[2].text = "एक".into();
        assert_eq!(slow(&c, &[]), [3]);
    }

    #[test]
    fn mumbles_are_short_and_unsure() {
        let c = chunks(&["हुआ है?", "यह एक पूरा वाक्य है?", "नहीं"]);
        assert_eq!(mumbles(&c, &[]), [1]);
        assert!(text(&c, &[], 1, 1).contains("(p.20)"));
    }

    #[test]
    fn silences_are_shortened_and_the_rest_is_voiced() {
        let log = "[silencedetect @ 0x1] silence_start: 1.5\n[silencedetect @ 0x1] silence_end: 4.5 | silence_duration: 3\nsilence_start: 9\nsilence_end: 9.65 | x\n";
        let d = detected(log);
        assert_eq!(d, [[1.5, 4.5], [9.0, 9.65]]);
        assert_eq!(middle(d[0], &[], 0.6), [[1.8, 4.2]]);
        assert_eq!(
            voiced(&d, 0.0, 10.0),
            [[0.0, 1.5], [4.5, 9.0], [9.65, 10.0]]
        );
    }

    #[test]
    fn noise_is_not_speech() {
        // Speech at 1-2 and 7-8; the "करते हैं" between is a breath: the pause runs 2-7.
        let c = chunks(&["एक बात", "~करते हैं", "~करते हैं", "एक बात और"]);
        assert_eq!(gaps(&c, &[], 9.0), [[0.0, 1.0], [2.0, 7.0], [8.0, 9.0]]);
        // The noise between is skipped: chunk 4 redoes chunk 1.
        let r = retakes(&c, &[]);
        assert_eq!((r.len(), r[0].first, r[0].last, r[0].keep), (1, 1, 1, 4));
        assert_eq!(text(&c, &[], 1, 9).lines().count(), 2);
        // As loud as speech: a short word Whisper doubted, kept.
        let c = chunks(&["एक बात", "!यानि", "एक बात और"]);
        assert_eq!(text(&c, &[], 1, 9).lines().count(), 3);
    }

    #[test]
    fn unsure_finds_low_p() {
        let w: Words = serde_json::from_value(json!({"language": "hi", "model": "m", "segments": [
            {"start": 0.0, "end": 1.0, "text": "a b", "words": [
                {"w": "a", "start": 0.0, "end": 0.4, "p": 0.9},
                {"w": "b", "start": 0.5, "end": 1.0, "p": 0.2}]}]}))
        .unwrap();
        let u = unsure(&w, 0.5);
        assert_eq!(u.len(), 1);
        assert_eq!(u[0].at, "S1.2");
    }

    #[test]
    fn a_term_fix_is_written_into_its_line() {
        let mut lines = chunks(&["we use rest, daily", "and rest"]);
        for (c, at) in lines.iter_mut().zip([1.0, 3.0]) {
            c.words = (c.text.split(' ').enumerate())
                .map(|(i, w)| ChunkWord {
                    w: w.into(),
                    s: at + 0.2 * i as f64,
                    e: at + 0.2 * i as f64 + 0.2,
                    p: 0.3,
                })
                .collect();
        }
        // The model chose the term for the first "rest" only.
        let fix = ac_post::Correction {
            t: 1.4,
            from: "rest,".into(),
            to: "Rust,".into(),
            p: Some(0.3),
            line: String::new(),
        };
        let fixed = take_terms(&mut lines, &[fix]);
        assert_eq!(fixed, [(1.4, "rest".to_owned(), "Rust".to_owned())]);
        assert_eq!(lines[0].text, "we use Rust, daily");
        assert_eq!(lines[0].words[2].w, "Rust,");
        assert_eq!(lines[1].text, "and rest");
    }

    #[test]
    fn the_lines_are_the_transcript() {
        // Lines at 1-2, 3-4, 5-6 (noise) and 7-8 s; the pipeline heard two sentences.
        let mut lines = Chunks {
            language: "hi".into(),
            model: "m".into(),
            terms: String::new(),
            chunks: chunks(&["जीवन की", "अनित्यता", "~hm", "और"]),
        };
        lines.chunks[1].words = vec![ChunkWord {
            w: "अनित्यता".into(),
            s: 3.1,
            e: 3.9,
            p: 0.7,
        }];
        let sentence = |start, end, emotion: &str| Sentence {
            start,
            end,
            text: "as the pipeline heard it".into(),
            words: Vec::new(),
            emotion: Some(emotion.into()),
            voice: None,
        };
        let old = Words {
            language: "hi".into(),
            model: "whisper".into(),
            segments: vec![sentence(0.5, 3.8, "calm"), sentence(3.8, 6.0, "joy")],
        };
        let w = sentences(&lines, Some(&old));
        let read: Vec<_> = w
            .segments
            .iter()
            .map(|s| (s.start, s.text.as_str(), s.emotion.as_deref()))
            .collect();
        // Every line that is speech, as it reads, with the emotion of the sentence said then.
        assert_eq!(
            read,
            [
                (1.0, "जीवन की", Some("calm")),
                (3.0, "अनित्यता", Some("calm")),
                (7.0, "और", None)
            ]
        );
        assert_eq!(
            (w.segments[1].words[0].start, w.segments[1].words[0].p),
            (3.1, Some(0.7))
        );
        // Written from itself it is the same: nothing to write again.
        let again = sentences(&lines, Some(&w));
        assert_eq!(
            serde_json::to_value(&again).unwrap(),
            serde_json::to_value(&w).unwrap()
        );
    }

    #[test]
    fn lines_follow_the_clip_they_were_heard_from() {
        let line = |start: f64, heard| Chunk {
            start,
            end: start + 1.0,
            text: "a".into(),
            p: 1.0,
            no_speech: 0.0,
            db: 0.0,
            words: Vec::new(),
            heard,
        };
        let tag = Heard {
            clip: "v".into(),
            offset: 20.0,
            from: 0.0,
            to: 8.0,
        };
        let mut lines = vec![
            line(1.0, None),
            line(21.0, Some(tag.clone())),
            line(26.0, Some(tag)),
        ];
        let mut clip = Said {
            id: "v".into(),
            voice: true,
            start: 30.0,
            end: 34.0,
            from: 0.0,
        };
        // Moved ten seconds on and trimmed to four: one line goes along, one is cut off.
        assert!(follow(&mut lines, std::slice::from_ref(&clip), &[]).is_empty());
        let starts: Vec<f64> = lines.iter().map(|c| c.start).collect();
        assert_eq!(starts, [1.0, 31.0]);
        // Drawn out again, it is heard again; deleted, its lines leave.
        clip.end = 38.0;
        assert_eq!(follow(&mut lines, &[clip], &[]), [0]);
        assert!(follow(&mut lines, &[], &[]).is_empty());
        assert_eq!(lines.len(), 1);
    }
}
