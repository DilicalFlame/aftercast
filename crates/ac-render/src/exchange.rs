//! The timeline for other editors, as a folder with its file, its media and a list of what
//! could not go along; and an OpenTimelineIO file back into a timeline.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

use ac_post::{Ctx, tool};
use serde::Deserialize;

use crate::edit::{self, Seg};
use crate::seq::{self, Clip, Cross, Fit, Media, MediaKind, Sequence, TrackKind, ops::Bench};

mod edl;
mod fcpxml;
mod otio;
mod read;
#[cfg(test)]
mod tests;
pub use read::{Back, read};

type Result<T> = std::result::Result<T, String>;

/// What another editor reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum To {
    /// OpenTimelineIO: Premiere Pro from 25.6, DaVinci Resolve, and back into Aftercast.
    Otio,
    /// Final Cut Pro and DaVinci Resolve: levels, places and fades too.
    Fcpxml,
    /// CMX 3600, for nearly everything: a list for each track, with cuts and dissolves only.
    Edl,
}

/// Frames a second, as two whole numbers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Rate {
    num: u32,
    den: u32,
}

impl Rate {
    fn of(fps: f64) -> Self {
        let whole = fps.round().max(1.0);
        match fps < whole - 0.005 {
            true => Self {
                num: whole as u32 * 1000,
                den: 1001,
            },
            false => Self {
                num: whole as u32,
                den: 1,
            },
        }
    }

    fn fps(self) -> f64 {
        f64::from(self.num) / f64::from(self.den)
    }

    fn frames(self, seconds: f64) -> i64 {
        (seconds * self.fps()).round() as i64
    }

    fn seconds(self, frames: i64) -> f64 {
        frames as f64 / self.fps()
    }
}

/// A file the timeline plays, in the folder.
#[derive(Debug, Clone)]
struct File {
    name: String,
    path: PathBuf,
    seconds: f64,
    size: (u32, u32),
    rate: Option<Rate>,
    sound: bool,
    still: bool,
}

/// A stretch of a file on the timeline. All of it is in frames of the timeline.
#[derive(Debug, Clone)]
struct Part {
    at: i64,
    len: i64,
    file: usize,
    from: i64,
    /// 0: one picture held.
    speed: f64,
    name: String,
    /// Its level in dB.
    gain: f64,
    fade: [i64; 2],
    /// The dissolve at its start: how much of it is before the cut, and after.
    into: Option<[i64; 2]>,
    /// The one at its end, where nothing follows.
    out: Option<[i64; 2]>,
    /// The clip it is; of what was recorded, the stretch.
    clip: Option<Clip>,
    seg: Option<Seg>,
    /// Where the clip is in the edit, and where its source begins in the file and how fast.
    edit: [f64; 2],
    base: [f64; 2],
    /// It is the same clip played again.
    again: bool,
}

impl Part {
    fn end(&self) -> i64 {
        self.at + self.len
    }
}

#[derive(Debug, Clone)]
struct Lane {
    name: String,
    sound: bool,
    /// Its track; none: what was recorded.
    track: Option<String>,
    parts: Vec<Part>,
}

#[derive(Debug, Clone)]
struct Mark {
    at: i64,
    len: i64,
    words: String,
    colour: String,
}

#[derive(Debug, Clone)]
struct Film {
    name: String,
    rate: Rate,
    size: (u32, u32),
    len: i64,
    files: Vec<File>,
    /// Pictures from the back to the front, then sounds.
    lanes: Vec<Lane>,
    marks: Vec<Mark>,
    /// The timeline with only the clips that no file can carry.
    left: Sequence,
    lost: Vec<Lost>,
}

/// Something that does not go along: when it is (none: everywhere), and what.
type Lost = (Option<f64>, String);

/// What was written.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Out {
    pub folder: PathBuf,
    /// The file to open in the other program.
    pub file: PathBuf,
    pub lost: Vec<String>,
}

