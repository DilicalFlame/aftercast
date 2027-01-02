//! What is said put into other languages, line by line: `derived/lang/<code>.json`.
//!
//! Each line keeps the words it was made from, so a line that was changed is known to be old
//! and only that one is made again. By the model that reads the transcript, or by whoever
//! `ask` asks.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use ac_post::{Ctx, Word, read_json, write_json};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::edit::{self, Chunk, Chunks};
use crate::{Cut, LIST, Result, Suggestions, Timeline, reading, subs};

/// The languages offered: their codes and what they call themselves.
pub const LANGUAGES: [(&str, &str, &str); 24] = [
    ("en", "English", "English"),
    ("hi", "हिन्दी", "Hindi, in Devanagari"),
    ("bn", "বাংলা", "Bengali"),
    ("ta", "தமிழ்", "Tamil"),
    ("te", "తెలుగు", "Telugu"),
    ("mr", "मराठी", "Marathi"),
    ("gu", "ગુજરાતી", "Gujarati"),
    ("kn", "ಕನ್ನಡ", "Kannada"),
    ("ml", "മലയാളം", "Malayalam"),
    ("pa", "ਪੰਜਾਬੀ", "Punjabi, in Gurmukhi"),
    ("ur", "اردو", "Urdu"),
    ("ne", "नेपाली", "Nepali"),
    ("es", "Español", "Spanish"),
    ("fr", "Français", "French"),
    ("de", "Deutsch", "German"),
    ("pt", "Português", "Portuguese"),
    ("it", "Italiano", "Italian"),
    ("ru", "Русский", "Russian"),
    ("ar", "العربية", "Arabic"),
    ("id", "Bahasa Indonesia", "Indonesian"),
    ("tr", "Türkçe", "Turkish"),
    ("ja", "日本語", "Japanese"),
    ("ko", "한국어", "Korean"),
    ("zh", "中文", "Chinese, simplified"),
];

/// What a language calls itself, or its code.
pub fn name(code: &str) -> &str {
    (LANGUAGES.iter().find(|l| l.0 == code)).map_or(code, |l| l.1)
}

/// A line in another language.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Line {
    /// Where the line it is made from begins.
    pub at: f64,
    /// What that line said then.
    pub of: String,
    pub text: String,
    /// Written by hand: it stays until the owner has it made again.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub own: bool,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct Language {
    lines: Vec<Line>,
}

impl Language {
    /// The line made from `c`.
    fn of(&self, c: &Chunk) -> Option<&Line> {
        let i = self.lines.partition_point(|l| l.at < c.start - 0.05);
        let near = self.lines[i..].iter();
        near.take_while(|l| l.at < c.start + 0.05)
            .find(|l| l.is_of(c))
    }
}

impl Line {
    /// Whether it is `c` in this language. A sound may begin with what is said over it: that
    /// stands in brackets.
    fn is_of(&self, c: &Chunk) -> bool {
        (self.at - c.start).abs() < 0.05 && self.of.starts_with('[') == c.text.starts_with('[')
    }
}

/// A line to put into another language.
#[derive(Debug, Clone, Serialize)]
pub struct Asked {
    pub s: usize,
    pub text: String,
    /// The letters that can be read in the time it has.
    pub most: usize,
}

/// What is asked of whoever does it.
#[derive(Debug)]
pub struct Task {
    pub to: &'static str,
    pub context: String,
    /// Names and terms of the series, which stay as they are.
    pub words: Vec<String>,
    /// The lines before, for the sense.
    pub before: Vec<String>,
    pub lines: Vec<Asked>,
}

/// Somebody who does it: each line by its number, in the other language.
pub type Ask<'a> = dyn Fn(&Task) -> Result<Vec<(usize, String)>> + 'a;

/// Asked at once by somebody who is not the model here.
const AT_ONCE: usize = 60;

/// Where the words of a project in a language are.
pub fn place(dir: &Path, code: &str) -> PathBuf {
    dir.join("derived/lang").join(format!("{code}.json"))
}

