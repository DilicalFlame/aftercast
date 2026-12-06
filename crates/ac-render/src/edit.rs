//! Editing a project into one file. The source is never touched: every cut is a range of
//! source seconds in `.trash/cuts.json`, grouped in operations that undo one at a time, and
//! `out/<title>.m4a` is rendered again from the source after each change. The audio an
//! operation removed is kept beside it in `.trash/` to listen to.
//!
//! Edits are made on chunks, not on words.json: the audio split at every pause and each
//! piece transcribed on its own (`derived/chunks.json`). Whisper over a whole recording
//! merges a phrase said again into one, so retakes go missing from words.json (a third of
//! the owner's redos did) and its word times drift; a chunk keeps every attempt, and its
//! edges are real pauses, so cuts never land inside a word.

use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};

use ac_post::{Ctx, Words, read_json, tool, write_json};
use serde::{Deserialize, Serialize};

use crate::Result;

const CUTS: &str = ".trash/cuts.json";
const CHUNKS: &str = "chunks.json";
/// What `silences` writes as the reason; its operations keep no audio in `.trash/`.
pub const SILENCE: &str = "silence";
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
    pub ops: Vec<Op>,
}

/// One edit: what was removed and why. Undo removes the whole operation.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Op {
    pub id: u32,
    pub why: String,
    pub ranges: Vec<[f64; 2]>,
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
}

fn quiet() -> f64 {
    -99.0
}

impl Chunk {
    pub fn is_noise(&self) -> bool {
        self.no_speech >= NOISE_P && self.db < -NOISE_QUIET_DB
    }
}

pub fn load(dir: &Path) -> Result<Cuts> {
    let path = dir.join(CUTS);
    if path.exists() {
        read_json(&path)
    } else {
        Ok(Cuts {
            schema_version: 1,
            ops: Vec::new(),
        })
    }
}

fn save(dir: &Path, cuts: &Cuts) -> Result<()> {
    let path = dir.join(CUTS);
    fs::create_dir_all(path.parent().expect("has a parent")).map_err(|e| e.to_string())?;
    write_json(&path, cuts)
}

