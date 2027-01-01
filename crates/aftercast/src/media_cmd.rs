//! The files a project uses (`ac_render::media`): which they are, where those went that are
//! gone, and the cuts in one. The page and the commands ask here.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use ac_core::home::Home;
use ac_library::assets::{self as lib, Catalog};
use ac_post::{Ctx, tool};
use ac_render::media::{self, Shelf};
use ac_render::seq::{self, Sequence};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::{assets_cmd, board_cmd};

type Words<T> = std::result::Result<T, String>;
/// A file by what the timeline calls it, and where it is.
pub type Place = (String, PathBuf);

/// The least a picture has to change to be thought a cut at all; how sure is asked of these.
const MAYBE: f64 = 4.0;
/// How sure it is at first.
pub const SURE: f64 = 10.0;

/// A project's files by what the timeline calls them: those brought in, and those it plays.
/// What was made here (`elements/`) is not one of them.
pub fn files(cat: Option<&Catalog>, dir: &Path, seq: &Sequence) -> Vec<Place> {
    let mut all: Vec<Place> = fs::read_dir(dir.join("imports"))
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_file() && lib::kind_of(p).is_some())
        .map(|p| {
            let name = p.file_name().unwrap_or_default().to_string_lossy();
            (format!("imports/{name}"), p.clone())
        })
        .collect();
    for c in &seq.clips {
        let Some(key) = media::key(c.asset, c.file.as_deref()) else {
            continue;
        };
        if key.starts_with("elements/") || all.iter().any(|a| a.0 == key) {
            continue;
        }
        let path = match c.asset {
            Some(id) => cat
                .and_then(|cat| cat.get(id).ok().flatten())
                .map(|a| a.path),
            None => Some(dir.join(&key)),
        };
        all.extend(path.map(|p| (key, p)));
    }
    all.sort();
    all
}

/// The list, with what is new asked what it is.
pub fn shelf(home: &Home, ctx: &Ctx, seq: &Sequence) -> Words<(Arc<Shelf>, Vec<Place>)> {
    let cat = assets_cmd::open(home).ok();
    let all = files(cat.as_ref(), &ctx.dir, seq);
    let ffprobe = ctx.config.paths.ffmpeg.with_file_name("ffprobe");
    Ok((media::refresh(&ctx.dir, &ffprobe, &all)?, all))
}

/// A file that is gone, and where it is now.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Found {
    pub key: String,
    pub path: PathBuf,
}

/// Looks for files that are gone, by their name and size, and by what they begin with when they
/// have another name. `near`: a folder, or one file of it, to look in; else in the places people
/// keep such files in.
pub fn find(home: &Home, lost: &[Place], shelf: &Shelf, near: Option<&Path>) -> Vec<Found> {
    let mut dirs: Vec<(PathBuf, u8)> = Vec::new();
    match near {
        Some(p) if p.is_dir() => dirs.push((p.to_owned(), 6)),
        Some(p) => dirs.extend(p.parent().map(|d| (d.to_owned(), 6))),
        None => {
            dirs.push((assets_cmd::library_dir(home), 4));
            if let Some(own) = std::env::home_dir() {
                for d in [
                    "Downloads",
                    "Videos",
                    "Music",
                    "Pictures",
                    "Documents",
                    "Desktop",
                ] {
                    dirs.push((own.join(d), 3));
                }
            }
        }
    }
    let mut all: Vec<(PathBuf, u64)> = Vec::new();
    for (dir, deep) in dirs {
        walk(&dir, deep, &mut all);
    }
    let mut out: Vec<Found> = Vec::new();
    for (key, was) in lost {
        let known = shelf
            .files
            .get(key)
            .map(|e| &e.facts)
            .filter(|f| f.bytes > 0);
        let name = was.file_name().unwrap_or_default();
        let named = |p: &Path| p.file_name().is_some_and(|n| n.eq_ignore_ascii_case(name));
        let other = other_drive(was);
        let same_size = |x: &&(PathBuf, u64)| known.is_none_or(|k| k.bytes == x.1);
        let found = other
            .or_else(|| {
                let all = all.iter().filter(same_size);
                all.clone().find(|x| named(&x.0)).map(|x| x.0.clone())
            })
            .or_else(|| {
                let k = known.filter(|k| !k.print.is_empty())?;
                let same = |x: &&(PathBuf, u64)| media::print(&x.0).as_ref() == Some(&k.print);
                all.iter().filter(same_size).find(same).map(|x| x.0.clone())
            });
        if let Some(path) = found {
            out.push(Found {
                key: key.clone(),
                path,
            });
        }
    }
    // The rest may be where the others went, from the folder they were in together.
    let went: Vec<(PathBuf, PathBuf)> = (out.iter())
        .filter_map(|f| {
            let was = &lost.iter().find(|l| l.0 == f.key)?.1;
            let mut pair = (was.clone(), f.path.clone());
            while pair.0.file_name() == pair.1.file_name() && pair.0.pop() && pair.1.pop() {}
            Some(pair)
        })
        .collect();
    for (key, was) in lost {
        if out.iter().any(|f| f.key == *key) {
            continue;
        }
        let there = went.iter().find_map(|(old, new)| {
            let p = new.join(was.strip_prefix(old).ok()?);
            p.is_file().then_some(p)
        });
        out.extend(there.map(|path| Found {
            key: key.clone(),
            path,
        }));
    }
    out
}

