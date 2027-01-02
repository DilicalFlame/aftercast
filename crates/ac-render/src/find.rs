//! Looks for words in all of a project: what is said, captions, titles, markers, the names of
//! its videos and their descriptions. What is found can be written another way, in one go.

use std::collections::BTreeMap;
use std::path::PathBuf;

use ac_post::{Ctx, read_json};
use serde::{Deserialize, Serialize};

use crate::edit::{self, Chunks};
use crate::seq::{self, Sequence, TrackKind, films};
use crate::{FULL, LIST, Result, Suggestions};

/// Where words stand.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Where {
    Line,
    Caption,
    Title,
    Marker,
    Name,
    Description,
}

/// One text of the project.
#[derive(Debug, Clone, PartialEq)]
pub struct Text {
    pub at: Where,
    /// The video whose timeline it is on, or whose name or description it is; `full` for the
    /// project's own.
    pub film: String,
    /// The line's number, the clip's or the marker's id, or which text of the video.
    pub id: String,
    /// The second of the recording it is at.
    pub t: Option<f64>,
    pub text: String,
}

/// Something found.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Found {
    /// Names it, to say which are to be changed.
    pub key: String,
    pub at: Where,
    pub film: String,
    pub id: String,
    pub t: Option<f64>,
    /// What stands before it, what was found, and what stands after it.
    pub before: String,
    pub found: String,
    pub after: String,
}

/// Every text there is, in the order it is listed.
pub fn texts(ctx: &Ctx) -> Result<Vec<Text>> {
    let mut out = Vec::new();
    let lines = read_json::<Chunks>(&ctx.derived("chunks.json")).ok();
    for (n, c) in lines.iter().flat_map(|l| &l.chunks).enumerate() {
        out.push(Text {
            at: Where::Line,
            film: FULL.into(),
            id: (n + 1).to_string(),
            t: Some(c.start),
            text: c.text.trim().to_owned(),
        });
    }
    for (place, s) in films::all(&ctx.dir)? {
        let film = film(ctx, &place);
        for c in &s.clips {
            let on = s.tracks.iter().find(|t| t.id == c.track).map(|t| t.kind);
            out.push(Text {
                at: if on == Some(TrackKind::Words) {
                    Where::Caption
                } else {
                    Where::Title
                },
                film: film.clone(),
                id: c.id.clone(),
                t: Some(c.start),
                text: c.text.clone(),
            });
        }
        out.extend(s.markers.iter().map(|m| Text {
            at: Where::Marker,
            film: film.clone(),
            id: m.id.clone(),
            t: m.clip.is_none().then_some(m.at),
            text: m.words.clone(),
        }));
    }
    for i in videos(ctx).iter().flat_map(|v| &v.items) {
        let own = [
            (Where::Name, "title", Some(&i.title)),
            (Where::Description, "hook", i.hook.as_ref()),
            (Where::Description, "description", i.description.as_ref()),
        ];
        out.extend(own.into_iter().filter_map(|(at, id, text)| {
            Some(Text {
                at,
                film: i.id.clone(),
                id: id.into(),
                t: i.ranges.first().map(|r| r.start),
                text: text?.clone(),
            })
        }));
    }
    out.push(Text {
        at: Where::Description,
        film: FULL.into(),
        id: "readme".into(),
        t: None,
        text: std::fs::read_to_string(ctx.session.readme()).unwrap_or_default(),
    });
    out.retain(|t| !t.text.trim().is_empty());
    out.sort_by_key(|t| t.at);
    Ok(out)
}

fn videos(ctx: &Ctx) -> Option<Suggestions> {
    read_json(&ctx.dir.join(LIST)).ok()
}

fn film(ctx: &Ctx, place: &std::path::Path) -> String {
    let own = (place != ctx.dir).then(|| place.file_stem()).flatten();
    own.map_or(FULL.into(), |s| s.to_string_lossy().into_owned())
}

/// Whether a letter belongs to a word, the signs on a letter with it.
fn in_word(c: char) -> bool {
    let sign = matches!(u32::from(c), 0x300..=0x36f | 0x900..=0xd7f | 0x200c..=0x200d);
    c.is_alphanumeric() || (sign && !matches!(c, '\u{964}' | '\u{965}'))
}

/// Where `what` stands in `text`, in letters of any case: from and to, in bytes.
pub fn places(text: &str, what: &str, whole: bool) -> Vec<(usize, usize)> {
    let low = |c: char| c.to_lowercase().next().unwrap_or(c);
    let what: Vec<char> = what.trim().chars().map(low).collect();
    let all: Vec<(usize, char)> = text.char_indices().collect();
    let (mut out, mut i) = (Vec::new(), 0);
    if what.is_empty() {
        return out;
    }
    while i + what.len() <= all.len() {
        let to = i + what.len();
        let same = (all[i..to].iter().zip(&what))
            .all(|((_, a), b)| low(*a) == *b || (a.is_whitespace() && b.is_whitespace()));
        let edge = |before: Option<&(usize, char)>, first: char| {
            !(in_word(first) && before.is_some_and(|b| in_word(b.1)))
        };
        let alone = edge(i.checked_sub(1).and_then(|i| all.get(i)), what[0])
            && edge(all.get(to), what[what.len() - 1]);
        if same && (alone || !whole) {
            out.push((all[i].0, all.get(to).map_or(text.len(), |c| c.0)));
            i = to;
        } else {
            i += 1;
        }
    }
    out
}

