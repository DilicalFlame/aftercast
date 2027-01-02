//! What is worth a second look: lines said twice, false starts, cue words, mumbles.

use super::*;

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
        // Whose it is, where there are more than one.
        let who = match c.who {
            Some(n) if chunks.iter().any(|o| o.who.is_some_and(|w| w != n)) => format!(" @{n}"),
            _ => String::new(),
        };
        out.push_str(&format!(
            "C{n} {}{unsure}{who} {}\n",
            clock(c.start),
            c.text.trim()
        ));
    }
    out
}

/// Lowercase, no punctuation; Devanagari spelt loosely (no nukta, chandrabindu as
/// anusvara), since Whisper writes the same word both ways (जहां, जहाँ).
pub(super) fn norm(word: &str) -> String {
    word.chars()
        .filter(|c| c.is_alphanumeric() || ('\u{900}'..='\u{97f}').contains(c))
        .filter(|c| !matches!(c, '\u{964}' | '\u{965}' | '\u{93c}'))
        .map(|c| if c == '\u{901}' { '\u{902}' } else { c })
        .flat_map(char::to_lowercase)
        .collect()
}

/// 2 * LCS / (|a| + |b|), with `same` deciding when two items match.
pub(super) fn ratio<T>(a: &[T], b: &[T], same: impl Fn(&T, &T) -> bool) -> f64 {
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

pub(super) fn alike(a: &String, b: &String) -> bool {
    if a == b {
        return true;
    }
    let (x, y): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    x.len() > 2 && y.len() > 2 && ratio(&x, &y, |p, q| p == q) >= WORD_MIN_RATIO
}

pub(super) fn words_of(text: &str) -> Vec<String> {
    text.split_whitespace()
        .map(norm)
        .filter(|w| !w.is_empty())
        .collect()
}

/// Whether `later` starts the way `earlier` does: the first words agree and the opening
/// words mostly do.
pub(super) fn starts_like(earlier: &[String], later: &[String]) -> bool {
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
pub(super) fn false_start(earlier: &[String], next: &[String]) -> bool {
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
            // What somebody else says is no retake of it.
            .filter(|&j| kept[i].1.who == kept[j].1.who)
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
pub(super) const CUES: [&str; 6] = ["दोबारा", "दुबारा", "again", "retake", "फिरसे", "onemoretime"];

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

pub(super) const SLOW_RATIO: f64 = 0.6;

pub(super) const SLOW_MIN_S: f64 = 1.5;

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
