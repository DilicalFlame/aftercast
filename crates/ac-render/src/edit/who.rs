//! Who says each line, their names, and the voices a series knows.
//!
//! A line two people share is divided where the voice changes. A voice is remembered only when
//! the owner says so: as numbers in `templates/<series>/voices.json`, on this computer.

use ac_core::config::SeriesPost;
use ac_post::who::{self, Voice, alike};

use super::*;

/// A voice as near as this to one the series knows is that person. The same one in another
/// recording is at 0.9, another person at most at 0.5.
const KNOWN: f64 = 0.65;
/// Fewer words than this, in less than this long, do not divide a line: a nod, a wrong guess.
const TURN_WORDS: usize = 2;
const TURN_S: f64 = 0.5;

/// Somebody who speaks: how long, and where the voice is best heard.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Heardof {
    pub n: u32,
    pub name: String,
    pub seconds: f64,
    pub samples: Vec<[f64; 2]>,
    /// The series knows this voice by its name.
    pub known: bool,
}

/// A voice the series knows.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct Known {
    name: String,
    voice: Voice,
}

fn voices_file(ctx: &Ctx) -> Result<PathBuf> {
    let of = SeriesPost::of(&ctx.home, &ctx.config, &ctx.session.meta.series);
    Ok(of
        .map_err(|e| e.to_string())?
        .0
        .with_file_name("voices.json"))
}

fn voices(ctx: &Ctx) -> Result<Vec<Known>> {
    let path = voices_file(ctx)?;
    match path.exists() {
        true => read_json(&path),
        false => Ok(Vec::new()),
    }
}

/// The people of the lines, as they first speak.
pub fn people(ctx: &Ctx, all: &Chunks) -> Vec<Heardof> {
    let known = voices(ctx).unwrap_or_default();
    let of = |p: &Person| {
        let mine = || {
            all.chunks
                .iter()
                .filter(|c| c.who == Some(p.n) && c.is_said())
        };
        let mut best: Vec<&Chunk> = mine().collect();
        best.sort_by(|a, b| (b.end - b.start).total_cmp(&(a.end - a.start)));
        let mut samples: Vec<[f64; 2]> = (best.iter().take(3))
            .map(|c| [c.start, c.end.min(c.start + 6.0)])
            .collect();
        samples.sort_by(|a, b| a[0].total_cmp(&b[0]));
        Heardof {
            n: p.n,
            name: p.name.clone(),
            seconds: crate::round_ms(mine().map(|c| c.end - c.start).sum()),
            samples,
            known: !p.name.is_empty() && known.iter().any(|k| k.name == p.name),
        }
    };
    all.people.iter().map(of).collect()
}

/// Finds out who says each line. `count`: how many people there are, or 0 to find that out
/// too. Names given before stay with whoever says most of the same.
pub fn find_who(ctx: &mut Ctx, count: usize) -> Result<Vec<Heardof>> {
    source(ctx)?;
    let mut all = chunks(ctx, false)?;
    let said: Vec<usize> = (0..all.chunks.len())
        .filter(|&i| all.chunks[i].is_said() && all.chunks[i].heard.is_none())
        .collect();
    let words: Vec<Vec<[f64; 2]>> = said.iter().map(|&i| spans(&all.chunks[i])).collect();
    if words.is_empty() {
        return Err("nothing is said here".into());
    }
    let heard = who::hear(ctx, &words, count)?;
    let named = names(&all, &said, &heard, &voices(ctx)?);
    for (&i, run) in said.iter().zip(&heard.words).rev() {
        let parts = divided(&all.chunks[i], run);
        all.chunks.splice(i..=i, parts);
    }
    all.people = named;
    tidy(&mut all);
    save_lines(ctx, &all)?;
    Ok(people(ctx, &all))
}

/// Where the words of a line are; of an old one without them, the line.
fn spans(c: &Chunk) -> Vec<[f64; 2]> {
    match c.words.is_empty() {
        true => vec![[c.start, c.end]],
        false => c.words.iter().map(|w| [w.s, w.e]).collect(),
    }
}