fn path(ctx: &Ctx, code: &str) -> PathBuf {
    place(&ctx.dir, code)
}

fn load(ctx: &Ctx, code: &str) -> Language {
    read_json(&path(ctx, code)).unwrap_or_default()
}

fn known(code: &str) -> Result<&'static str> {
    (LANGUAGES.iter().find(|l| l.0 == code))
        .map(|l| l.2)
        .ok_or_else(|| {
            let all: Vec<&str> = LANGUAGES.iter().map(|l| l.0).collect();
            format!("{code} is not among the languages: {}", all.join(", "))
        })
}

/// The languages the project has its words in.
pub fn codes(dir: &Path) -> Vec<String> {
    let mut all: Vec<String> = (fs::read_dir(dir.join("derived/lang")).into_iter().flatten())
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().into_string().ok()?;
            let code = name.strip_suffix(".json")?;
            known(code).is_ok().then(|| code.to_owned())
        })
        .collect();
    all.sort_by_key(|c| LANGUAGES.iter().position(|l| l.0 == c));
    all
}

/// The lines worth putting into another language: those heard in the edit or in a video.
fn wanted(ctx: &Ctx, all: &[Chunk]) -> Result<Vec<bool>> {
    let removed = edit::removed(&edit::load(&ctx.dir)?);
    let list = read_json::<Suggestions>(&ctx.dir.join(LIST));
    let videos = list.map_or(Vec::new(), |l| l.items);
    let in_video = |t: f64| {
        let mut all = videos.iter().flat_map(|i| &i.ranges);
        all.any(|r| (r.start..r.end).contains(&t))
    };
    let gone = |t: f64| removed.iter().any(|r| (r[0]..r[1]).contains(&t));
    let heard = |c: &Chunk| {
        let middle = (c.start + c.end) / 2.0;
        !c.is_noise() && (!gone(middle) || in_video(middle))
    };
    Ok(all.iter().map(heard).collect())
}

/// A language as the editor shows it.
#[derive(Debug, Serialize)]
pub struct Shown {
    pub code: String,
    pub name: String,
    /// By the number of the line: what it says, whether its line was changed since, and how
    /// quick it is to read.
    pub lines: BTreeMap<usize, Said>,
    /// How many have to be made, or made again.
    pub left: usize,
}

#[derive(Debug, Serialize)]
pub struct Said {
    pub text: String,
    pub old: bool,
    pub pace: f64,
    pub level: u8,
}

/// The project's words in every language they are in.
pub fn shown(ctx: &Ctx, all: &[Chunk]) -> Result<Vec<Shown>> {
    let codes = codes(&ctx.dir);
    if codes.is_empty() {
        return Ok(Vec::new());
    }
    let wanted = wanted(ctx, all)?;
    let limits = reading::limits(ctx.config.post.reading);
    let of = |code: String| {
        let kept = load(ctx, &code);
        let mut lines = BTreeMap::new();
        let mut left = 0;
        for (i, c) in all.iter().enumerate() {
            let line = kept.of(c);
            let old = line.is_some_and(|l| l.of != c.text);
            left += usize::from(wanted[i] && (line.is_none() || old));
            if let Some(l) = line {
                let (pace, level) = reading::of(&l.text, c.end - c.start, limits);
                // A sound is read with what is said over it.
                let level = if c.is_sound() { 0 } else { level };
                let text = l.text.clone();
                lines.insert(
                    i + 1,
                    Said {
                        text,
                        old,
                        pace,
                        level,
                    },
                );
            }
        }
        Shown {
            name: name(&code).to_owned(),
            code,
            lines,
            left,
        }
    };
    Ok(codes.into_iter().map(of).collect())
}