/// The folder of a kind, in the project's `out`.
pub fn folder(ctx: &Ctx, to: To) -> Result<PathBuf> {
    let kind = match to {
        To::Otio => "otio",
        To::Fcpxml => "fcpxml",
        To::Edl => "edl",
    };
    let folder = ctx.dir.join("out").join("other-editors").join(kind);
    std::path::absolute(folder).map_err(|e| e.to_string())
}

const LIST: &str = "What did not come along.txt";

/// Writes the timeline for another editor. `found`: what the clips play, by their ids.
pub fn write(ctx: &mut Ctx, found: &HashMap<String, Media>, to: To) -> Result<Out> {
    let title = crate::checked(ctx, crate::FULL)
        .map(|c| c.item.title)
        .unwrap_or_default();
    let name = match title.trim() {
        "" => "Aftercast".to_owned(),
        // What no folder takes in a name.
        t => t.replace(['\\', '/', ':', '*', '?', '"', '<', '>', '|'], " "),
    };
    let folder = folder(ctx, to)?;
    let media = folder.join("media");
    for old in [&folder, &media] {
        for e in fs::read_dir(old).into_iter().flatten().flatten() {
            let _ = fs::remove_file(e.path()); // what an earlier one left
        }
    }
    fs::create_dir_all(&media).map_err(|e| e.to_string())?;
    let mut film = film(ctx, found, &name, &media)?;
    let file = match to {
        To::Otio => otio::write(&folder, &mut film)?,
        To::Fcpxml => fcpxml::write(&folder, &mut film)?,
        To::Edl => edl::write(&folder, &mut film)?,
    };
    if let Ok(plan) = edit::plan_for(ctx)
        && let Ok(srt) = captions(ctx, &plan)
        && !srt.is_empty()
    {
        put(&folder.join("captions.srt"), &srt)?;
    }
    film.lost
        .sort_by(|a, b| a.0.unwrap_or(-1.0).total_cmp(&b.0.unwrap_or(-1.0)));
    film.lost.dedup();
    let lost: Vec<String> = (film.lost.iter())
        .map(|(at, what)| match at {
            Some(t) => format!("{}  {what}", edit::clock(*t)),
            None => what.clone(),
        })
        .collect();
    let list = match lost.is_empty() {
        true => "Everything came along.\n".to_owned(),
        false => lost.join("\n") + "\n",
    };
    put(&folder.join(LIST), &list)?;
    Ok(Out { folder, file, lost })
}

fn put(path: &Path, text: &str) -> Result<()> {
    ac_core::write_atomic(path, text.as_bytes()).map_err(|e| format!("{}: {e}", path.display()))
}

/// What is said, as a captions file in seconds of the edit.
fn captions(ctx: &Ctx, plan: &[Seg]) -> Result<String> {
    let cuts: Vec<crate::Cut> = (plan.iter())
        .map(|s| crate::Cut {
            start: s.start,
            end: s.end,
            speed: s.speed,
            suggested: [s.start, s.end],
            label: None,
        })
        .collect();
    crate::languages::srt(ctx, None, &cuts, &Some)
}

/// The files in the folder, each once.
struct Shelf<'a> {
    ctx: &'a Ctx,
    dir: &'a Path,
    from: Vec<PathBuf>,
    files: Vec<File>,
}

