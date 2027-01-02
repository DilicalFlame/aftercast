//! The spelling of a project's lines. The model that reads the transcript (the local one,
//! or one Groq hosts: `post.groq_text_model`) lists the words written wrong: misspelt or
//! misheard ones, and words in another language's letters (Hinglish in a Hindi
//! transcript), each with up to three corrections. What it found is kept in
//! `derived/spelling.json`; a correction rewrites the word in `derived/chunks.json` and
//! can be taken back, and a skipped word is not shown again in this project.
//!
//! A finding is tied to its word by the word's start in the source, so it holds while
//! lines are split or joined and goes when the stretch is heard again. Titles, captions in
//! words of their own and the names of videos are read too: put right once, a word is right
//! in every one of them.

use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::Path;

use ac_post::{Ctx, bare, read_json, write_json};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::Result;
use crate::edit::{Chunk, Chunks};
use crate::find::{self, Text, Where};

const FILE: &str = "derived/spelling.json";
const LINES: &str = "derived/chunks.json";
const KINDS: [&str; 2] = ["spelling", "script"];
/// Corrections kept for a word.
const FIXES: usize = 3;
/// Longest correction taken, in characters.
const FIX_MAX: usize = 80;

#[derive(Debug, Default, Serialize, Deserialize)]
struct Spelling {
    model: String,
    /// The words that were checked, as [`mark`] sums them up.
    words: String,
    found: Vec<Found>,
    /// Words written wrong in titles, captions and names.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    titles: Vec<Written>,
    /// Words the owner said are right as they are.
    #[serde(default)]
    skipped: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Found {
    /// Start of the word, source seconds.
    s: f64,
    /// The word as it was heard, without the punctuation around it.
    word: String,
    kind: String,
    fixes: Vec<String>,
    /// The correction it was given.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    to: Option<String>,
}

/// A word written wrong in what the owner wrote, wherever it stands.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct Written {
    word: String,
    kind: String,
    fixes: Vec<String>,
    /// The correction it was given, and where: what was right before stays when it is put back.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    to: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    at: Vec<String>,
}

impl Found {
    /// How the word reads now.
    fn now(&self) -> &str {
        self.to.as_deref().unwrap_or(&self.word)
    }
}

#[derive(Deserialize)]
struct Answer {
    /// 1-based line.
    s: usize,
    word: String,
    kind: String,
    fixes: Vec<String>,
}

#[derive(Deserialize)]
struct Answers {
    answers: Vec<Answer>,
}

/// Which words there are, summed up: changes when a stretch is heard again.
fn mark(chunks: &[Chunk]) -> String {
    let mut h = DefaultHasher::new();
    for w in chunks.iter().flat_map(|c| &c.words) {
        w.s.to_bits().hash(&mut h);
    }
    format!("{:016x}", h.finish())
}

/// The line and the word that start at `s` and read `text`.
fn place(chunks: &[Chunk], s: f64, text: &str) -> Option<(usize, usize)> {
    chunks.iter().enumerate().find_map(|(n, c)| {
        let i = c
            .words
            .iter()
            .position(|w| (w.s - s).abs() < 1e-4 && bare(&w.w) == text)?;
        Some((n, i))
    })
}

fn load(dir: &Path) -> Spelling {
    read_json(&dir.join(FILE)).unwrap_or_default()
}

/// Words Fix terms rewrote in the lines (start second, the word as heard, the term), kept
/// as findings already corrected: the page shows them and can put them back.
pub(crate) fn term_fixes(dir: &Path, fixed: &[(f64, String, String)]) -> Result<()> {
    if fixed.is_empty() {
        return Ok(());
    }
    let mut sp = load(dir);
    for (s, word, to) in fixed {
        sp.found.retain(|f| (f.s - s).abs() >= 1e-4);
        sp.found.push(Found {
            s: *s,
            word: word.clone(),
            kind: KINDS[0].into(),
            fixes: vec![to.clone()],
            to: Some(to.clone()),
        });
    }
    sp.found.sort_by(|a, b| a.s.total_cmp(&b.s));
    write_json(&dir.join(FILE), &sp)
}

