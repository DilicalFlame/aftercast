//! An OpenTimelineIO file as a timeline: what Aftercast wrote comes back as it was where nobody
//! changed it, and what another editor wrote as clips and cuts.

use super::*;
use crate::round_ms;
use crate::seq::{MediaKind as Kind, Track};
use serde_json::Value;

/// A timeline that was read.
#[derive(Debug)]
pub struct Back {
    pub seq: Sequence,
    /// What plays of the recording; none: as it is now, or the file says nothing of it.
    pub cuts: Option<edit::Cuts>,
    /// What could not be read, in words.
    pub lost: Vec<String>,
}

/// A piece of a track in the file, in seconds.
#[derive(Debug, Clone)]
struct Piece {
    at: f64,
    len: f64,
    from: f64,
    speed: f64,
    name: String,
    /// What it plays, and where that is.
    url: String,
    /// The dissolve into it: before the cut, and after; and the one out of it.
    into: Option<[f64; 2]>,
    out: Option<[f64; 2]>,
    /// It touches the piece before it, or the one after.
    met: [bool; 2],
    own: Value,
}

/// Reads `file` for the project: where what was recorded is in it, it takes the place of the
/// timeline there is; else it is laid over it.
pub fn read(ctx: &mut Ctx, file: &Path) -> Result<Back> {
    let text = fs::read_to_string(file).map_err(|e| format!("{}: {e}", file.display()))?;
    let all: Value = serde_json::from_str(&text)
        .map_err(|e| format!("This is not an OpenTimelineIO file: {e}"))?;
    if !schema(&all).starts_with("Timeline.") {
        return Err("There is no timeline in this file".into());
    }
    let mut lost = Vec::new();
    let master = ctx.master()?;
    let recorded = edit::duration(ctx)?;
    let now = seq::load(&ctx.place)?;
    let plan = edit::plan_for(ctx)?;
    let recording = ctx.dir.join(&master.path);
    let voice = edit::source(ctx).unwrap_or_else(|_| recording.clone());
    let fps = if master.width > 0 {
        master.fps
    } else {
        now.fps
    };

    let mut lanes: Vec<(Value, Vec<Piece>)> = Vec::new();
    for t in all["tracks"]["children"].as_array().into_iter().flatten() {
        lanes.push((t.clone(), pieces(t, &mut lost)));
    }
    // The track of what was recorded: of a film the first with its picture, else the voice.
    let is = |p: &Piece, files: &[&Path]| {
        let url = local(&p.url, file);
        files.iter().any(|f| same(&url, f)) || (p.own["seg"].is_array() && p.own["track"].is_null())
    };
    let of = |sound: bool, files: &[&Path]| {
        lanes
            .iter()
            .position(|(t, l)| (t["kind"] == "Audio") == sound && l.iter().any(|p| is(p, files)))
    };
    let both = [recording.as_path(), voice.as_path()];
    let story = of(false, &both[..1]).or_else(|| of(true, &both));
    let segs = match story {
        Some(i) => Some(story_of(&lanes[i].1, &|p| is(p, &both), recorded)?),
        None => None,
    };
    let len = |s: &Seg| (s.end - s.start) / s.speed;
    let whole = |p: &[Seg]| edit::length(p);
    // Nothing of it changed: the cuts stay as they were made, with what each was for.
    let same_cuts = segs.as_ref().is_none_or(|segs| {
        let (a, b) = (joined(segs), joined(&plan));
        let near = |x: f64, y: f64| (x - y).abs() < 1.0 / fps + 0.002;
        a.len() == b.len()
            && a.iter()
                .zip(&b)
                .all(|(x, y)| near(x.start, y.start) && near(len(x), len(y)))
    });
    let (new_plan, cuts) = match segs {
        Some(segs) if !same_cuts => {
            let cuts = cuts_of(&edit::load(&ctx.place)?, &segs, recorded);
            (edit::plan(&cuts, &[], recorded), Some(cuts))
        }
        _ => (plan, None),
    };
    let bench = Bench {
        plan: &new_plan,
        recorded,
        source: &|_| None,
    };

    let left = all["metadata"][otio::OWN].get("left").cloned();
    let ours = left.and_then(|v| serde_json::from_value::<Sequence>(v).ok());
    let mut base = match (story, ours) {
        (Some(_), Some(mut s)) => {
            s.cut.clone_from(&now.cut);
            s
        }
        (Some(_), None) => Sequence {
            clips: Vec::new(),
            markers: Vec::new(),
            ..now
        },
        _ => now,
    };
    let mut used: Vec<String> = Vec::new();
    for (i, (track, pieces)) in lanes.iter().enumerate() {
        let sound = track["kind"] == "Audio";
        let heard_already =
            |p: &Piece| is(p, &both) && (Some(i) == story || (sound && story.is_some()));
        let pieces: Vec<&Piece> = pieces.iter().filter(|p| !heard_already(p)).collect();
        if pieces.is_empty() {
            continue;
        }
        let id = own_track(&mut base, track, sound, &used);
        used.push(id.clone());
        for p in pieces {
            if p.own["again"] == true {
                continue; // the clip it belongs to plays on by itself
            }
            let n = base.clips.len();
            let c = clip_of(p, &id, file, &bench, fps, cuts.is_none());
            let id = (n + 1..)
                .map(|n| format!("x{n}"))
                .find(|id| !base.clips.iter().any(|c| c.id == *id))
                .expect("numbers do not end");
            let taken = base.clips.iter().any(|o| o.id == c.id);
            base.clips.push(match c.id.is_empty() || taken {
                true => Clip { id, ..c },
                false => c,
            });
        }
    }
    let end = (base.clips.iter()).map(|c| bench.edit(c.end));
    let tail = end.fold(0.0, f64::max) - whole(&new_plan);
    base.tail = round_ms(base.tail.max(tail));
    if all["metadata"][otio::OWN].is_null() {
        marks(&all, &bench, &mut base);
    }
    lost.dedup();
    Ok(Back {
        seq: base,
        cuts,
        lost,
    })
}