/// How much of a text is shown beside what was found.
const BESIDE: usize = 48;

fn found(t: &Text, k: usize, (from, to): (usize, usize)) -> Found {
    let before: Vec<char> = t.text[..from].chars().rev().take(BESIDE).collect();
    let line = |s: String| s.split(['\n', '\r']).collect::<Vec<_>>().join(" ");
    Found {
        key: format!("{}/{}/{}/{k}", name(t.at), t.film, t.id),
        at: t.at,
        film: t.film.clone(),
        id: t.id.clone(),
        t: t.t,
        before: line(before.into_iter().rev().collect()),
        found: t.text[from..to].to_owned(),
        after: line(t.text[to..].chars().take(BESIDE).collect()),
    }
}

pub fn name(at: Where) -> &'static str {
    match at {
        Where::Line => "line",
        Where::Caption => "caption",
        Where::Title => "title",
        Where::Marker => "marker",
        Where::Name => "name",
        Where::Description => "description",
    }
}

/// Everywhere `what` stands in the project.
pub fn find(ctx: &Ctx, what: &str, whole: bool) -> Result<Vec<Found>> {
    let all = texts(ctx)?;
    let of = |t: &Text| {
        let at = places(&t.text, what, whole).into_iter().enumerate();
        at.map(|(k, p)| found(t, k, p)).collect::<Vec<_>>()
    };
    Ok(all.iter().flat_map(of).collect())
}

/// Writes `to` in place of `what`: everywhere, or where `only` names it (see [`Found::key`]).
/// What was changed.
pub fn replace(
    ctx: &mut Ctx,
    what: &str,
    to: &str,
    whole: bool,
    only: Option<&[String]>,
) -> Result<Vec<Found>> {
    let (mut done, mut new) = (Vec::new(), Vec::new());
    for t in texts(ctx)? {
        let at = places(&t.text, what, whole).into_iter().enumerate();
        let at: Vec<(Found, (usize, usize))> = at
            .map(|(k, p)| (found(&t, k, p), p))
            .filter(|(f, _)| only.is_none_or(|o| o.contains(&f.key)))
            .collect();
        if at.is_empty() {
            continue;
        }
        let (mut text, mut last) = (String::new(), 0);
        for (_, (a, b)) in &at {
            text += &t.text[last..*a];
            text += to;
            last = *b;
        }
        text += &t.text[last..];
        done.extend(at.into_iter().map(|x| x.0));
        new.push((t, text));
    }
    write(ctx, &new)?;
    Ok(done)
}

/// Writes texts where they came from, each file once.
pub fn write(ctx: &mut Ctx, new: &[(Text, String)]) -> Result<()> {
    let mut lines: Vec<(usize, String)> = Vec::new();
    let mut seqs: BTreeMap<PathBuf, Sequence> = BTreeMap::new();
    let mut list: Option<Suggestions> = None;
    for (t, text) in new {
        match t.at {
            Where::Line => lines.push((t.id.parse().map_err(|_| "no such line")?, text.clone())),
            Where::Caption | Where::Title | Where::Marker => {
                let place = match t.film == FULL {
                    true => ctx.dir.clone(),
                    false => films::place(&ctx.dir, &t.film),
                };
                if !seqs.contains_key(&place) {
                    seqs.insert(place.clone(), seq::load(&place)?);
                }
                let s = seqs.get_mut(&place).expect("just put in");
                if t.at == Where::Marker {
                    if let Some(m) = s.markers.iter_mut().find(|m| m.id == t.id) {
                        m.words.clone_from(text);
                    }
                } else if let Some(c) = s.clips.iter_mut().find(|c| c.id == t.id) {
                    c.write(text);
                }
            }
            Where::Description if t.id == "readme" => {
                ac_core::write_atomic(&ctx.session.readme(), text).map_err(|e| e.to_string())?;
            }
            Where::Name | Where::Description => {
                if list.is_none() {
                    list = Some(read_json(&ctx.dir.join(LIST))?);
                }
                let items = list.iter_mut().flat_map(|l| &mut l.items);
                for i in items.filter(|i| i.id == t.film) {
                    match t.id.as_str() {
                        "title" => i.title.clone_from(text),
                        "hook" => i.hook = Some(text.clone()),
                        _ => i.description = Some(text.clone()),
                    }
                }
            }
        }
    }
    for (place, s) in &seqs {
        seq::save(place, s)?;
    }
    if let Some(l) = &list {
        ac_post::write_json(&ctx.dir.join(LIST), l)?;
    }
    if !lines.is_empty() {
        edit::rewrite_lines(ctx, &lines)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_whole_words_in_letters_of_any_case() {
        let t = "After cast, and aftercasts. AFTER CAST!";
        let got: Vec<&str> = (places(t, "after cast", true).iter())
            .map(|(a, b)| &t[*a..*b])
            .collect();
        assert_eq!(got, ["After cast", "AFTER CAST"]);
        assert_eq!(places(t, "aftercast", true), []);
        assert_eq!(places(t, "aftercast", false).len(), 1);
        // A sign on a letter is of the word: "kama" is not in "kamaa".
        assert_eq!(places("काम कामा।", "काम", true).len(), 1);
        assert_eq!(places("काम।", "काम", true).len(), 1);
        assert_eq!(places("a  b", " ", false), []);
    }
}
