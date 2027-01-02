//! The lines of a recording: where it is quiet, and the chunks between.

use super::*;

/// ffmpeg's silencedetect over the speech (the voice alone with `post.clean`), or the stretch
/// `within` of it: the pauses at least `min_s` long, in source seconds.
pub(super) fn detect(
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
    for c in chunks.iter().filter(|c| c.is_said() && c.start < duration) {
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
pub(super) fn detected(log: &str) -> Vec<[f64; 2]> {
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
pub(super) const MIN_SAVE_S: f64 = 0.1;

/// The middle of a pause longer than `max_s`, less what `removed` already took of it: the
/// first and the last `max_s / 2` of what is left stay.
pub(super) fn middle(gap: [f64; 2], removed: &[[f64; 2]], max_s: f64) -> Vec<[f64; 2]> {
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
pub(super) fn voiced(pauses: &[[f64; 2]], start: f64, end: f64) -> Vec<[f64; 2]> {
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
    if let Ok(old) = read_json::<Chunks>(&path) {
        carried(&old.chunks, &mut all.chunks);
        all.people = old.people;
    }
    all.terms = terms_key(ctx);
    for c in &mut all.chunks {
        c.lang = other_language(&c.text, &all.language);
    }
    save_lines(ctx, &all)?;
    Ok(all)
}

/// The language a line is in where its letters say it is not the recording's: English in a
/// Hindi one, Hindi in an English one.
pub(super) fn other_language(text: &str, main: &str) -> Option<String> {
    let of = |c: char| match c {
        'a'..='z' | 'A'..='Z' => Some("en"),
        '\u{900}'..='\u{97f}' => Some("hi"),
        _ => None,
    };
    let all: Vec<&str> = text.chars().filter_map(of).collect();
    let code = if main == "hi" { "en" } else { "hi" };
    let own = all.iter().filter(|c| **c == code).count();
    let told = matches!(main, "hi" | "en") && all.len() > 3;
    (told && own * 10 >= all.len() * 9).then(|| code.to_owned())
}

/// What Fix terms reads the lines with, as a short mark; empty when it is off.
pub(super) fn terms_key(ctx: &Ctx) -> String {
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
pub(super) fn fix_terms(ctx: &mut Ctx, lines: &mut [Chunk]) -> Result<()> {
    if !ctx.config.post.correct {
        return Ok(());
    }
    let mut words = Words {
        language: String::new(),
        model: String::new(),
        segments: lines.iter().map(|c| sentence(c, None)).collect(),
        ..Default::default()
    };
    let fixed = take_terms(lines, &ac_post::fix_terms(ctx, &mut words)?);
    crate::spell::term_fixes(&ctx.dir, &fixed)
}

/// Writes the terms Fix terms chose into the lines: for each, when the word starts, what it
/// read and what it reads now.
pub(super) fn take_terms(
    lines: &mut [Chunk],
    fixes: &[ac_post::Correction],
) -> Vec<(f64, String, String)> {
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
    rewrite_lines(ctx, &[(n, text.to_owned())])
}

/// The same for several at once.
pub fn rewrite_lines(ctx: &mut Ctx, all: &[(usize, String)]) -> Result<()> {
    let path = ctx.derived(CHUNKS);
    let mut lines: Chunks = read_json(&path)?;
    for (n, text) in all {
        let chunk = n
            .checked_sub(1)
            .and_then(|i| lines.chunks.get_mut(i))
            .ok_or("no such line")?;
        let tokens: Vec<&str> = text.split_whitespace().collect();
        if chunk.is_sound() {
            chunk.text = tokens.join(" ");
            continue;
        }
        // No words left: nothing was said there. The line stays in its place, as noise.
        chunk.words = if tokens.is_empty() {
            Vec::new()
        } else {
            retime(chunk, &tokens)
        };
        chunk.text = tokens.join(" ");
    }
    // A sound without words is no line any more.
    lines.chunks.retain(|c| !c.is_sound() || !c.text.is_empty());
    write_json(&path, &lines)?;
    transcript(ctx).map(drop)
}

/// A word written in is heard for at least this long, or its neighbours make room.
pub(super) const MIN_WORD_S: f64 = 0.12;

/// The words of `tokens` on the times of the line's words.
pub(super) fn retime(chunk: &Chunk, tokens: &[&str]) -> Vec<ChunkWord> {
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
pub(super) fn sentences(lines: &Chunks, old: Option<&Words>) -> Words {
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
        people: lines.people.clone(),
    }
}

/// A line as a sentence of the transcript, with what was found for sentence `then`.
pub(super) fn sentence(c: &Chunk, then: Option<&Sentence>) -> Sentence {
    Sentence {
        start: c.start,
        end: c.end,
        text: c.text.trim().to_owned(),
        words: match c.is_sound() {
            true => vec![Word {
                w: c.text.clone(),
                start: c.start,
                end: c.end,
                ..Word::default()
            }],
            false => c
                .words
                .iter()
                .map(|w| Word {
                    w: w.w.clone(),
                    start: w.s,
                    end: w.e,
                    p: Some(w.p),
                    ..Word::default()
                })
                .collect(),
        },
        emotion: then.and_then(|s| s.emotion.clone()),
        voice: then.and_then(|s| s.voice.clone()),
        who: c.who,
        sound: c.is_sound(),
    }
}

/// Pauses at least this long and this quiet split a chunk again (`edit split`): a speaker
/// who restarts without stopping still draws breath.
pub(super) const SPLIT_GAP_S: f64 = 0.08;

pub(super) const SPLIT_NOISE_DB: f64 = -45.0;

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
    carried(&all.chunks[n - 1..n], &mut parts);
    let count = parts.len();
    all.chunks.splice(n - 1..n, parts);
    save_lines(ctx, &all)?;
    Ok(n..=n + count - 1)
}