/// The same place on another drive: one that has another letter today.
fn other_drive(was: &Path) -> Option<PathBuf> {
    let old = was.to_string_lossy();
    let rest = old.get(1..).filter(|r| r.starts_with(':'))?;
    let mut all = (b'A'..=b'Z').map(|d| PathBuf::from(format!("{}{rest}", d as char)));
    all.find(|p| p.is_file())
}

fn walk(dir: &Path, deep: u8, out: &mut Vec<(PathBuf, u64)>) {
    for e in fs::read_dir(dir).into_iter().flatten().flatten() {
        // A link is not followed: it may lead back up.
        match e.file_type() {
            Ok(t) if t.is_dir() && deep > 0 => walk(&e.path(), deep - 1, out),
            Ok(t) if t.is_file() && lib::kind_of(&e.path()).is_some() => {
                out.push((e.path(), e.metadata().map_or(0, |m| m.len())));
            }
            _ => {}
        }
    }
}

/// Files are somewhere else now: every timeline, the list and the library follow. Nothing on the
/// disk is moved.
pub fn moved(home: &Home, dir: &Path, files: &[Found]) -> Words<()> {
    let mut every = seq::films::all(dir)?;
    let mut to: HashMap<String, String> = HashMap::new();
    for f in files {
        if !f.path.is_file() || lib::kind_of(&f.path).is_none() {
            return Err(format!("{}: this is no file to play", f.path.display()));
        }
        let path = std::path::absolute(&f.path).map_err(|e| e.to_string())?;
        if let Some(id) = f.key.strip_prefix('a').and_then(|n| n.parse().ok()) {
            let cat = assets_cmd::open(home).map_err(|e| e.to_string())?;
            let a = cat.get(id).map_err(|e| e.to_string())?;
            let a = a.ok_or_else(|| format!("no asset {id} in the library"))?;
            cat.moved(&a.path, &path, &a.branch)
                .map_err(|e| e.to_string())?;
        } else {
            to.insert(f.key.clone(), path.to_string_lossy().replace('\\', "/"));
        }
    }
    for c in every.iter_mut().flat_map(|(_, s)| &mut s.clips) {
        let key = media::key(None, c.file.as_deref());
        if let Some(new) = key.and_then(|k| to.get(&k)) {
            c.file = Some(new.clone());
        }
    }
    media::change(dir, |shelf| {
        for (old, new) in &to {
            if let Some(e) = shelf.files.remove(old) {
                shelf.files.insert(new.clone(), e);
            }
        }
        Ok(())
    })?;
    every.iter().try_for_each(|(at, s)| seq::save(at, s))
}