/// Asks the model about every line and keeps what it found. Words already corrected stay
/// corrected, and skipped words stay skipped.
pub fn check(ctx: &mut Ctx) -> Result<()> {
    let lines: Chunks = read_json(&ctx.dir.join(LINES))?;
    let own: Vec<String> = written(ctx)?.into_iter().map(|t| t.text).collect();
    let mut asked: Vec<Value> = lines
        .chunks
        .iter()
        .enumerate()
        .filter(|(_, c)| c.is_said() && !c.words.is_empty())
        .map(|(n, c)| {
            let text: Vec<&str> = c.words.iter().map(|w| w.w.trim()).collect();
            json!({ "s": n + 1, "text": text.join(" ") })
        })
        .collect();
    // After the lines, by numbers past theirs.
    let more = (lines.chunks.len() + 1..).zip(&own);
    asked.extend(more.map(|(s, text)| json!({ "s": s, "text": text.replace('\n', " ") })));
    ctx.begin_task("spelling", ctx.derived("logs/edit.log"));
    let tasks = json!({
        "context": ac_post::context(ctx),
        "language": lines.language,
        "lines": asked,
    });
    let answers: Answers =
        serde_json::from_value(ac_post::ask_model(ctx, "spelling", "spelling", &tasks)?)
            .map_err(|e| format!("the model's answer: {e}"))?;
    let old = load(&ctx.dir);
    let mut found: Vec<Found> = old
        .found
        .into_iter()
        .filter(|f| f.to.is_some() && place(&lines.chunks, f.s, f.now()).is_some())
        .collect();
    let mut titles: Vec<Written> = old.titles.into_iter().filter(|t| t.to.is_some()).collect();
    take_titles(&mut titles, &own, lines.chunks.len(), &answers.answers);
    take(&mut found, &lines.chunks, answers.answers);
    let spelling = Spelling {
        model: ac_post::text_model(ctx).1,
        words: mark(&lines.chunks),
        found,
        titles,
        skipped: old.skipped,
    };
    write_json(&ctx.dir.join(FILE), &spelling)
}

/// What of the project the owner wrote: titles, captions in words of their own, and names.
fn written(ctx: &Ctx) -> Result<Vec<Text>> {
    let mut all = find::texts(ctx)?;
    all.retain(|t| matches!(t.at, Where::Caption | Where::Title | Where::Name));
    Ok(all)
}

/// Adds the answers about the texts `own`, which are numbered from after `lines` on.
fn take_titles(titles: &mut Vec<Written>, own: &[String], lines: usize, answers: &[Answer]) {
    for a in answers {
        let (word, text) = (bare(&a.word), a.s.checked_sub(lines + 1));
        let Some(text) = text.and_then(|n| own.get(n)) else {
            continue;
        };
        let fixes = fixes(a, word);
        if find::places(text, word, true).is_empty()
            || fixes.is_empty()
            || !KINDS.contains(&a.kind.as_str())
            || titles.iter().any(|t| t.word == word)
        {
            continue;
        }
        titles.push(Written {
            word: word.to_owned(),
            kind: a.kind.clone(),
            fixes,
            to: None,
            at: Vec::new(),
        });
    }
}

/// Where a word stands in what the owner wrote, in the letters it is written in.
fn places(ctx: &Ctx, word: &str) -> Result<Vec<find::Found>> {
    let mut all = find::find(ctx, word, true)?;
    all.retain(|f| f.found == word && matches!(f.at, Where::Caption | Where::Title | Where::Name));
    Ok(all)
}

/// The words written wrong in titles, captions and names, and where each stands.
pub fn titles(ctx: &Ctx) -> Value {
    let sp = load(&ctx.dir);
    let all = sp
        .titles
        .iter()
        .filter(|t| t.to.is_some() || !sp.skipped.contains(&t.word));
    let all = all.filter_map(|t| {
        let mut at = places(ctx, t.to.as_deref().unwrap_or(&t.word)).ok()?;
        at.retain(|f| t.to.is_none() || t.at.contains(&f.key));
        (!at.is_empty()).then(
            || json!({ "word": t.word, "kind": t.kind, "fixes": t.fixes, "to": t.to, "at": at }),
        )
    });
    json!(all.collect::<Vec<_>>())
}