impl Shelf<'_> {
    fn take(&mut self, path: &Path, still: bool) -> Result<usize> {
        if let Some(i) = self.from.iter().position(|p| p == path) {
            return Ok(i);
        }
        let own = path.file_name().unwrap_or_default().to_string_lossy();
        let (stem, kind) = own.rsplit_once('.').unwrap_or((&own, ""));
        let taken = |n: &str| self.files.iter().any(|f| f.name.eq_ignore_ascii_case(n));
        let name = (1..)
            .map(|n| match n {
                1 => own.to_string(),
                n => format!("{stem} {n}.{kind}"),
            })
            .find(|n| !taken(n))
            .expect("numbers do not end");
        let to = self.dir.join(&name);
        // The same file under another name where the disk can do that, else a copy.
        if fs::hard_link(path, &to).is_err() {
            fs::copy(path, &to).map_err(|e| format!("{}: {e}", path.display()))?;
        }
        let about = tool::probe(self.ctx, path)?;
        let streams = about["streams"].as_array().cloned().unwrap_or_default();
        let picture = streams
            .iter()
            .find(|s| s["codec_type"] == "video" && s["disposition"]["attached_pic"] != 1);
        let side = |k: &str| picture.and_then(|p| p[k].as_u64()).unwrap_or(0) as u32;
        let fps = picture.and_then(|p| {
            let (a, b) = p["r_frame_rate"].as_str()?.split_once('/')?;
            let fps = a.parse::<f64>().ok()? / b.parse::<f64>().ok()?;
            (fps.is_finite() && fps >= 1.0).then_some(fps)
        });
        let long = about["format"]["duration"].as_str();
        self.files.push(File {
            name,
            path: to,
            seconds: long.and_then(|d| d.parse().ok()).unwrap_or(0.0),
            size: (side("width"), side("height")),
            rate: fps.filter(|_| !still).map(Rate::of),
            sound: streams.iter().any(|s| s["codec_type"] == "audio"),
            still,
        });
        self.from.push(path.to_owned());
        Ok(self.files.len() - 1)
    }
}