/// The people found, with the names of those the series knows, else of those who said most of
/// the same before.
fn names(all: &Chunks, said: &[usize], heard: &who::Heard, known: &[Known]) -> Vec<Person> {
    let mut out: Vec<Person> = Vec::new();
    let mut given: Vec<String> = Vec::new();
    for (k, voice) in heard.voices.iter().enumerate() {
        let n = k as u32 + 1;
        let near = (known.iter())
            .map(|o| (alike(&o.voice, voice), &o.name))
            .filter(|o| o.0 >= KNOWN)
            .max_by(|a, b| a.0.total_cmp(&b.0))
            .map(|o| o.1.clone());
        let before = || {
            let share = |p: &&Person| -> usize {
                let theirs = said.iter().zip(&heard.words);
                let theirs = theirs.filter(|(i, _)| all.chunks[**i].who == Some(p.n));
                theirs
                    .map(|(_, r)| r.iter().filter(|w| **w == n).count())
                    .sum()
            };
            let most = heard.words.iter().flatten().filter(|w| **w == n).count();
            let of = all.people.iter().filter(|p| !p.name.is_empty());
            let best = of.max_by_key(share).filter(|p| share(p) * 2 > most);
            best.map(|p| p.name.clone())
        };
        let name = near.or_else(before).filter(|name| !given.contains(name));
        given.extend(name.clone());
        out.push(Person {
            n,
            name: name.unwrap_or_default(),
        });
    }
    out
}

/// A line as one for each run of words of one person.
fn divided(c: &Chunk, whose: &[u32]) -> Vec<Chunk> {
    // (first word, who), runs too short to be a turn given to who spoke before.
    let mut runs: Vec<(usize, u32)> = Vec::new();
    for (i, &n) in whose.iter().enumerate() {
        if runs.last().is_none_or(|r| r.1 != n) {
            runs.push((i, n));
        }
    }
    let at = spans(c);
    let mut kept: Vec<(usize, u32)> = Vec::new();
    for (k, &(from, n)) in runs.iter().enumerate() {
        let to = runs.get(k + 1).map_or(whose.len(), |r| r.0);
        let long = to - from >= TURN_WORDS || at[to - 1][1] - at[from][0] >= TURN_S;
        match kept.last() {
            Some(l) if !long || l.1 == n => {}
            // A short beginning goes with what comes after it.
            None if !long && runs.len() > 1 => {}
            _ => kept.push((if kept.is_empty() { 0 } else { from }, n)),
        }
    }
    let who = |n: u32| (n > 0).then_some(n);
    if kept.len() < 2 || c.words.len() != whose.len() {
        return vec![Chunk {
            who: who(kept.first().map_or(0, |k| k.1)),
            ..c.clone()
        }];
    }
    let edge = |k: usize| match kept.get(k) {
        Some(&(0, _)) => c.start,
        Some(&(i, _)) => crate::round_ms((c.words[i - 1].e.min(c.words[i].s) + c.words[i].s) / 2.0),
        None => c.end,
    };
    let part = |k: usize| {
        let to = kept.get(k + 1).map_or(whose.len(), |r| r.0);
        let words = c.words[kept[k].0..to].to_vec();
        let text: Vec<&str> = words.iter().map(|w| w.w.trim()).collect();
        Chunk {
            start: edge(k),
            end: edge(k + 1),
            text: text.join(" "),
            who: who(kept[k].1),
            words,
            ..c.clone()
        }
    };
    (0..kept.len()).map(part).collect()
}

/// Nobody who says nothing any more, and the numbers from 1 as they first speak.
fn tidy(all: &mut Chunks) {
    let mut order: Vec<u32> = Vec::new();
    for n in all.chunks.iter().filter_map(|c| c.who) {
        if !order.contains(&n) {
            order.push(n);
        }
    }
    let new = |n: u32| order.iter().position(|o| *o == n).map(|i| i as u32 + 1);
    for c in &mut all.chunks {
        c.who = c.who.and_then(new);
    }
    let old = std::mem::take(&mut all.people);
    let of = |(i, n): (usize, &u32)| Person {
        n: i as u32 + 1,
        name: (old.iter().find(|p| p.n == *n)).map_or(String::new(), |p| p.name.clone()),
    };
    all.people = order.iter().enumerate().map(of).collect();
}