/// Writes `to` for a word in every title, caption and name that has it; `None` puts it back.
pub fn fix_title(ctx: &mut Ctx, word: &str, to: Option<&str>) -> Result<()> {
    let mut sp = load(&ctx.dir);
    let t = sp.titles.iter_mut().find(|t| t.word == word);
    let t = t.ok_or("no such word")?;
    let (from, new) = match to {
        Some(to) => (
            t.to.clone().unwrap_or_else(|| t.word.clone()),
            clean(to).ok_or("a correction is a word or a few")?,
        ),
        None => (t.to.take().ok_or("It is as it was")?, t.word.clone()),
    };
    let mut keys: Vec<String> = places(ctx, &from)?.into_iter().map(|f| f.key).collect();
    if !t.at.is_empty() {
        keys.retain(|k| t.at.contains(k));
    }
    find::replace(ctx, &from, &new, true, Some(&keys))?;
    t.to = (new != t.word).then_some(new);
    t.at = if t.to.is_some() { keys } else { Vec::new() };
    write_json(&ctx.dir.join(FILE), &sp)
}

/// The corrections of an answer that may be offered for `word`.
fn fixes(a: &Answer, word: &str) -> Vec<String> {
    let mut fixes: Vec<String> = Vec::new();
    for fix in a.fixes.iter().filter_map(|f| clean(f)) {
        if fix != word && !fixes.contains(&fix) && fixes.len() < FIXES {
            fixes.push(fix);
        }
    }
    fixes
}

/// Adds the model's answers that name a word of their line and a correction for it.
fn take(found: &mut Vec<Found>, chunks: &[Chunk], answers: Vec<Answer>) {
    for a in answers {
        let Some(chunk) = a.s.checked_sub(1).and_then(|n| chunks.get(n)) else {
            continue;
        };
        let word = bare(&a.word);
        // The same word twice in a line: each answer takes the next one.
        let Some(w) = chunk
            .words
            .iter()
            .find(|w| bare(&w.w) == word && !found.iter().any(|f| (f.s - w.s).abs() < 1e-4))
        else {
            continue;
        };
        let fixes = fixes(&a, word);
        if word.is_empty() || fixes.is_empty() || !KINDS.contains(&a.kind.as_str()) {
            continue;
        }
        found.push(Found {
            s: w.s,
            word: word.to_owned(),
            kind: a.kind,
            fixes,
            to: None,
        });
    }
    found.sort_by(|a, b| a.s.total_cmp(&b.s));
}

/// A correction as it may stand in a line: one line of text, not too long.
fn clean(fix: &str) -> Option<String> {
    let fix = bare(fix).split_whitespace().collect::<Vec<_>>().join(" ");
    let ok = !fix.is_empty() && fix.chars().count() <= FIX_MAX && !fix.contains(char::is_control);
    ok.then_some(fix)
}

/// What the page shows: whether the lines were checked, and each finding with its line
/// (1-based) and its word in it. Skipped words and findings whose word is gone are left out.
/// Where the whole recording, heard in one go, reads the word another way, that reading
/// (`full`) is the first correction offered.
pub fn view(dir: &Path, chunks: &[Chunk]) -> Value {
    let path = dir.join(FILE);
    if !path.exists() {
        return json!({ "checked": false, "found": [] });
    }
    let sp = load(dir);
    let whole = read_json::<ac_post::Words>(&dir.join("derived").join(ac_post::RAW)).ok();
    let found: Vec<Value> = sp
        .found
        .iter()
        .filter(|f| f.to.is_some() || !sp.skipped.contains(&f.word))
        .filter_map(|f| {
            let (n, i) = place(chunks, f.s, f.now())?;
            let w = &chunks[n].words[i];
            let full = whole
                .as_ref()
                .filter(|_| f.to.is_none())
                .and_then(|whole| ac_post::other_reading(whole, [w.s, w.e], &f.word));
            let mut fixes: Vec<&str> = full.into_iter().collect();
            fixes.extend(
                f.fixes
                    .iter()
                    .map(String::as_str)
                    .filter(|x| Some(*x) != full),
            );
            Some(json!({
                "n": n + 1, "i": i, "s": f.s, "word": f.word, "kind": f.kind,
                "fixes": fixes, "to": f.to, "full": full,
            }))
        })
        .collect();
    json!({
        // Without a model it holds only what Fix terms corrected: no check was made.
        "checked": !sp.model.is_empty(),
        "model": sp.model,
        "stale": sp.words != mark(chunks),
        "skipped": sp.skipped.len(),
        "found": found,
    })
}