/// The timeline as every other editor can have it.
fn film(ctx: &mut Ctx, found: &HashMap<String, Media>, name: &str, dir: &Path) -> Result<Film> {
    let seq = seq::load(&ctx.place)?;
    let master = ctx.master()?;
    let cuts = edit::load(&ctx.place)?;
    let plan = edit::plan_for(ctx)?;
    let recorded = edit::duration(ctx)?;
    let voice = match edit::source(ctx) {
        Ok(v) => v,
        Err(_) => ctx.dir.join(&master.path),
    };
    let seen = master.width > 0;
    let rate = Rate::of(if seen { master.fps } else { seq.fps });
    let bench = Bench {
        plan: &plan,
        recorded,
        source: &|_| None,
    };
    let len = rate.frames(bench.length(&seq));
    let mut shelf = Shelf {
        ctx,
        dir,
        from: Vec::new(),
        files: Vec::new(),
    };
    let mut lost: Vec<Lost> = Vec::new();
    let mut lanes = Vec::new();

    // What was recorded: its picture, and the voice where it is heard.
    let own = |file: usize, sound: bool, segs: &[(Seg, f64)]| {
        let part = |(s, at): &(Seg, f64)| {
            let a = rate.frames(*at);
            let len = rate.frames(at + (s.end - s.start) / s.speed) - a;
            let held = s.waits();
            (len > 0 && !(held && sound)).then(|| Part {
                at: a,
                len,
                file,
                from: rate.frames(s.start),
                speed: if held { 0.0 } else { s.speed },
                name: name.to_owned(),
                gain: if sound { db(seq.voice) } else { 0.0 },
                fade: [0, 0],
                into: None,
                out: None,
                clip: None,
                seg: Some(*s),
                edit: [*at, at + (s.end - s.start) / s.speed],
                base: [0.0, 1.0],
                again: false,
            })
        };
        Lane {
            name: if sound { "Voice" } else { "Recording" }.to_owned(),
            sound,
            track: None,
            parts: segs.iter().filter_map(part).collect(),
        }
    };
    let whole: Vec<(Seg, f64)> = (plan.iter()).map(|s| (*s, bench.edit(s.start))).collect();
    if seen {
        let file = shelf.take(&ctx.dir.join(&master.path), false)?;
        lanes.push(own(file, false, &whole));
    }
    let mut voices = Vec::new();
    if !seq.voice_off {
        let muted = edit::muted(&cuts);
        let heard = plan.iter().flat_map(|s| {
            let parts = edit::less(&[[s.start, s.end]], &muted);
            parts.into_iter().map(|[start, end]| Seg {
                start,
                end,
                speed: s.speed,
            })
        });
        let heard: Vec<(Seg, f64)> = heard.map(|s| (s, bench.edit(s.start))).collect();
        let file = shelf.take(&voice, false)?;
        voices.push(own(file, true, &heard));
    }
    of_all(&seq, seen, &cuts, &mut lost);

    // The tracks, from the back to the front.
    let scenes = (seq.tracks.iter().rev()).find(|t| t.kind == TrackKind::Video && !t.off);
    let scenes = scenes.map(|t| t.id.clone()).unwrap_or_default();
    let mut left = seq.clone();
    left.clips.clear();
    let (pictures, sounds): (Vec<_>, Vec<_>) = (seq.tracks.iter())
        .filter(|t| matches!(t.kind, TrackKind::Video | TrackKind::Audio))
        .partition(|t| t.kind == TrackKind::Video);
    for t in pictures.into_iter().rev().chain(sounds) {
        let sound = t.kind == TrackKind::Audio;
        let clips: Vec<&Clip> = seq.clips.iter().filter(|c| c.track == t.id).collect();
        if t.off {
            if !clips.is_empty() {
                lost.push((None, format!("The track {}: it is off", t.name)));
                left.clips.extend(clips.into_iter().cloned());
            }
            continue;
        }
        if !t.chain.is_empty() || !t.keys.is_empty() || t.to.is_some() || t.pan != 0.0 {
            lost.push((None, format!("What the track {} does to its sound", t.name)));
        }
        let mut rows: Vec<Vec<Part>> = Vec::new();
        let mut in_order = clips;
        if sound {
            in_order.sort_by(|a, b| a.start.total_cmp(&b.start));
        }
        for c in in_order {
            let at = bench.edit(c.start);
            let Some(m) = found.get(&c.id) else {
                let what = match c.text.trim() {
                    "" => format!("{}: its file is not there", called(c)),
                    words => format!("The title \"{}\"", short(words)),
                };
                lost.push((Some(at), what));
                left.clips.push(c.clone());
                continue;
            };
            own_lost(c, at, &mut lost);
            let file = shelf.take(&m.path, matches!(m.kind, MediaKind::Image))?;
            let ends = bench.edit(c.end).min(rate.seconds(len));
            let mut parts = parts(c, m, &shelf.files[file], file, (at, ends), rate);
            for p in &mut parts {
                p.gain = db(c.gain * t.gain);
            }
            let Some(first) = parts.first() else { continue };
            // Side by side on one row, and two sounds may cross; else on one in front.
            let end = parts.last().expect("has a first").end();
            let fits = |row: &Vec<Part>| match sound {
                true => row.last().is_none_or(|l| {
                    let crosses = first.at < l.end()
                        && first.at > l.at
                        && end > l.end()
                        && c.cross != Cross::None;
                    first.at >= l.end() || crosses
                }),
                false => row.iter().all(|l| end <= l.at || first.at >= l.end()),
            };
            let row = rows.iter().position(fits).unwrap_or_else(|| {
                rows.push(Vec::new());
                rows.len() - 1
            });
            if let Some(l) = rows[row].last_mut().filter(|l| sound && first.at < l.end()) {
                // They meet in the middle of where both are heard.
                let both = l.end() - first.at;
                let after = both / 2;
                l.len -= after;
                let f = &mut parts[0];
                (f.at, f.len) = (f.at + both - after, f.len - (both - after));
                f.from += ((both - after) as f64 * f.speed).round() as i64;
                f.into = Some([both - after, after]);
            }
            rows[row].extend(parts);
        }
        for (n, mut row) in rows.into_iter().enumerate() {
            row.sort_by_key(|p| p.at);
            if t.id == scenes && n == 0 {
                ways(&mut row, rate, &mut lost);
            }
            let lane = Lane {
                name: match n {
                    0 => t.name.clone(),
                    n => format!("{} {}", t.name, n + 1),
                },
                sound,
                track: Some(t.id.clone()),
                parts: row,
            };
            match sound {
                true => voices.push(lane),
                false => lanes.push(lane),
            }
        }
    }
    lanes.extend(voices);
    lanes.retain(|l| !l.parts.is_empty());
    let marks = seq.markers.iter().filter_map(|m| {
        let at = match &m.clip {
            None => bench.edit(m.at),
            Some(id) => {
                let c = seq.clips.iter().find(|c| c.id == *id)?;
                bench.edit(c.start) + c.shown_at(m.at)
            }
        };
        Some(Mark {
            at: rate.frames(at),
            len: rate.frames(m.len).max(0),
            words: m.words.clone(),
            colour: m.colour.clone(),
        })
    });
    Ok(Film {
        name: name.to_owned(),
        rate,
        size: match seen {
            true => (master.width, master.height),
            false => (seq.size[0], seq.size[1]),
        },
        len,
        marks: marks.filter(|m| m.at <= len).collect(),
        files: shelf.files,
        lanes,
        left,
        lost,
    })
}