fn schema(v: &Value) -> &str {
    v["OTIO_SCHEMA"].as_str().unwrap_or("")
}

fn seconds(v: &Value) -> Option<f64> {
    let rate = v["rate"].as_f64().filter(|r| *r > 0.0)?;
    Some(v["value"].as_f64()? / rate)
}

/// The pieces of a track, one after another.
fn pieces(track: &Value, lost: &mut Vec<String>) -> Vec<Piece> {
    let (mut out, mut at): (Vec<Piece>, f64) = (Vec::new(), 0.0);
    let mut way: Option<[f64; 2]> = None;
    let mut met = false;
    for v in track["children"].as_array().into_iter().flatten() {
        let kind = schema(v).split('.').next().unwrap_or("");
        let media = match v["active_media_reference_key"].as_str() {
            Some(k) => &v["media_references"][k],
            None => &v["media_reference"],
        };
        let there = &media["available_range"];
        let range = if v["source_range"].is_object() {
            &v["source_range"]
        } else {
            there
        };
        let len = seconds(&range["duration"]).unwrap_or(0.0);
        match kind {
            "Transition" => {
                let side = |k: &str| seconds(&v[k]).unwrap_or(0.0);
                let d = [side("in_offset"), side("out_offset")];
                if let Some(l) = out.last_mut().filter(|_| met) {
                    l.out = Some(d);
                }
                way = Some(d);
                continue;
            }
            "Clip" if v["enabled"] != false => {
                // A file whose clock does not begin at nought.
                let zero = seconds(&there["start_time"]).unwrap_or(0.0);
                let mut speed = 1.0;
                for e in v["effects"].as_array().into_iter().flatten() {
                    match schema(e).split('.').next() {
                        Some("LinearTimeWarp") => speed = e["time_scalar"].as_f64().unwrap_or(1.0),
                        Some("FreezeFrame") => speed = 0.0,
                        _ => lost.push(format!(
                            "An effect of {}",
                            v["name"].as_str().unwrap_or("a clip")
                        )),
                    }
                }
                if let Some(l) = out.last_mut().filter(|_| met) {
                    l.met[1] = true;
                }
                out.push(Piece {
                    at,
                    len,
                    from: seconds(&range["start_time"]).unwrap_or(0.0) - zero,
                    speed,
                    name: v["name"].as_str().unwrap_or("").to_owned(),
                    url: media["target_url"].as_str().unwrap_or("").to_owned(),
                    into: way,
                    out: None,
                    met: [met, false],
                    own: v["metadata"][otio::OWN].clone(),
                });
                met = true;
            }
            _ => {
                if kind != "Gap" && kind != "Clip" {
                    lost.push(format!(
                        "{}: a timeline within the timeline",
                        v["name"].as_str().unwrap_or("A part")
                    ));
                }
                met &= len < 1e-9;
            }
        }
        way = None;
        at += len;
    }
    out
}