/// Writes `to` in place of the word found at `s`; `None` puts back the word as heard. In
/// the lines, and so in every file written from them (see [`crate::edit::transcript`]).
pub fn fix(ctx: &mut Ctx, s: f64, to: Option<&str>) -> Result<()> {
    fix_lines(&ctx.dir.clone(), s, to)?;
    crate::edit::transcript(ctx).map(drop)
}

/// The lines' part of [`fix`].
fn fix_lines(dir: &Path, s: f64, to: Option<&str>) -> Result<()> {
    let mut sp = load(dir);
    let mut lines: Chunks = read_json(&dir.join(LINES))?;
    let f = sp
        .found
        .iter_mut()
        .find(|f| (f.s - s).abs() < 1e-4)
        .ok_or("no such word")?;
    let to = match to {
        Some(t) => clean(t).ok_or("a correction is a word or a few")?,
        None => f.word.clone(),
    };
    let (n, i) = place(&lines.chunks, f.s, f.now()).ok_or("the line has changed: check again")?;
    rewrite(&mut lines.chunks[n], i, &to);
    f.to = (to != f.word).then_some(to);
    write_json(&dir.join(LINES), &lines)?;
    write_json(&dir.join(FILE), &sp)
}

/// Puts `to` where word `i` of the line stands, in the word and in the line's text, and
/// keeps the punctuation around it.
pub(crate) fn rewrite(chunk: &mut Chunk, i: usize, to: &str) {
    let old = bare(&chunk.words[i].w).to_owned();
    chunk.words[i].w = chunk.words[i].w.replacen(&old, to, 1);
    let mut tokens: Vec<String> = chunk.text.split_whitespace().map(str::to_owned).collect();
    chunk.text = if tokens.len() == chunk.words.len() && bare(&tokens[i]) == old {
        tokens[i] = tokens[i].replacen(&old, to, 1);
        tokens.join(" ")
    } else {
        // The text is not its words one by one (older files): the first place it reads so.
        chunk.text.replacen(&old, to, 1)
    };
}