/// Puts the lines that are not yet in `code`, and those changed since, into it. `ask`: who
/// does it, in place of the model that reads the transcript. Returns how many were made.
pub fn translate(ctx: &mut Ctx, code: &str, ask: Option<&Ask>) -> Result<usize> {
    let to = known(code)?;
    let all = edit::chunks(ctx, false)?;
    let wanted = wanted(ctx, &all.chunks)?;
    let mut kept = load(ctx, code);
    // Lines that are gone go.
    (kept.lines).retain(|l| {
        let mut all = all.chunks.iter();
        all.any(|c| l.is_of(c))
    });
    let quick = reading::limits(ctx.config.post.reading)[0];
    let todo: Vec<Asked> = (all.chunks.iter().enumerate())
        .filter(|(i, c)| wanted[*i] && kept.of(c).is_none_or(|l| l.of != c.text))
        .map(|(i, c)| Asked {
            s: i + 1,
            text: c.text.clone(),
            most: ((c.end - c.start) * (quick - 1.0)).max(12.0) as usize,
        })
        .collect();
    // Said in that language already.
    let same = |a: &Asked| {
        let own = all.chunks[a.s - 1].lang.as_deref();
        own.unwrap_or(&all.language) == code
    };
    let (ready, todo): (Vec<Asked>, Vec<Asked>) = todo.into_iter().partition(same);
    let mut keep = |ctx: &Ctx, got: Vec<(usize, String)>| -> Result<usize> {
        let mut n = 0;
        for (s, text) in got {
            let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
            let Some(c) = s.checked_sub(1).and_then(|i| all.chunks.get(i)) else {
                continue;
            };
            if text.is_empty() {
                continue;
            }
            put(&mut kept, c, text, false);
            n += 1;
        }
        write_json(&path(ctx, code), &kept)?;
        Ok(n)
    };
    fs::create_dir_all(ctx.derived("lang")).map_err(|e| e.to_string())?;
    let mut done = keep(ctx, ready.into_iter().map(|a| (a.s, a.text)).collect())?;
    if todo.is_empty() {
        return Ok(done);
    }
    let words = [&ctx.config.post.series_words, &ctx.config.post.vocabulary];
    let words: Vec<String> = words.into_iter().flatten().cloned().collect();
    ctx.begin_task("translating", ctx.derived("logs/edit.log"));
    let made = (|| {
        let Some(ask) = ask else {
            let tasks = json!({
                "context": ac_post::context(ctx),
                "to": to,
                "words": words,
                "lines": todo,
            });
            let got = ac_post::ask_model(ctx, "translate", "translator", &tasks)?;
            #[derive(Deserialize)]
            struct Answer {
                s: usize,
                text: String,
            }
            let got: Vec<Answer> = serde_json::from_value(got["answers"].clone())
                .map_err(|e| format!("the model's answer: {e}"))?;
            return keep(ctx, got.into_iter().map(|a| (a.s, a.text)).collect());
        };
        let mut n = 0;
        for (i, lines) in todo.chunks(AT_ONCE).enumerate() {
            if ctx.stopping() {
                return Err(ac_post::tool::STOPPED.into());
            }
            let first = lines[0].s;
            let before = all.chunks[first.saturating_sub(4)..first - 1].iter();
            let got = ask(&Task {
                to,
                context: ac_post::context(ctx),
                words: words.clone(),
                before: before.map(|c| c.text.clone()).collect(),
                lines: lines.to_vec(),
            })?;
            // Kept as it comes: what is made is made.
            n += keep(ctx, got)?;
            ctx.set_progress(((i + 1) * AT_ONCE) as f64 / todo.len() as f64);
        }
        Ok(n)
    })();
    ctx.end();
    done += made?;
    match done {
        0 => Err("nothing came back: try again".into()),
        n => Ok(n),
    }
}

fn put(all: &mut Language, c: &Chunk, text: String, own: bool) {
    all.lines.retain(|l| !l.is_of(c));
    let i = all.lines.partition_point(|l| l.at < c.start);
    let of = c.text.clone();
    all.lines.insert(
        i,
        Line {
            at: c.start,
            of,
            text,
            own,
        },
    );
}