/// A place a file is said to be at, as one on this computer: there, or beside the timeline.
pub(super) fn local(url: &str, file: &Path) -> PathBuf {
    let text = match url.strip_prefix("file://") {
        None => url.to_owned(),
        Some(rest) => {
            let rest = rest.strip_prefix("localhost").unwrap_or(rest);
            let rest = plain(rest);
            // `/C:/a` is `C:/a`.
            let drive = rest.len() > 2 && rest.as_bytes()[2] == b':';
            if drive { rest[1..].to_owned() } else { rest }
        }
    };
    let path = PathBuf::from(&text);
    if path.is_file() || text.is_empty() {
        return path;
    }
    let name = text.rsplit(['/', '\\']).next().unwrap_or("").to_owned();
    let here = file.parent().unwrap_or(Path::new("."));
    [
        here.join(&text),
        here.join("media").join(&name),
        here.join(&name),
    ]
    .into_iter()
    .find(|p| p.is_file())
    .unwrap_or(path)
}

/// `%20` as what it stands for.
fn plain(s: &str) -> String {
    let (b, mut out, mut i) = (s.as_bytes(), Vec::new(), 0);
    while i < b.len() {
        let code = (b[i] == b'%')
            .then(|| s.get(i + 1..i + 3))
            .flatten()
            .and_then(|h| u8::from_str_radix(h, 16).ok());
        out.push(code.unwrap_or(b[i]));
        i += if code.is_some() { 3 } else { 1 };
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Whether two files are one: the same place, or a copy by the same name and size.
fn same(a: &Path, b: &Path) -> bool {
    if let (Ok(a), Ok(b)) = (a.canonicalize(), b.canonicalize())
        && a == b
    {
        return true;
    }
    let size = |p: &Path| p.metadata().ok().map(|m| m.len());
    a.file_name() == b.file_name() && size(a).is_some() && size(a) == size(b)
}

/// What plays of the recording, from the pieces of its track. Where something else is on that
/// track, or nothing, the voice waits.
fn story_of(pieces: &[Piece], is: &dyn Fn(&Piece) -> bool, recorded: f64) -> Result<Vec<Seg>> {
    let mut out: Vec<Seg> = Vec::new();
    let mut at = 0.0;
    let wait = |from: f64, len: f64| Seg {
        start: from,
        end: from + edit::WAIT_S,
        speed: edit::WAIT_S / len,
    };
    let mine: Vec<&Piece> = pieces.iter().filter(|p| is(p)).collect();
    for p in mine {
        let last = out.last().map_or(p.from.max(0.0), |s| s.end);
        if p.at - at > 0.05 {
            out.push(wait(last, p.at - at));
        }
        at = p.at + p.len;
        let was = &p.own["seg"];
        let seg = match unchanged(p) && was.is_array() {
            true => Seg {
                start: was[0].as_f64().unwrap_or(p.from),
                end: was[1].as_f64().unwrap_or(p.from),
                speed: was[2].as_f64().unwrap_or(1.0),
            },
            false if p.speed.abs() < 0.01 => wait(p.from, p.len),
            false => Seg {
                start: p.from.max(0.0),
                end: (p.from + p.len * p.speed).min(recorded),
                speed: p.speed,
            },
        };
        if seg.speed < 0.0 || seg.start < out.last().map_or(0.0, |s| s.end) - 0.05 {
            return Err(
                "In this file what you recorded is in another order, or plays backwards. \
                 The cuts of a recording follow each other here"
                    .into(),
            );
        }
        if seg.end > seg.start {
            out.push(seg);
        }
    }
    Ok(out)
}

/// Stretches that follow each other at one speed, as one.
fn joined(plan: &[Seg]) -> Vec<Seg> {
    let mut out: Vec<Seg> = Vec::new();
    for s in plan {
        match out.last_mut() {
            Some(l) if (l.end - s.start).abs() < 0.02 && (l.speed - s.speed).abs() < 1e-3 => {
                l.end = s.end;
            }
            _ => out.push(*s),
        }
    }
    out
}

/// The cuts that leave these stretches. What was silenced stays so.
fn cuts_of(now: &edit::Cuts, segs: &[Seg], recorded: f64) -> edit::Cuts {
    let kept: Vec<[f64; 2]> = segs.iter().map(|s| [s.start, s.end]).collect();
    let gone = edit::kept(recorded, &edit::merge(kept));
    let gone: Vec<[f64; 2]> = gone.into_iter().filter(|g| g[1] - g[0] > 0.001).collect();
    let mut ops: Vec<edit::Op> = now.ops.iter().filter(|o| o.mute).cloned().collect();
    if !gone.is_empty() {
        ops.push(edit::Op {
            id: now.ops.iter().map(|o| o.id).max().unwrap_or(0) + 1,
            why: "as in the other editor".into(),
            ranges: gone,
            restore: false,
            mute: false,
        });
    }
    edit::Cuts {
        pause_max_s: None,
        pause_speed: None,
        pause_overrides: Vec::new(),
        waits: (segs.iter().filter(|s| s.waits()))
            .map(|s| edit::Wait {
                at: s.start,
                len: (s.end - s.start) / s.speed,
            })
            .collect(),
        speeds: (segs
            .iter()
            .filter(|s| !s.waits() && (s.speed - 1.0).abs() > 1e-6))
        .map(|s| edit::Pace {
            from: s.start,
            to: s.end,
            speed: s.speed,
        })
        .collect(),
        ops,
        ..now.clone()
    }
}

/// Whether a piece is where and what it was when Aftercast wrote it, to the half of a frame.
fn unchanged(p: &Piece) -> bool {
    let was = |i: usize| p.own["was"][i].as_f64();
    let fps = p.own["fps"].as_f64().unwrap_or(0.0);
    let near = |a: f64, b: Option<f64>| b.is_some_and(|b| (a - b).abs() < 0.5);
    near(p.len * fps, was(1))
        && near(p.at * fps, was(0))
        && near(p.from * fps, was(2))
        && p.own["speed"]
            .as_f64()
            .is_some_and(|s| (s - p.speed).abs() < 1e-6)
}

/// The track a track of the file becomes: the one it was, one that is empty, or a new one.
fn own_track(seq: &mut Sequence, of: &Value, sound: bool, used: &[String]) -> String {
    let kind = if sound {
        TrackKind::Audio
    } else {
        TrackKind::Video
    };
    let was = of["metadata"][otio::OWN]["track"].as_str();
    if let Some(t) = seq
        .tracks
        .iter()
        .find(|t| Some(t.id.as_str()) == was && t.kind == kind)
    {
        return t.id.clone();
    }
    let free = |t: &&Track| {
        t.kind == kind
            && t.id != seq::VOICEOVER
            && !used.contains(&t.id)
            && !t.off
            && !seq.clips.iter().any(|c| c.track == t.id)
    };
    if let Some(t) = seq.tracks.iter().rev().find(free) {
        return t.id.clone();
    }
    let letter = if sound { "a" } else { "v" };
    let id = (1..)
        .map(|n| format!("{letter}{n}"))
        .find(|id| !seq.tracks.iter().any(|t| t.id == *id))
        .expect("numbers do not end");
    let name = of["name"].as_str().filter(|n| !n.trim().is_empty());
    let track = Track::new(
        &id,
        kind,
        name.unwrap_or(if sound { "Sound" } else { "Pictures" }),
    );
    match sound {
        true => seq.tracks.push(track),
        // In front of the others, as it is in the file.
        false => seq.tracks.insert(0, track),
    }
    id
}

/// A piece as a clip.
fn clip_of(p: &Piece, track: &str, file: &Path, b: &Bench<'_>, fps: f64, same_cuts: bool) -> Clip {
    let was: Option<Clip> = serde_json::from_value(p.own["clip"].clone()).ok();
    let sound = track.starts_with('a');
    let url = local(&p.url, file);
    let lay = |c: &mut Clip, a: f64, z: f64| {
        (c.start, c.end) = (round_ms(b.rec(a)), round_ms(b.rec(z)));
    };
    if let Some(mut c) = was.clone().filter(|_| unchanged(p)) {
        if !same_cuts {
            let at = |i: usize| p.own["edit"][i].as_f64().unwrap_or(p.at);
            lay(&mut c, at(0), at(1));
        }
        track.clone_into(&mut c.track);
        return c;
    }
    // Ours keeps what it plays, as it called it; the folder only had a copy.
    let name = p.own["file"].as_str();
    let kept = was.filter(|_| url.file_name().and_then(|n| n.to_str()) == name);
    let mut c = kept.unwrap_or_else(|| {
        let mut c = Clip::new("", track, 0.0, 0.0);
        c.file = Some(url.to_string_lossy().replace('\\', "/"));
        c.label.clone_from(&p.name);
        c
    });
    track.clone_into(&mut c.track);
    let (mut at, mut end, mut from) = (p.at, p.at + p.len, p.from);
    let speed = if p.speed.abs() < 0.01 {
        1.0
    } else {
        p.speed.abs()
    };
    let frame = 1.0 / fps;
    if sound {
        // Two sounds cross where both are heard; out of nothing it is a fade.
        if let Some([before, after]) = p.into {
            match p.met[0] {
                true => {
                    at -= before;
                    from -= before * speed;
                }
                false => c.fade_in = round_ms(after),
            }
        }
        if let Some([before, after]) = p.out {
            match p.met[1] {
                true => end += after,
                false => c.fade_out = round_ms(before),
            }
        }
    } else {
        if let Some([before, after]) = p.into.filter(|d| d[0] + d[1] >= 2.0 * frame) {
            let len = before + after;
            let how = match before / len {
                f if f > 0.75 => " at=before",
                f if f > 0.25 => " at=middle",
                _ => "",
            };
            c.into = Some(format!("dissolve {:.3}{how}", len.min(3.0)));
        }
        if let Some([before, _]) = p.out.filter(|_| !p.met[1]) {
            c.fade_out = round_ms(before);
        }
    }
    let base = |i: usize, or: f64| p.own["base"][i].as_f64().unwrap_or(or);
    let pace = base(1, 1.0).max(0.01);
    c.from = round_ms(((from - base(0, 0.0)) / pace).max(0.0));
    c.speed = (speed / pace * 1e4).round() / 1e4;
    let still = matches!(kind_of(&url), Some(Kind::Image));
    if still {
        (c.from, c.speed) = (0.0, 1.0);
    }
    lay(&mut c, at.max(0.0), end);
    c
}

fn kind_of(path: &Path) -> Option<Kind> {
    let kind = path.extension()?.to_str()?.to_lowercase();
    let still = ["png", "jpg", "jpeg", "webp", "bmp", "tif", "tiff"];
    still.contains(&kind.as_str()).then_some(Kind::Image)
}

/// The markers of a file another editor wrote: on the whole, and on its tracks and clips.
fn marks(all: &Value, b: &Bench<'_>, seq: &mut Sequence) {
    let mut add = |m: &Value, at: f64| {
        let text = |k: &str| m[k].as_str().unwrap_or("").trim();
        let words = if text("comment").is_empty() {
            text("name")
        } else {
            text("comment")
        };
        let colour = match text("color") {
            "GREEN" => "green",
            "BLUE" | "CYAN" => "blue",
            "PINK" | "RED" | "MAGENTA" | "PURPLE" => "pink",
            _ => "",
        };
        let n = seq.markers.len() + 1;
        seq.markers.push(seq::Marker {
            id: format!("x{n}"),
            at: round_ms(b.rec(at)),
            len: round_ms(seconds(&m["marked_range"]["duration"]).unwrap_or(0.0)),
            words: words.to_owned(),
            colour: colour.to_owned(),
            clip: None,
        });
    };
    let at = |m: &Value| seconds(&m["marked_range"]["start_time"]).unwrap_or(0.0);
    let list = |v: &Value| v["markers"].as_array().cloned().unwrap_or_default();
    for m in list(&all["tracks"]) {
        add(&m, at(&m));
    }
    for t in all["tracks"]["children"].as_array().into_iter().flatten() {
        for m in list(t) {
            add(&m, at(&m));
        }
        let mut when = 0.0;
        for c in t["children"].as_array().into_iter().flatten() {
            if schema(c).starts_with("Transition") {
                continue;
            }
            let from = seconds(&c["source_range"]["start_time"]).unwrap_or(0.0);
            for m in list(c) {
                add(&m, when + at(&m) - from);
            }
            when += seconds(&c["source_range"]["duration"]).unwrap_or(0.0);
        }
    }
}