/// Stars and a colour of a library file, kept in its tags: every project and the library page
/// see them.
pub fn said(tags: Option<&str>) -> (u8, String) {
    let mut out = (0, String::new());
    for t in tags.unwrap_or_default().split(',').map(str::trim) {
        if let Some(n) = t.strip_prefix("stars-").and_then(|n| n.parse().ok()) {
            out.0 = n;
        } else if let Some(c) = t.strip_prefix("colour-") {
            out.1 = c.to_owned();
        }
    }
    out
}

/// The tags with these stars and this colour in place of those they have.
pub fn tagged(tags: Option<&str>, stars: u8, colour: &str) -> String {
    let own = |t: &&str| !t.is_empty() && !t.starts_with("stars-") && !t.starts_with("colour-");
    let all = tags
        .unwrap_or_default()
        .split(',')
        .map(str::trim)
        .filter(own);
    let mut all: Vec<String> = all.map(str::to_owned).collect();
    if stars > 0 {
        all.push(format!("stars-{}", stars.min(5)));
    }
    if !colour.is_empty() {
        all.push(format!("colour-{colour}"));
    }
    all.join(", ")
}

/// Gives one of the library stars or a colour; what is not said stays, null takes it away.
pub fn tag(home: &Home, id: i64, stars: Option<&Value>, colour: Option<&Value>) -> Words<()> {
    let cat = assets_cmd::open(home).map_err(|e| e.to_string())?;
    let a = cat.get(id).map_err(|e| e.to_string())?;
    let a = a.ok_or("It is not in the library any more")?;
    let was = said(a.tags.as_deref());
    let stars = stars.map_or(was.0, |v| v.as_u64().unwrap_or(0).min(5) as u8);
    let colour = colour.map_or(was.1, |v| v.as_str().unwrap_or_default().to_owned());
    if !colour.is_empty() && !media::COLOURS.contains(&colour.as_str()) {
        return Err(format!(
            "Its colour is one of {}",
            media::COLOURS.join(", ")
        ));
    }
    let tags = tagged(a.tags.as_deref(), stars, &colour);
    cat.set_tags(id, &tags).map_err(|e| e.to_string())
}

/// The cuts in what a clip plays: seconds of its source, and how sure each is. `look`: read the
/// file when that was not done before; else none is an answer too.
pub fn scenes(home: &Home, ctx: &mut Ctx, id: &str, look: bool) -> Words<Option<Vec<(f64, f64)>>> {
    let seq = seq::load(&ctx.place)?;
    let m = board_cmd::media(home, &ctx.dir, &seq).remove(id);
    let m = m
        .filter(|m| m.kind == seq::MediaKind::Video)
        .ok_or("Pick a video first")?;
    let c = seq
        .clips
        .iter()
        .find(|c| c.id == id)
        .expect("it has a file");
    let [on, off, begin] = crate::clip_cmd::stands(ctx, id).map_err(|e| e.to_string())?;
    let (from, len) = (m.at(begin), (off - on) * c.rate() * m.read.pace);
    let of = format!("{}|{from:.2}|{len:.2}", m.path.display());
    let name: String = Sha256::digest(of)
        .iter()
        .take(8)
        .map(|b| format!("{b:02x}"))
        .collect();
    let kept = ctx.derived(&format!("cuts/{name}.json"));
    if !kept.is_file() {
        if !look {
            return Ok(None);
        }
        ctx.begin_task("scenes", ctx.derived("logs/scenes.log"));
        let filter = format!("scale=320:-2:flags=fast_bilinear,scdet=threshold={MAYBE}");
        let args: [std::ffi::OsString; 10] = [
            "-ss".into(),
            format!("{from:.4}").into(),
            "-t".into(),
            format!("{len:.4}").into(),
            "-i".into(),
            m.path.clone().into(),
            "-an".into(),
            "-vf".into(),
            filter.into(),
            "-f".into(),
        ];
        let rest = ["null".into(), "-".into()];
        let said = tool::ffmpeg(ctx, args.into_iter().chain(rest), len);
        ctx.end();
        ac_post::write_json(&kept, &cuts(&said?))?;
    }
    let all: Vec<(f64, f64)> = ac_post::read_json(&kept)?;
    let second = |t: f64| (from + t - m.from) / m.read.pace;
    Ok(Some(
        all.into_iter().map(|(t, sure)| (second(t), sure)).collect(),
    ))
}