/// The lines, changed by `work` and written again with every file made from them.
fn changing(ctx: &mut Ctx, work: impl FnOnce(&mut Chunks) -> Result<()>) -> Result<()> {
    let mut all: Chunks = read_json(&ctx.derived(CHUNKS))?;
    work(&mut all)?;
    tidy(&mut all);
    save_lines(ctx, &all)
}

fn person(all: &mut Chunks, n: u32) -> Result<&mut Person> {
    (all.people.iter_mut().find(|p| p.n == n))
        .ok_or_else(|| format!("there is no voice {n} here: find out who spoke first"))
}

/// Says who a voice is. A name somebody else here has makes the two one.
pub fn name_who(ctx: &mut Ctx, n: u32, name: &str) -> Result<()> {
    let name = name.split_whitespace().collect::<Vec<_>>().join(" ");
    if name.chars().count() > 60 {
        return Err("a name has at most 60 letters".into());
    }
    changing(ctx, |all| {
        person(all, n)?.name.clone_from(&name);
        let same = all
            .people
            .iter()
            .find(|p| p.n != n && !name.is_empty() && p.name == name);
        if let Some(other) = same.map(|p| p.n) {
            for c in all.chunks.iter_mut().filter(|c| c.who == Some(n)) {
                c.who = Some(other);
            }
        }
        Ok(())
    })
}

/// Gives lines (by their numbers, from 1) to voice `n`; one past the last is somebody new.
pub fn lines_who(ctx: &mut Ctx, lines: &[usize], n: u32) -> Result<()> {
    changing(ctx, |all| {
        if n == 0 || n as usize > all.people.len() + 1 {
            return Err(format!("there is no voice {n} here"));
        }
        for l in lines {
            let c = l.checked_sub(1).and_then(|i| all.chunks.get_mut(i));
            c.ok_or_else(|| format!("there is no line {l}"))?.who = Some(n);
        }
        Ok(())
    })
}

/// Keeps what this voice is like with the series, so that its next recordings know the name.
/// Only when the owner says so.
pub fn remember_who(ctx: &mut Ctx, n: u32) -> Result<String> {
    let mut all: Chunks = read_json(&ctx.derived(CHUNKS))?;
    let name = person(&mut all, n)?.name.clone();
    if name.is_empty() {
        return Err("say who it is first".into());
    }
    let mut mine: Vec<[f64; 2]> = (all.chunks.iter())
        .filter(|c| c.who == Some(n) && c.is_said() && c.heard.is_none())
        .map(|c| [c.start, c.end])
        .collect();
    mine.sort_by(|a, b| (b[1] - b[0]).total_cmp(&(a[1] - a[0])));
    mine.truncate(20);
    let voice = who::voice(ctx, &mine)?;
    let mut known = voices(ctx)?;
    known.retain(|k| k.name != name);
    known.push(Known {
        name: name.clone(),
        voice,
    });
    let path = voices_file(ctx)?;
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    write_json(&path, &known)?;
    Ok(name)
}

/// Nothing of this voice stays with the series. Names in projects stay as they are.
pub fn forget_who(ctx: &Ctx, name: &str) -> Result<()> {
    let mut known = voices(ctx)?;
    let before = known.len();
    known.retain(|k| k.name != name);
    if known.len() == before {
        return Err(format!("{name} is not a voice this series knows"));
    }
    let path = voices_file(ctx)?;
    match known.is_empty() {
        true => fs::remove_file(&path).map_err(|e| format!("{}: {e}", path.display())),
        false => write_json(&path, &known),
    }
}