fn db(gain: f64) -> f64 {
    20.0 * gain.max(1e-5).log10()
}

fn called(c: &Clip) -> String {
    let own = c.file.as_deref().map(|f| f.rsplit(['/', '\\']).next());
    match (c.label.trim(), own.flatten()) {
        ("", Some(f)) => f.to_owned(),
        ("", None) => "A clip".to_owned(),
        (l, _) => short(l),
    }
}

fn short(s: &str) -> String {
    match s.char_indices().nth(40) {
        Some((i, _)) => format!("{}...", &s[..i]),
        None => s.replace('\n', " "),
    }
}

/// A clip as parts of its file: one, or several where it is played again and again.
fn parts(c: &Clip, m: &Media, f: &File, file: usize, (a, b): (f64, f64), rate: Rate) -> Vec<Part> {
    let (at, end) = (rate.frames(a), rate.frames(b));
    let runs = matches!(m.kind, MediaKind::Video | MediaKind::Audio);
    let speed = if runs { c.rate() * m.read.pace } else { 1.0 };
    let from = if runs { m.at(c.from) } else { 0.0 };
    let one = Part {
        at,
        len: end - at,
        file,
        from: rate.frames(from),
        speed,
        name: called(c),
        gain: 0.0,
        fade: [c.fade_in, c.fade_out].map(|s| rate.frames(s)),
        into: None,
        out: None,
        clip: Some(c.clone()),
        seg: None,
        edit: [a, b],
        base: [m.from, m.read.pace],
        again: false,
    };
    if one.len <= 0 {
        return Vec::new();
    }
    let holds = |from: f64| rate.frames((f.seconds - from) / speed);
    if !c.repeat || !runs || holds(from) >= one.len || holds(m.from) < 1 {
        return vec![one];
    }
    let (mut out, mut at) = (Vec::new(), at);
    while at < end {
        let first = out.is_empty();
        let from = if first { from } else { m.from };
        let len = holds(from).max(1).min(end - at);
        out.push(Part {
            at,
            len,
            from: rate.frames(from),
            fade: [
                if first { one.fade[0] } else { 0 },
                if at + len >= end { one.fade[1] } else { 0 },
            ],
            again: !first,
            ..one.clone()
        });
        at += len;
    }
    out
}

/// The ways from scene to scene as dissolves, which every editor has.
fn ways(row: &mut [Part], rate: Rate, lost: &mut Vec<Lost>) {
    for i in 0..row.len() {
        let Some(c) = row[i].clip.clone() else {
            continue;
        };
        let before = i.checked_sub(1).map(|j| (row[j].end(), row[j].len));
        let met = before.is_some_and(|(end, _)| end == row[i].at);
        let next = row.get(i + 1).is_some_and(|n| n.at == row[i].end());
        let len = |words: Option<&str>, lost: &mut Vec<Lost>| {
            let way = seq::transition(words?)?;
            if way.name() != "dissolve" {
                let what = format!("{}: its {} is a dissolve there", called(&c), way.name());
                lost.push((Some(rate.seconds(row[i].at)), what));
            }
            Some((rate.frames(way.len), way.ahead))
        };
        let into = len(c.into.as_deref(), lost).map(|(d, ahead)| {
            let room = before.filter(|_| met).map_or(i64::MAX, |b| b.1);
            let d = d.min(row[i].len * 9 / 10).max(2);
            // Only as much before the cut as its file has there, and the one before is long.
            let has = (row[i].from as f64 / row[i].speed.max(0.01)) as i64;
            let lead = ((d as f64 * ahead).round() as i64)
                .min(room * 9 / 10)
                .min(has);
            [lead, d - lead]
        });
        let out = match next {
            true => None,
            false => len(c.out.as_deref(), lost).map(|(d, _)| [d.min(row[i].len * 9 / 10), 0]),
        };
        (row[i].into, row[i].out) = (into, out);
    }
}