/// Writes line `n` (from 1) in `code` by hand. Nothing: it is made anew the next time.
pub fn write(ctx: &Ctx, code: &str, n: usize, text: &str) -> Result<()> {
    known(code)?;
    let all: Chunks = read_json(&ctx.derived("chunks.json"))?;
    let c = n.checked_sub(1).and_then(|i| all.chunks.get(i));
    let c = c.ok_or_else(|| format!("there is no line {n}"))?;
    let mut kept = load(ctx, code);
    match text.trim() {
        "" => kept.lines.retain(|l| !l.is_of(c)),
        text => put(&mut kept, c, text.to_owned(), true),
    }
    write_json(&path(ctx, code), &kept)
}

/// Takes a language out of the project.
pub fn remove(ctx: &Ctx, code: &str) -> Result<()> {
    known(code)?;
    let path = path(ctx, code);
    fs::remove_file(&path).map_err(|e| format!("{}: {e}", path.display()))
}

/// The words of every language, each where the line it is made from is said: a longer one
/// takes longer. For captions.
pub(crate) fn words(ctx: &Ctx) -> BTreeMap<String, Vec<Word>> {
    let codes = codes(&ctx.dir);
    if codes.is_empty() {
        return BTreeMap::new();
    }
    let all: Chunks = read_json(&ctx.derived("chunks.json")).unwrap_or_default();
    let of = |code: String| {
        let kept = load(ctx, &code);
        let lines = all.chunks.iter().filter_map(|c| Some((c, kept.of(c)?)));
        let words = lines.flat_map(|(c, l)| {
            let said = match c.is_sound() {
                true => vec![(c.start, c.end, l.text.clone())],
                false => subs::shared(&l.text, c.start, c.end),
            };
            let word = |(start, end, w)| Word {
                w,
                start,
                end,
                who: c.who,
                sound: c.is_sound(),
                ..Word::default()
            };
            said.into_iter().map(word).collect::<Vec<_>>()
        });
        let words = words.collect();
        (code, words)
    };
    codes.into_iter().map(of).collect()
}

/// The words in a language (none: as they are said) as a captions file, `cuts` of the
/// recording one after another, each moment moved by `at`.
pub fn srt(
    ctx: &Ctx,
    code: Option<&str>,
    cuts: &[Cut],
    at: &dyn Fn(f64) -> Option<f64>,
) -> Result<String> {
    let tl = Timeline::load(ctx)?;
    let words = match code {
        None => &tl.words,
        Some(code) => (tl.langs.get(code)).ok_or_else(|| format!("no words in {code} yet"))?,
    };
    let mut all = subs::captions(words, cuts, None, None);
    all.retain_mut(|c| match (at(c.start), at(c.end)) {
        (Some(from), Some(to)) if from >= 0.0 && to > from => {
            (c.start, c.end) = (from, to);
            true
        }
        _ => false,
    });
    Ok(subs::captions_srt(&all))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_that_changed_is_old_and_only_that_one() {
        let line = |start: f64, text: &str| Chunk {
            start,
            end: start + 2.0,
            text: text.into(),
            ..Chunk::default()
        };
        let mut lines = [line(0.0, "एक"), line(2.0, "दो"), line(4.0, "तीन")];
        let mut all = Language::default();
        for (c, text) in lines.iter().zip(["one", "two", "three"]).rev() {
            put(&mut all, c, text.into(), false);
        }
        put(&mut all, &lines[1], "two!".into(), true);
        let at: Vec<f64> = all.lines.iter().map(|l| l.at).collect();
        assert_eq!(at, [0.0, 2.0, 4.0]);
        lines[1].text = "दूसरा".into();
        let old: Vec<bool> = lines
            .iter()
            .map(|c| all.of(c).unwrap().of != c.text)
            .collect();
        assert_eq!(old, [false, true, false]);
        assert_eq!(all.of(&lines[1]).unwrap().text, "two!");
        assert_eq!(all.of(&line(3.0, "x")), None);
        // A sound at the start of a line is a line of its own.
        assert_eq!(all.of(&line(0.0, "[music]")), None);
        put(&mut all, &line(0.0, "[music]"), "[song]".into(), false);
        assert_eq!(all.of(&line(0.0, "[music]")).unwrap().text, "[song]");
        assert_eq!(all.of(&lines[0]).unwrap().text, "one");
    }
}