/// The names of the voices the series knows.
pub fn known_who(ctx: &Ctx) -> Vec<String> {
    let all = voices(ctx).unwrap_or_default();
    all.into_iter().map(|k| k.name).collect()
}

/// What was said about old lines goes to those heard anew in their place: who says each, by
/// the time they share, and the sounds written between them.
pub(super) fn carried(old: &[Chunk], new: &mut Vec<Chunk>) {
    for c in new.iter_mut().filter(|c| c.who.is_none()) {
        let share = |o: &&Chunk| o.end.min(c.end) - o.start.max(c.start);
        let best = old.iter().filter(|o| o.who.is_some() && share(o) > 0.0);
        let best = best.max_by(|a, b| share(a).total_cmp(&share(b)));
        c.who = best.and_then(|o| o.who);
    }
    new.extend(old.iter().filter(|o| o.is_sound()).cloned());
    new.sort_by(|a, b| a.start.total_cmp(&b.start));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(start: f64, words: &[&str]) -> Chunk {
        let of = |(i, w): (usize, &&str)| ChunkWord {
            w: (*w).to_owned(),
            s: start + i as f64,
            e: start + i as f64 + 0.8,
            p: 1.0,
        };
        Chunk {
            start,
            end: start + words.len() as f64,
            text: words.join(" "),
            words: words.iter().enumerate().map(of).collect(),
            ..Chunk::default()
        }
    }

    #[test]
    fn a_line_is_divided_where_the_voice_changes() {
        let c = line(10.0, &["are", "you", "coming", "yes", "I", "am"]);
        let parts = divided(&c, &[1, 1, 1, 2, 2, 2]);
        let got: Vec<(f64, f64, &str, Option<u32>)> = (parts.iter())
            .map(|p| (p.start, p.end, p.text.as_str(), p.who))
            .collect();
        assert_eq!(
            got,
            [
                (10.0, 12.9, "are you coming", Some(1)),
                (12.9, 16.0, "yes I am", Some(2))
            ]
        );
        // One quick word between is no turn, at the start neither.
        let mut quick = c.clone();
        for w in &mut quick.words {
            w.e = w.s + 0.2;
        }
        for (whose, who) in [([1, 1, 2, 1, 1, 1], 1), ([2, 1, 1, 1, 1, 1], 1)] {
            let parts = divided(&quick, &whose);
            assert_eq!((parts.len(), parts[0].who), (1, Some(who)));
        }
        assert_eq!(divided(&c, &[0; 6])[0].who, None);
    }

    #[test]
    fn numbers_follow_who_speaks_first_and_names_stay() {
        let mut all = Chunks {
            chunks: vec![line(0.0, &["a"]), line(5.0, &["b"]), line(9.0, &["c"])],
            people: [(1, "Ravi"), (2, ""), (3, "Asha")]
                .map(|(n, name)| Person {
                    n,
                    name: name.into(),
                })
                .into(),
            ..Chunks::default()
        };
        for (c, n) in all.chunks.iter_mut().zip([3, 1, 3]) {
            c.who = Some(n);
        }
        tidy(&mut all);
        let who: Vec<Option<u32>> = all.chunks.iter().map(|c| c.who).collect();
        assert_eq!(who, [Some(1), Some(2), Some(1)]);
        let names: Vec<&str> = all.people.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, ["Asha", "Ravi"]);
        // Heard again: whoever said most of it then says it now.
        let mut new = vec![line(0.2, &["A"]), line(5.0, &["b", "c"])];
        carried(&all.chunks, &mut new);
        assert_eq!((new[0].who, new[1].who), (Some(1), Some(2)));
    }

    #[test]
    fn old_lines_are_written_as_they_were() {
        let old = r#"{"language":"hi","model":"m","chunks":[{"start":0.0,"end":1.0,"text":"a","p":0.9,"no_speech":0.0,"db":0.0}]}"#;
        let read: Chunks = serde_json::from_str(old).unwrap();
        assert_eq!(serde_json::to_string(&read).unwrap(), old);
    }
}