/// Skips a word: right as it is, wherever it stands in this project. With `None` every
/// skipped word is shown again.
pub fn skip(dir: &Path, word: Option<&str>) -> Result<()> {
    let mut sp = load(dir);
    match word {
        Some(w) if !sp.skipped.iter().any(|s| s == w) => sp.skipped.push(w.to_owned()),
        Some(_) => {}
        None => sp.skipped.clear(),
    }
    write_json(&dir.join(FILE), &sp)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edit::ChunkWord;

    fn line(start: f64, words: &[&str]) -> Chunk {
        Chunk {
            start,
            end: start + words.len() as f64,
            text: words.join(" "),
            p: 0.9,
            no_speech: 0.0,
            db: 0.0,
            heard: None,
            words: words
                .iter()
                .enumerate()
                .map(|(i, w)| ChunkWord {
                    w: (*w).to_owned(),
                    s: start + i as f64,
                    e: start + i as f64 + 0.5,
                    p: 0.9,
                })
                .collect(),
            ..Default::default()
        }
    }

    #[test]
    fn a_word_in_a_title_is_taken_once_for_all_of_them() {
        let own = ["Aftrcast is out".to_owned(), "Why Aftrcast".to_owned()];
        let answer = |s| Answer {
            s,
            word: "Aftrcast".into(),
            kind: "spelling".into(),
            fixes: vec!["Aftercast".into()],
        };
        let mut titles = Vec::new();
        // The first is about a line, the last about nothing.
        take_titles(
            &mut titles,
            &own,
            3,
            &[answer(3), answer(4), answer(5), answer(6)],
        );
        assert_eq!(titles.len(), 1);
        assert_eq!(titles[0].fixes, ["Aftercast"]);
    }

    #[test]
    fn found_fixed_put_back_and_skipped() {
        let dir = std::env::temp_dir().join(format!("ac-spell-{}", std::process::id()));
        let chunks = vec![
            line(0.0, &["जीवन", "के", "दुरलब", "प्रशनों,"]),
            line(10.0, &["Good", "luck.", "luck"]),
        ];
        let answer = |s, word: &str, kind: &str, fixes: &[&str]| Answer {
            s,
            word: word.into(),
            kind: kind.into(),
            fixes: fixes.iter().map(|f| (*f).to_owned()).collect(),
        };
        let mut found = Vec::new();
        take(
            &mut found,
            &chunks,
            vec![
                answer(2, "luck", "script", &["लक"]),
                answer(2, "luck", "script", &["लक", "लक।", " "]),
                answer(1, "दुरलब", "spelling", &["दुर्लभ", "दुरलब", "दुर्लभ"]),
                answer(1, "प्रशनों", "spelling", &["प्रश्नों"]),
                answer(1, "नहीं", "spelling", &["है"]), // no such word in the line
                answer(1, "के", "spelling", &["के"]),   // no correction but itself
                answer(1, "जीवन", "grammar", &["जीवनी"]), // no such kind
                answer(9, "x", "spelling", &["y"]),
            ],
        );
        let got: Vec<_> = found
            .iter()
            .map(|f| (f.s, f.word.as_str(), f.fixes.len()))
            .collect();
        assert_eq!(
            got,
            [
                (2.0, "दुरलब", 1),
                (3.0, "प्रशनों", 1),
                (11.0, "luck", 1),
                (12.0, "luck", 1)
            ]
        );

        let lines = Chunks {
            language: "hi".into(),
            model: "test".into(),
            terms: String::new(),
            chunks,
            ..Default::default()
        };
        write_json(&dir.join(LINES), &lines).unwrap();
        let sp = Spelling {
            words: mark(&lines.chunks),
            found,
            ..Spelling::default()
        };
        write_json(&dir.join(FILE), &sp).unwrap();
        let read = || read_json::<Chunks>(&dir.join(LINES)).unwrap().chunks;
        let shown = |c: &[Chunk]| view(&dir, c)["found"].as_array().unwrap().len();

        // A correction keeps the comma and the full stop of the word.
        fix_lines(&dir, 3.0, Some("प्रश्नों")).unwrap();
        fix_lines(&dir, 11.0, Some(" लक ")).unwrap();
        let now = read();
        assert_eq!(now[0].text, "जीवन के दुरलब प्रश्नों,");
        assert_eq!(now[0].words[3].w, "प्रश्नों,");
        assert_eq!(now[1].text, "Good लक. luck");
        assert_eq!(shown(&now), 4);
        assert_eq!(view(&dir, &now)["found"][1]["to"], "प्रश्नों");
        assert!(fix_lines(&dir, 3.0, Some("\n")).is_err());

        // Taken back: the word as it was heard.
        fix_lines(&dir, 3.0, None).unwrap();
        assert_eq!(read()[0].text, "जीवन के दुरलब प्रशनों,");
        assert!(view(&dir, &read())["found"][1]["to"].is_null());

        // A skipped word goes wherever it stands, a corrected one stays to be taken back.
        skip(&dir, Some("luck")).unwrap();
        assert_eq!(shown(&read()), 3);
        skip(&dir, None).unwrap();
        assert_eq!(shown(&read()), 4);

        // Heard again: other words, so the check is out of date and the old findings go.
        let other = vec![line(0.5, &["जीवन"])];
        assert_eq!(view(&dir, &other)["stale"], true);
        assert_eq!(shown(&other), 0);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