/// What of the timeline as a whole no other editor is told.
fn of_all(seq: &Sequence, seen: bool, cuts: &edit::Cuts, lost: &mut Vec<Lost>) {
    let all = [
        (
            !seq.voice_chain.is_empty(),
            "What was done to the sound of the voice",
        ),
        (
            !seq.voice_keys.is_empty() || seq.voice_pan != 0.0,
            "Where the voice gets louder and quieter",
        ),
        (seq.room, "The sound of the room under the cuts"),
        (
            seq.whole != seq::Whole::default(),
            "What all sounds go through together",
        ),
        (
            seq.punch.is_some() && seen,
            "The picture closer at each cut",
        ),
        (cuts.loudness.is_some(), "How loud the whole is brought to"),
    ];
    lost.extend(all.iter().filter(|a| a.0).map(|a| (None, a.1.to_owned())));
}

/// What of a clip no other editor is told.
fn own_lost(c: &Clip, at: f64, lost: &mut Vec<Lost>) {
    let plain = c.fit == Fit::Contain && c.place.is_none();
    let all = [
        (!c.chain.is_empty(), "what was done to its sound"),
        (c.duck, "that it is quieter under the voice"),
        (!c.keys.is_empty(), "what changes while it is there"),
        (c.motion != seq::Move::None, "how it moves"),
        (c.grade != seq::Grade::default(), "its colours"),
        (c.crop.is_some(), "how it is cropped"),
        (c.flip_x || c.flip_y, "that it is mirrored"),
        (c.tilt != [0.0; 2], "its tilt"),
        (
            c.anim_in.is_some() || c.anim_out.is_some(),
            "how it comes and goes",
        ),
        (c.pitch != 0.0 || c.tape, "its pitch"),
        (plain, "the blurred picture behind it"),
    ];
    let what: Vec<&str> = all.iter().filter(|a| a.0).map(|a| a.1).collect();
    if !what.is_empty() {
        lost.push((Some(at), format!("{}: {}", called(c), what.join(", "))));
    }
}

/// What a file of this kind cannot say, of the parts that have it.
fn cannot(film: &mut Film, level: bool, place: bool, fade: bool) {
    let mut more: Vec<Lost> = Vec::new();
    for p in film.lanes.iter().flat_map(|l| &l.parts) {
        let Some(c) = p.clip.as_ref() else {
            if level && p.gain.abs() > 0.05 {
                more.push((None, "How loud the voice is".into()));
            }
            continue;
        };
        let all = [
            (
                level && p.gain.abs() > 0.05,
                format!("its level, {:.1} dB", p.gain),
            ),
            (
                level && c.pan != 0.0,
                "its place between the speakers".to_owned(),
            ),
            (
                place && (c.place.is_some() || c.rotate != 0.0 || c.opacity != 1.0),
                "its place and size".to_owned(),
            ),
            (fade && p.fade != [0, 0], "its fades".to_owned()),
        ];
        let what: Vec<String> = all.into_iter().filter(|a| a.0).map(|a| a.1).collect();
        if !what.is_empty() && !p.again {
            more.push((
                Some(p.edit[0]),
                format!("{}: {}", called(c), what.join(", ")),
            ));
        }
    }
    film.lost.extend(more);
}