/// Every removed range, sorted and merged.
pub fn removed(cuts: &Cuts) -> Vec<[f64; 2]> {
    let mut all: Vec<[f64; 2]> = cuts.ops.iter().flat_map(|o| o.ranges.clone()).collect();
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
    let mut out = Vec::new();
    let mut at = 0.0;
    for r in removed {
        if r[0] > at {
            out.push([at, r[0].min(duration)]);
        }
        at = at.max(r[1]);
    }
    if at < duration {
        out.push([at, duration]);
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

/// Adds an operation, keeps its audio in `.trash/` and renders `out/` again.
pub fn cut(ctx: &mut Ctx, why: &str, ranges: Vec<[f64; 2]>) -> Result<(Op, PathBuf)> {
    let mut cuts = load(&ctx.dir)?;
    let op = Op {
        id: cuts.ops.iter().map(|o| o.id).max().unwrap_or(0) + 1,
        why: why.to_owned(),
        ranges,
    };
    if op.why != SILENCE {
        let trash = op.trash(&ctx.dir);
        fs::create_dir_all(trash.parent().expect("has a parent")).map_err(|e| e.to_string())?;
        let src = source(ctx)?;
        concat(ctx, &src, &op.ranges, &trash)?;
    }
    cuts.ops.push(op.clone());
    save(&ctx.dir, &cuts)?;
    let out = render(ctx)?;
    Ok((op, out))
}

/// Removes an operation (the last one when `id` is none) and renders `out/` again.
pub fn undo(ctx: &mut Ctx, id: Option<u32>) -> Result<(Op, PathBuf)> {
    let mut cuts = load(&ctx.dir)?;
    let i = match id {
        Some(id) => cuts.ops.iter().position(|o| o.id == id),
        None => cuts.ops.len().checked_sub(1),
    }
    .ok_or_else(|| match id {
        Some(id) => format!("no edit #{id}"),
        None => "nothing to undo".to_owned(),
    })?;
    let op = cuts.ops.remove(i);
    let _ = fs::remove_file(op.trash(&ctx.dir));
    save(&ctx.dir, &cuts)?;
    let out = render(ctx)?;
    Ok((op, out))
}

/// What the edit is cut from: the voice alone (stage `clean`) when it is on, else the
/// recording.
fn source(ctx: &Ctx) -> Result<PathBuf> {
    let m = ctx.master()?;
    if m.width > 0 {
        return Err("edit works on audio projects for now; this one has a picture".into());
    }
    let vocals = ctx.media("vocals.flac");
    if ctx.config.post.clean && vocals.exists() {
        return Ok(vocals);
    }
    ctx.master_video()
}

pub fn duration(ctx: &Ctx) -> Result<f64> {
    Ok(ctx.master()?.duration_s)
}

/// The finished file: `out/<title>.m4a`.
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
    ctx.dir.join("out").join(format!("{name}.m4a"))
}

/// Renders the source minus every cut to [`out_path`].
pub fn render(ctx: &mut Ctx) -> Result<PathBuf> {
    let src = source(ctx)?;
    let keep = kept(duration(ctx)?, &removed(&load(&ctx.dir)?));
    let out = out_path(ctx);
    fs::create_dir_all(out.parent().expect("has a parent")).map_err(|e| e.to_string())?;
    // Into a temporary file first: a render that is stopped halfway leaves the last good
    // one in place, not a file no player opens.
    let part = out.with_extension("part.m4a");
    concat(ctx, &src, &keep, &part)?;
    fs::rename(&part, &out).map_err(|e| format!("{}: {e}", out.display()))?;
    Ok(out)
}

/// `ranges` of `src` joined, with a short fade at each join, to an AAC file.
fn concat(ctx: &mut Ctx, src: &Path, ranges: &[[f64; 2]], out: &Path) -> Result<()> {
    if ranges.is_empty() {
        return Err("nothing left to render".into());
    }
    let n = ranges.len();
    // One input split n ways (not n inputs): hundreds of silence cuts stay one decode, and
    // the graph goes in a file, past the Windows command-line limit.
    let mut graph = format!(
        "[0:a]asplit={n}{};\n",
        (0..n).map(|i| format!("[i{i}]")).collect::<String>()
    );
    for (i, r) in ranges.iter().enumerate() {
        let len = r[1] - r[0];
        let fade = FADE_S.min(len / 2.0);
        graph.push_str(&format!(
            "[i{i}]atrim=start={:.3}:end={:.3},asetpts=PTS-STARTPTS,afade=t=in:d={fade:.3},afade=t=out:st={:.3}:d={fade:.3}[k{i}];\n",
            r[0],
            r[1],
            len - fade
        ));
    }
    graph.push_str(&format!(
        "{}concat=n={n}:v=0:a=1[out]\n",
        (0..n).map(|i| format!("[k{i}]")).collect::<String>()
    ));
    let filter = ctx.derived("edit.filter");
    fs::write(&filter, graph).map_err(|e| format!("{}: {e}", filter.display()))?;
    ctx.begin_task("edit", ctx.derived("logs/edit.log"));
    let total: f64 = ranges.iter().map(|r| r[1] - r[0]).sum();
    let args: Vec<OsString> = vec![
        "-i".into(),
        src.into(),
        "-/filter_complex".into(),
        filter.into(),
        "-map".into(),
        "[out]".into(),
        "-c:a".into(),
        "aac".into(),
        "-b:a".into(),
        "192k".into(),
        "-movflags".into(),
        "+faststart".into(),
        out.into(),
    ];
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

/// Pauses between speech longer than `max_s`, shortened to `max_s`: half of it stays on
/// each side. Breath and noise inside a pause go with it.
pub fn silences(chunks: &[Chunk], duration: f64, max_s: f64) -> Vec<[f64; 2]> {
    let mut gaps = Vec::new();
    let mut at = 0.0;
    for c in chunks.iter().filter(|c| !c.is_noise()) {
        gaps.push([at, c.start]);
        at = c.end;
    }
    gaps.push([at, duration]);
    shorten(&gaps, max_s)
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

fn shorten(silences: &[[f64; 2]], max_s: f64) -> Vec<[f64; 2]> {
    let ms = |t: f64| (t * 1000.0).round() / 1000.0;
    silences
        .iter()
        .filter(|s| s[1] - s[0] - max_s >= MIN_SAVE_S)
        .map(|s| [ms(s[0] + max_s / 2.0), ms(s[1] - max_s / 2.0)])
        .collect()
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
    let all = transcribe(ctx, &spans)?;
    write_json(&path, &all)?;
    Ok(all)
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
    let parts = transcribe(ctx, &spans)?.chunks;
    let count = parts.len();
    all.chunks.splice(n - 1..n, parts);
    write_json(&ctx.derived(CHUNKS), &all)?;
    Ok(n..=n + count - 1)
}

/// Each span of the source transcribed on its own (transcribe.py --chunks).
fn transcribe(ctx: &mut Ctx, spans: &[[f64; 2]]) -> Result<Chunks> {
    let tasks = ctx.derived("chunks.tasks.json");
    let out = ctx.derived("chunks.out.json");
    write_json(&tasks, &serde_json::json!({ "chunks": spans }))?;
    let script = tool::write_helpers(&ctx.home)?.join("transcribe.py");
    let python = ctx.home.python(&ctx.config.paths.python);
    let models = ctx.home.models_dir();
    let mut args: Vec<OsString> = vec![
        script.into(),
        "--chunks".into(),
        tasks.clone().into(),
        "--model".into(),
        ctx.whisper_model().into(),
        "--compute".into(),
        ctx.config.post.whisper_compute_type.clone().into(),
        "--language".into(),
        ctx.language().into(),
        "--in".into(),
        ctx.speech().into(),
        "--out".into(),
        out.clone().into(),
    ];
    if models.exists() {
        args.extend(["--models".into(), models.into()]);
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
    r?;
    let found = read_json(&out);
    let _ = fs::remove_file(&tasks);
    let _ = fs::remove_file(&out);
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

/// A sentence (or part of one) said again: cutting chunks `first..=last` keeps the later
/// take, which starts at chunk `keep`.
#[derive(Debug, Serialize)]
pub struct Retake {
    pub first: usize,
    pub last: usize,
    pub keep: usize,
}

/// Places where the speaker starts again the way an earlier chunk started: each cut runs
/// from that chunk to just before the latest chunk within [`RETAKE_WINDOW_S`] that starts
/// like it (a sentence tried three times loses the first two). Chunks already cut are
/// skipped. Candidates for a person or a model to confirm, not cuts.
pub fn retakes(chunks: &[Chunk], removed: &[[f64; 2]]) -> Vec<Retake> {
    let kept = kept_chunks(chunks, removed);
    let words: Vec<Vec<String>> = kept.iter().map(|(_, c)| words_of(&c.text)).collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < kept.len() {
        let later = (i + 1..kept.len())
            .take_while(|&j| kept[j].1.start - kept[i].1.start <= RETAKE_WINDOW_S)
            .filter(|&j| starts_like(&words[i], &words[j]))
            .last();
        match later {
            Some(j) => {
                out.push(Retake {
                    first: kept[i].0,
                    last: kept[j - 1].0,
                    keep: kept[j].0,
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
            })
            .collect()
    }

    #[test]
    fn kept_is_the_rest_of_removed() {
        let cuts = Cuts {
            schema_version: 1,
            ops: vec![
                Op {
                    id: 1,
                    why: "a".into(),
                    ranges: vec![[2.0, 3.0], [8.0, 12.0]],
                },
                Op {
                    id: 2,
                    why: "b".into(),
                    ranges: vec![[2.5, 4.0]],
                },
            ],
        };
        let r = removed(&cuts);
        assert_eq!(r, [[2.0, 4.0], [8.0, 12.0]]);
        assert_eq!(kept(10.0, &r), [[0.0, 2.0], [4.0, 8.0]]);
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
        assert_eq!(shorten(&d, 0.6), [[1.8, 4.2]]);
        assert_eq!(
            voiced(&d, 0.0, 10.0),
            [[0.0, 1.5], [4.5, 9.0], [9.65, 10.0]]
        );
    }

    #[test]
    fn noise_is_not_speech() {
        // Speech at 1-2 and 7-8; the "करते हैं" between is a breath: the pause runs 2-7.
        let c = chunks(&["एक बात", "~करते हैं", "~करते हैं", "एक बात और"]);
        assert_eq!(silences(&c, 9.0, 0.6), [[0.3, 0.7], [2.3, 6.7], [8.3, 8.7]]);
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
}
