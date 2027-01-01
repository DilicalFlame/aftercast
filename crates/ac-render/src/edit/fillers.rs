//! Words said while thinking, where they stand alone: "like" in "I like it" stays.

use super::*;

/// The pause that sets a word apart.
const PAUSE_S: f64 = 0.16;
/// What is left of the quiet beside one that is cut.
const KEEP_S: f64 = 0.06;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Filler {
    /// The line it is in, from 1.
    pub line: usize,
    pub word: String,
    /// What a cut of it takes away.
    pub range: [f64; 2],
    /// It means nothing there, by all that can be told.
    pub sure: bool,
}

/// The fillers in what is left of the recording. `list`: the words, and whether each never
/// means anything.
pub fn fillers(chunks: &[Chunk], removed: &[[f64; 2]], list: &[(String, bool)]) -> Vec<Filler> {
    let list: Vec<(Vec<String>, &str, bool)> = (list.iter())
        .map(|(w, sure)| (words_of(w), w.as_str(), *sure))
        .filter(|l| !l.0.is_empty())
        .collect();
    let mut out = Vec::new();
    for (line, c) in kept_chunks(chunks, removed) {
        let said: Vec<String> = c.words.iter().map(|w| norm(&w.w)).collect();
        // The quiet before the word at `i`; a line's ends are pauses.
        let quiet = |i: usize| match i {
            0 => f64::INFINITY,
            _ if i >= c.words.len() => f64::INFINITY,
            _ => c.words[i].s - c.words[i - 1].e,
        };
        // Written with a comma or a full stop, it was heard as set apart.
        let marked = |i: usize| {
            i == 0
                || i >= c.words.len()
                || c.words[i - 1]
                    .w
                    .trim_end()
                    .ends_with([',', '.', '…', '।', '-', '?'])
        };
        let mut i = 0;
        while i < said.len() {
            let found = (list.iter())
                .filter(|(w, ..)| said[i..].starts_with(w))
                .max_by_key(|(w, ..)| w.len());
            let Some((w, name, never)) = found else {
                i += 1;
                continue;
            };
            let next = i + w.len();
            let (before, after) = (quiet(i), quiet(next));
            let apart = [
                before >= PAUSE_S || marked(i),
                after >= PAUSE_S || marked(next),
            ];
            let alone = match never {
                true => apart[0] || apart[1],
                // One that may mean something: set apart on both sides, and really quiet on one.
                false => apart == [true, true] && (before.min(5.0) + after.min(5.0)) >= PAUSE_S,
            };
            // All that is said in the line: an answer, not a filler.
            let all = !never && w.len() == said.len();
            if alone && !all {
                let side = |gap: f64| (gap.clamp(0.0, 10.0) - KEEP_S).clamp(0.0, 0.12);
                let (s, e) = (c.words[i].s, c.words[next - 1].e);
                out.push(Filler {
                    line,
                    word: (*name).to_owned(),
                    range: [
                        (s - side(before)).max(c.start),
                        (e + side(after)).min(c.end.max(e)),
                    ],
                    sure: *never,
                });
            }
            i = next;
        }
    }
    out.retain(|f| f.range[1] - f.range[0] > 0.03);
    out.retain(|f| {
        !removed
            .iter()
            .any(|r| r[0] < f.range[1] && r[1] > f.range[0])
    });
    out
}