/// What `scdet` said: `lavfi.scd.score: 31.2, lavfi.scd.time: 4.5`.
fn cuts(said: &str) -> Vec<(f64, f64)> {
    let number = |line: &str, key: &str| -> Option<f64> {
        let (_, rest) = line.split_once(key)?;
        rest.trim_start_matches([':', ' '])
            .split([',', ' ', '\r'])
            .next()?
            .parse()
            .ok()
    };
    (said.lines())
        .filter_map(|l| Some((number(l, "lavfi.scd.time")?, number(l, "lavfi.scd.score")?)))
        .collect()
}

/// `aftercast clip files`: what the project uses, a line a file.
pub fn list(home: &Home, ctx: &Ctx, unused: bool) -> Words<()> {
    let seq = seq::films::together(&ctx.dir)?;
    let (shelf, all) = shelf(home, ctx, &seq)?;
    for (key, path) in all {
        let plays = |c: &&seq::Clip| media::key(c.asset, c.file.as_deref()).as_ref() == Some(&key);
        let used = seq.clips.iter().filter(plays).count();
        if unused && used > 0 {
            continue;
        }
        let e = shelf.files.get(&key).cloned().unwrap_or_default();
        let len = e.length().map(|l| format!("{l:.2} s")).unwrap_or_default();
        let size = e.facts.w.zip(e.facts.h).map(|(w, h)| format!("{w}x{h}"));
        let gone = if path.is_file() { "" } else { "  not there" };
        let (size, stars) = (size.unwrap_or_default(), "*".repeat(e.stars.into()));
        println!("{key:<32} {len:>10} {size:>10} {used:>3} used {stars}{gone}");
        for p in &e.pieces {
            println!("  {:<6} {:>9.3} {:>9.3}  {}", p.id, p.from, p.to, p.words);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stars_and_a_colour_live_in_the_tags() {
        let t = tagged(Some("sea, blue hour"), 4, "pink");
        assert_eq!(t, "sea, blue hour, stars-4, colour-pink");
        assert_eq!(said(Some(&t)), (4, "pink".into()));
        assert_eq!(tagged(Some(&t), 0, ""), "sea, blue hour");
        assert_eq!(said(None), (0, String::new()));
    }

    #[test]
    fn a_folder_that_moved_is_found_by_one_of_its_files() {
        let tmp = tempfile::tempdir().unwrap();
        let (old, new) = (tmp.path().join("old"), tmp.path().join("new/shots"));
        let home = Home::new(tmp.path().join("home"));
        fs::create_dir_all(new.join("day 2")).unwrap();
        let mut shelf = Shelf::default();
        let mut lost = Vec::new();
        for n in 0..20 {
            // One in ten was given another name too.
            let file = format!("{}{n}.mp4", if n % 2 == 0 { "day 2/" } else { "" });
            let body = format!("picture {n}");
            let now = if n % 10 == 3 {
                format!("other {n}.mp4")
            } else {
                file.clone()
            };
            fs::write(new.join(now), &body).unwrap();
            let key = old.join(&file).to_string_lossy().replace('\\', "/");
            let mut e = media::Entry::default();
            e.facts.bytes = body.len() as u64;
            e.facts.print = media::print(&new.join(if n % 10 == 3 {
                format!("other {n}.mp4")
            } else {
                file.clone()
            }))
            .unwrap();
            shelf.files.insert(key.clone(), e);
            lost.push((key, old.join(file)));
        }
        let found = find(&home, &lost, &shelf, Some(&new.join("1.mp4")));
        assert_eq!(found.len(), 20);
        for f in &found {
            let n: String = f.key.rsplit('/').next().unwrap().replace(".mp4", "");
            assert_eq!(fs::read_to_string(&f.path).unwrap(), format!("picture {n}"));
        }
    }

    #[test]
    fn what_scdet_says_is_read() {
        let said = "[scdet @ 0x1] lavfi.scd.score: 31.250, lavfi.scd.time: 4.5\r\nframe=1\n";
        assert_eq!(cuts(said), [(4.5, 31.25)]);
    }
}
