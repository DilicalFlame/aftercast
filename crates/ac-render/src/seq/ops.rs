//! Every change to a timeline, as one list: what the editor, `aftercast clip` and Claude do
//! to it. A change reads and writes no file, so each can be tried while a clip is dragged.

use super::*;
use serde_json::{Map, Value};

mod marks;
mod range;
mod trim;
pub use marks::Note;
pub use range::make_way;
pub use trim::{How, Side};

/// One change to a timeline. Times are seconds of the edit, as it is watched.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "do", rename_all = "kebab-case")]
pub enum Do {
    /// Clips taken off; `close`: what follows each on its track closes the gap.
    Remove {
        ids: Vec<String>,
        #[serde(default)]
        close: bool,
    },
    /// Cut in two at `at`: what follows plays on from where it was.
    Split {
        ids: Vec<String>,
        at: f64,
    },
    /// Once more, right after themselves.
    Duplicate {
        ids: Vec<String>,
    },
    /// Copied clips, the first coming on at `at`. One from another video says where it
    /// stood there with `on` and `off`, and what its track was with `kind`.
    Paste {
        clips: Vec<Clip>,
        at: f64,
    },
    /// Picked and moved as one from here on, or each alone again.
    Group {
        ids: Vec<String>,
        on: bool,
    },
    /// What is cut away of each side of a picture, 0 to 1; a side left out stays.
    Crop {
        id: String,
        #[serde(default)]
        left: Option<f64>,
        #[serde(default)]
        top: Option<f64>,
        #[serde(default)]
        right: Option<f64>,
        #[serde(default)]
        bottom: Option<f64>,
    },
    /// Something new at `at`, on `track` or on the one it belongs to.
    Add {
        what: New,
        at: f64,
        #[serde(default)]
        track: Option<String>,
    },
    /// Plays another file from its start, and stays what it is.
    Replace {
        id: String,
        asset: i64,
        #[serde(default)]
        label: String,
    },
    /// Fields of a clip by their name in the file; null takes one away.
    Set {
        id: String,
        set: Map<String, Value>,
    },
    /// The same for a track, and for the timeline itself.
    Track {
        id: String,
        set: Map<String, Value>,
    },
    Whole {
        set: Map<String, Value>,
    },
    AddTrack {
        kind: TrackKind,
    },
    /// Put where they are said to lie, each on its track: what a drag sends.
    Lay {
        clips: Vec<Laid>,
    },
    /// An edge put elsewhere. `to` is a second of the edit: where the edge goes, or the
    /// clip's start when it slides; when it slips, the second of its source it starts at.
    Edge {
        id: String,
        #[serde(default)]
        side: Side,
        to: f64,
        #[serde(default)]
        how: How,
    },
    /// What the clips have before or after `at` taken away, and the gap closed.
    ToPlayhead {
        ids: Vec<String>,
        side: Side,
        at: f64,
    },
    /// The gaps of a track closed, all of them or those between two moments.
    CloseGaps {
        track: String,
        #[serde(default)]
        from: f64,
        #[serde(default)]
        to: Option<f64>,
    },
    /// Put in at `at`: what follows on its tracks makes room. `voice`: the voice waits for it.
    Insert {
        what: New,
        at: f64,
        #[serde(default)]
        track: Option<String>,
        #[serde(default)]
        voice: bool,
    },
    /// Put over what is there, which gives way.
    Overwrite {
        what: New,
        at: f64,
        #[serde(default)]
        track: Option<String>,
    },
    /// A stretch taken out, and the hole left: of what you said too, unless `voice` is false.
    Lift {
        from: f64,
        to: f64,
        #[serde(default = "yes")]
        voice: bool,
    },
    /// The same, and the hole closed.
    Extract {
        from: f64,
        to: f64,
        #[serde(default = "yes")]
        voice: bool,
    },
    /// The voice waits `len` seconds at `at`; none: no more.
    Wait {
        at: f64,
        len: Option<f64>,
    },
    /// In and out; either may be missing.
    Marks {
        #[serde(default)]
        from: Option<f64>,
        #[serde(default)]
        to: Option<f64>,
    },
    /// A marker set or changed; a new one without `id`.
    Marker {
        #[serde(default)]
        id: Option<String>,
        #[serde(default)]
        clip: Option<String>,
        #[serde(flatten)]
        note: Note,
    },
    Unmark {
        ids: Vec<String>,
    },
}

fn yes() -> bool {
    true
}

/// Where a clip lies after it was dragged.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Laid {
    pub id: String,
    pub on: f64,
    pub off: f64,
    #[serde(default)]
    pub track: Option<String>,
    #[serde(default)]
    pub from: Option<f64>,
}

/// What is added: words, something from the library, or a file of the project.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct New {
    pub text: String,
    pub asset: Option<i64>,
    pub file: Option<String>,
    pub label: String,
    pub kind: Option<String>,
    /// Seconds it lasts, when it is a video or a sound.
    pub len: Option<f64>,
    pub w: Option<f64>,
    pub h: Option<f64>,
    /// A video that has sound: it gets a clip of its own on a sound track.
    pub sound: bool,
    /// From the beginning of the video to its end.
    pub whole: bool,
}

/// What a clip plays, as far as a change has to know it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Source {
    pub kind: MediaKind,
    /// How long it is, from where the clip's source begins; none: not known.
    pub len: Option<f64>,
}

/// What a change is worked out with: the edit, and who knows the clips' files.
pub struct Bench<'a> {
    /// What of the recording plays, without the timeline's tail.
    pub plan: &'a [Seg],
    /// How long the recording is.
    pub recorded: f64,
    pub source: &'a dyn Fn(&Clip) -> Option<Source>,
}

impl Bench<'_> {
    /// How long the video is, its tail with it.
    pub fn length(&self, seq: &Sequence) -> f64 {
        edit::length(self.plan) + seq.tail
    }

    /// A second of the recording as one of the edit. What is past the recording's end comes
    /// after all of the edit.
    pub fn edit(&self, t: f64) -> f64 {
        if t >= self.recorded {
            edit::length(self.plan) + (t - self.recorded)
        } else {
            edit_at(self.plan, t)
        }
    }

    /// And back: a second of the edit as one of the recording, past its end too.
    pub fn rec(&self, e: f64) -> f64 {
        let mut at = 0.0;
        for s in self.plan {
            let len = (s.end - s.start) / s.speed;
            if e < at + len {
                return s.start + (e - at).max(0.0) * s.speed;
            }
            at += len;
        }
        // At the very end of the edit, the end of what plays; after it, the added end.
        match self.plan.last() {
            Some(s) if e <= at + 1e-6 => s.end,
            _ => self.recorded + (e - at),
        }
    }

    fn start(&self, c: &Clip) -> f64 {
        self.edit(c.start)
    }

    fn end(&self, c: &Clip) -> f64 {
        self.edit(c.end)
    }

    /// Puts a clip from `a` to `b` of the edit.
    fn lay(&self, c: &mut Clip, a: f64, b: f64) {
        (c.start, c.end) = (self.at(a), self.at(b));
    }

    /// A second of the edit as the file keeps it: to the millisecond, and finer where the
    /// voice waits, as a moment of the recording stands for all of it.
    fn at(&self, e: f64) -> f64 {
        let t = self.rec(e);
        let waits = (self.plan.iter()).any(|s| s.waits() && t >= s.start && t < s.end);
        if waits {
            (t * 1e6).round() / 1e6
        } else {
            ms(t)
        }
    }

    /// Whether a clip plays on in its source: a video or a sound does, a picture does not.
    fn runs(&self, c: &Clip) -> bool {
        (self.source)(c).is_some_and(|s| matches!(s.kind, MediaKind::Video | MediaKind::Audio))
    }
}

/// To the millisecond, as the file has it.
fn ms(v: f64) -> f64 {
    (v * 1000.0).round() / 1000.0
}

fn fine(v: f64) -> f64 {
    (v * 10000.0).round() / 10000.0
}

/// An id no clip, track or group has yet.
fn fresh(seq: &Sequence, letter: &str) -> String {
    let taken = |id: &str| {
        seq.clips
            .iter()
            .any(|c| c.id == id || c.group.as_deref() == Some(id))
    };
    (seq.clips.len() + 1..)
        .map(|n| format!("{letter}{n}"))
        .find(|id| !taken(id))
        .expect("numbers do not end")
}

fn find<'a>(seq: &'a Sequence, id: &str) -> Result<&'a Clip> {
    let c = seq.clips.iter().find(|c| c.id == id);
    c.ok_or_else(|| format!("There is no clip {id} on the timeline"))
}

fn find_mut<'a>(seq: &'a mut Sequence, id: &str) -> Result<&'a mut Clip> {
    let c = seq.clips.iter_mut().find(|c| c.id == id);
    c.ok_or_else(|| format!("There is no clip {id} on the timeline"))
}

/// The track the scenes are on: the lowest of the pictures that shows.
pub fn scenes_track(seq: &Sequence) -> Option<&Track> {
    let mut rev = seq.tracks.iter().rev();
    rev.find(|t| t.kind == TrackKind::Video && !t.off)
}

/// A new picture track over the others.
fn over_all(seq: &mut Sequence, name: &str) -> String {
    let n = count(seq, TrackKind::Video) + 1;
    let id = format!("v{n}");
    seq.tracks
        .insert(0, Track::new(&id, TrackKind::Video, name));
    id
}

fn count(seq: &Sequence, kind: TrackKind) -> usize {
    seq.tracks.iter().filter(|t| t.kind == kind).count()
}

/// The track words and boxed pictures go on: the first over the scenes that is not locked.
fn overlays(seq: &mut Sequence, name: &str) -> String {
    let scenes = scenes_track(seq).map(|t| t.id.clone());
    let free = |t: &&Track| t.kind == TrackKind::Video && Some(&t.id) != scenes.as_ref() && !t.lock;
    match seq.tracks.iter().find(free) {
        Some(t) => t.id.clone(),
        None => over_all(seq, name),
    }
}

/// The video made longer, when something now ends after it.
fn grow(seq: &mut Sequence, b: &Bench, end: f64) {
    let more = end - b.length(seq);
    if more > 0.02 {
        seq.tail = ((seq.tail + more) * 100.0).round() / 100.0;
    }
}

/// `seq` after `what`, as far as the timeline goes: what the voice does is done by whoever
/// has the project (`aftercast`'s `clip_cmd::change`). The clips it makes are the ones with an id `seq` does not have.
pub fn apply(seq: &Sequence, b: &Bench, what: &Do) -> Result<Sequence> {
    let mut s = seq.clone();
    match what {
        Do::Remove { ids, close } => remove(&mut s, b, ids, *close)?,
        Do::Split { ids, at } => split(&mut s, b, ids, *at)?,
        Do::Duplicate { ids } => {
            let clips: Vec<Clip> = ids
                .iter()
                .map(|id| find(seq, id).cloned())
                .collect::<Result<_>>()?;
            let end = clips.iter().map(|c| b.end(c)).fold(0.0, f64::max);
            paste(&mut s, b, &clips, end);
        }
        Do::Paste { clips, at } => paste(&mut s, b, clips, *at),
        Do::Group { ids, on } => {
            if *on && ids.len() < 2 {
                return Err("Pick two or more first (Shift click)".into());
            }
            let g = on.then(|| fresh(&s, "g"));
            for c in s.clips.iter_mut().filter(|c| ids.contains(&c.id)) {
                c.group = g.clone();
            }
        }
        Do::Crop {
            id,
            left,
            top,
            right,
            bottom,
        } => crop(find_mut(&mut s, id)?, [*left, *top, *right, *bottom]),
        Do::Add { what, at, track } => add(&mut s, b, what, *at, track.as_deref())?,
        Do::Replace { id, asset, label } => {
            let c = find_mut(&mut s, id)?;
            (c.asset, c.file, c.from) = (Some(*asset), None, 0.0);
            if !label.is_empty() {
                c.label = label.chars().take(80).collect();
            }
        }
        Do::Set { id, set } => {
            let c = find_mut(&mut s, id)?;
            *c = with(c, set, &["id"])?;
        }
        Do::Track { id, set } => {
            let t = s.tracks.iter_mut().find(|t| t.id == *id);
            let t = t.ok_or_else(|| format!("There is no track {id}"))?;
            *t = with(t, set, &["id", "kind"])?;
        }
        Do::Whole { set } => s = with(&s, set, &["clips", "tracks"])?,
        Do::AddTrack { kind } => add_track(&mut s, *kind),
        Do::Lay { clips } => lay(&mut s, b, clips)?,
        Do::Edge { id, side, to, how } => trim::trim(&mut s, b, id, *side, *to, *how)?,
        Do::ToPlayhead { ids, side, at } => trim::to_playhead(&mut s, b, ids, *side, *at)?,
        Do::CloseGaps { track, from, to } => {
            trim::close_gaps(&mut s, b, track, *from, to.unwrap_or(f64::INFINITY))?;
        }
        Do::Insert {
            what, at, track, ..
        } => range::insert(&mut s, b, what, *at, track.as_deref())?,
        Do::Overwrite { what, at, track } => {
            range::overwrite(&mut s, b, what, *at, track.as_deref())?;
        }
        Do::Lift { from, to, .. } => range::lift(&mut s, b, *from, *to)?,
        Do::Extract { from, to, voice } => range::extract(&mut s, b, *from, *to, *voice)?,
        Do::Wait { .. } => {}
        Do::Marks { from, to } => marks::marks(&mut s, b, *from, *to)?,
        Do::Marker { id, clip, note } => {
            marks::marker(&mut s, b, id.as_deref(), clip.as_deref(), note)?;
        }
        Do::Unmark { ids } => marks::unmark(&mut s, ids)?,
    }
    marks::follow(&mut s, b, seq);
    Ok(s)
}

/// `of` with the fields of `set` in place of its own, those of `not` left alone.
fn with<T: Serialize + serde::de::DeserializeOwned>(
    of: &T,
    set: &Map<String, Value>,
    not: &[&str],
) -> Result<T> {
    let mut v = serde_json::to_value(of).map_err(|e| e.to_string())?;
    let fields = v.as_object_mut().ok_or("not a thing with fields")?;
    for (k, x) in set {
        if not.contains(&k.as_str()) {
            return Err(format!("{k} cannot be changed this way"));
        }
        if x.is_null() {
            fields.remove(k);
        } else {
            fields.insert(k.clone(), x.clone());
        }
    }
    serde_json::from_value(v).map_err(|e| format!("That does not fit: {e}"))
}

fn remove(s: &mut Sequence, b: &Bench, ids: &[String], close: bool) -> Result<()> {
    let (mut gone, kept): (Vec<Clip>, Vec<Clip>) = std::mem::take(&mut s.clips)
        .into_iter()
        .partition(|c| ids.contains(&c.id));
    s.clips = kept;
    if !close {
        return Ok(());
    }
    // The last first, so that what is before it still stands where it did.
    gone.sort_by(|p, q| q.start.total_cmp(&p.start));
    // A picture and its sound go together, and close one gap: what followed them moves once.
    let (mut at, mut moved) = (f64::INFINITY, Vec::new());
    for g in gone {
        if (b.start(&g) - at).abs() > 0.01 {
            (at, moved) = (b.start(&g), Vec::new());
        }
        let (end, len) = (b.end(&g), b.end(&g) - b.start(&g));
        let after =
            |c: &&Clip| c.track == g.track && b.start(c) >= end - 0.01 && !moved.contains(&c.id);
        let moves: Vec<_> = (s.clips.iter().filter(after))
            .map(|c| (c.id.clone(), len))
            .collect();
        moved.extend(trim::sooner(s, b, &moves)?);
    }
    Ok(())
}

fn split(s: &mut Sequence, b: &Bench, ids: &[String], at: f64) -> Result<()> {
    let t = b.at(at);
    let mut done = 0;
    for id in ids {
        let c = find(s, id)?.clone();
        if !(at > b.start(&c) + 0.05 && at < b.end(&c) - 0.05) {
            continue;
        }
        let mut d = Clip {
            id: fresh(s, "c"),
            start: t,
            into: None,
            scene: None,
            ..c.clone()
        };
        if b.runs(&c) {
            d.from = ms(c.from + (at - b.start(&c)));
        }
        let c = find_mut(s, id)?;
        (c.end, c.out) = (t, None);
        s.clips.push(d);
        done += 1;
    }
    match done {
        0 => Err("Put the playhead inside the clip".into()),
        _ => Ok(()),
    }
}

fn paste(s: &mut Sequence, b: &Bench, clips: &[Clip], at: f64) {
    // Where each stood: in the other video when it says so, else here.
    let (mut list, mut kinds) = (Vec::new(), Vec::new());
    for c in clips {
        let mut c = c.clone();
        let mut number = |k: &str| c.extra.remove(k).and_then(|v| v.as_f64());
        let (on, off) = (number("on"), number("off"));
        let kind = c.extra.remove("kind");
        let span = (on.unwrap_or(b.start(&c)), off.unwrap_or(b.end(&c)));
        kinds.push(match kind.as_ref().and_then(Value::as_str) {
            Some("audio") => TrackKind::Audio,
            _ => TrackKind::Video,
        });
        list.push((c, span));
    }
    let base = list.iter().map(|(_, s)| s.0).fold(f64::MAX, f64::min);
    let mut groups = std::collections::HashMap::new();
    let mut end = 0.0_f64;
    for ((mut c, (x, y)), kind) in list.into_iter().zip(kinds) {
        // Its own track, or one of the same kind: another project may not have it.
        if !s.tracks.iter().any(|t| t.id == c.track) {
            let like = s.tracks.iter().find(|t| t.kind == kind);
            if let Some(t) = like.or(s.tracks.first()) {
                c.track = t.id.clone();
            }
        }
        if let Some(g) = &c.group {
            let new = groups.entry(g.clone()).or_insert_with(|| fresh(s, "g"));
            c.group = Some(new.clone());
        }
        c.id = fresh(s, "c");
        (c.into, c.scene) = (None, None);
        b.lay(&mut c, x - base + at, y - base + at);
        end = end.max(y - base + at);
        s.clips.push(c);
    }
    grow(s, b, end);
}

/// A boxed picture keeps what stays of it where it was.
fn crop(c: &mut Clip, sides: [Option<f64>; 4]) {
    let [ox, oy, ow, oh] = c.crop.unwrap_or([0.0, 0.0, 1.0, 1.0]);
    let was = [ox, oy, 1.0 - ox - ow, 1.0 - oy - oh];
    let now: [f64; 4] = std::array::from_fn(|i| sides[i].unwrap_or(was[i]));
    let (x, y) = (now[0], now[1]);
    let w = (1.0 - x - now[2]).max(0.05);
    let h = (1.0 - y - now[3]).max(0.05);
    if let Some([px, py, pw, ph]) = c.place.filter(|p| p[3] > 0.0) {
        let (fw, fh) = (pw / ow, ph / oh);
        let to = [px + (x - ox) * fw, py + (y - oy) * fh, w * fw, h * fh];
        c.place = Some(to.map(fine));
    }
    let to = [x, y, w, h].map(fine);
    c.crop = (to != [0.0, 0.0, 1.0, 1.0]).then_some(to);
}

fn add(s: &mut Sequence, b: &Bench, n: &New, at: f64, track: Option<&str>) -> Result<()> {
    if let Some(id) = track
        && !s.tracks.iter().any(|t| t.id == id)
    {
        return Err(format!("There is no track {id}"));
    }
    let total = b.length(s);
    let label: String = n.label.chars().take(80).collect();
    if n.whole {
        let t = match scenes_track(s) {
            Some(t) => t.id.clone(),
            None => {
                s.tracks
                    .insert(0, Track::new("v1", TrackKind::Video, "Pictures"));
                "v1".into()
            }
        };
        let mut c = Clip::new(fresh(s, "c"), t, 0.0, 0.0);
        (c.asset, c.file, c.label) = (n.asset, n.file.clone(), label);
        b.lay(&mut c, 0.0, total);
        s.clips.push(c);
        return Ok(());
    }
    if !n.text.is_empty() {
        let t = match track {
            Some(t) => t.to_owned(),
            None => overlays(s, "Titles"),
        };
        let mut c = Clip::new(fresh(s, "t"), t, 0.0, 0.0);
        b.lay(&mut c, at, (at + 4.0).min(total).max(at + 0.1));
        (c.text, c.label) = (n.text.clone(), n.text.lines().next().unwrap_or("").into());
        c.place = Some([0.0, 0.72, 1.0, 0.0]);
        (c.fade_in, c.fade_out) = (0.3, 0.3);
        s.clips.push(c);
        return Ok(());
    }
    if n.asset.is_some() {
        add_asset(s, b, n, at, track, label)
    } else if n.file.is_some() {
        add_file(s, b, n, at, track, label)
    } else {
        Err("Say what to add: words, something from the library, or a file".into())
    }
}

/// One of the library: on its track for a few seconds, music to the end of the video.
fn add_asset(
    s: &mut Sequence,
    b: &Bench,
    n: &New,
    at: f64,
    track: Option<&str>,
    label: String,
) -> Result<()> {
    let total = b.length(s);
    let kind = n.kind.as_deref().unwrap_or("image");
    let want = match kind {
        "audio" => TrackKind::Audio,
        _ => TrackKind::Video,
    };
    let track = match track {
        Some(t) => t.to_owned(),
        None => {
            let scenes = scenes_track(s).map(|t| t.id.clone());
            let fits = |t: &&Track| t.kind == want && !t.lock && t.id != VOICEOVER;
            let at = s.tracks.iter().filter(fits);
            let id = match want {
                TrackKind::Audio => at.map(|t| t.id.clone()).next_back(),
                TrackKind::Video => at
                    .map(|t| t.id.clone())
                    .find(|t| Some(t) != scenes.as_ref()),
            };
            id.or(scenes).ok_or("There is no free track for it")?
        }
    };
    let on = s.tracks.iter().find(|t| t.id == track).map(|t| t.kind);
    let sound = on == Some(TrackKind::Audio);
    let music = track == "a3";
    let len = match kind {
        _ if music => n.len.unwrap_or(60.0).min(total - at),
        _ if sound => n.len.unwrap_or(4.0).min(6.0),
        "video" => n.len.unwrap_or(6.0).min(10.0),
        "gif" => 4.0,
        _ => 5.0,
    };
    let mut c = Clip::new(fresh(s, if sound { "s" } else { "c" }), track, 0.0, 0.0);
    b.lay(&mut c, at, (at + len).min(total).max(at + 0.1));
    (c.asset, c.label) = (n.asset, label);
    if kind == "image" {
        c.motion = Move::In;
    }
    if !sound && n.h > n.w {
        c.fit = Fit::Contain;
    }
    if music {
        (c.gain, c.duck, c.repeat) = (0.35, true, true);
        (c.fade_in, c.fade_out) = (1.0, 2.0);
    }
    if !sound && scenes_track(s).is_none_or(|t| t.id != c.track) {
        c.place = Some([0.62, 0.06, 0.33, 0.0]);
        (c.fade_in, c.fade_out) = (0.25, 0.25);
    }
    s.clips.push(c);
    Ok(())
}

/// A file of the project, all of it. A video brings its picture and, on a sound track, its
/// sound; the two move as one.
fn add_file(
    s: &mut Sequence,
    b: &Bench,
    n: &New,
    mut at: f64,
    track: Option<&str>,
    label: String,
) -> Result<()> {
    let total = b.length(s);
    if track == Some(VOICEOVER) {
        at = at.max(total); // over the recording, it is the voice
    }
    if at >= total - 0.2 {
        at = total;
    }
    let len = n.len.unwrap_or(5.0);
    let on = track.and_then(|id| s.tracks.iter().find(|t| t.id == id));
    let on = on.map(|t| (t.id.clone(), t.kind));
    let heard = matches!(on, Some((_, TrackKind::Audio)));
    let kind = n.kind.as_deref().unwrap_or("image");
    let mut made: Vec<Clip> = Vec::new();
    let lay = |id: String, track: String| {
        let mut c = Clip::new(id, track, 0.0, 0.0);
        b.lay(&mut c, at, at + len);
        (c.file, c.label) = (n.file.clone(), label.clone());
        c
    };
    if kind != "audio" && !heard {
        let t = match &on {
            Some((id, _)) => id.clone(),
            None => overlays(s, "Overlays"),
        };
        let mut c = lay(fresh(s, "c"), t);
        if kind == "video" {
            c.fit = Fit::Contain;
        } else {
            c.place = Some([0.2, 0.2, 0.6, 0.0]);
        }
        made.push(c);
    }
    if kind == "audio" || (kind == "video" && n.sound) {
        let t = match on {
            Some((id, TrackKind::Audio)) => id,
            _ => {
                if !s.tracks.iter().any(|t| t.id == "a4") {
                    s.tracks.push(Track::new("a4", TrackKind::Audio, "Audio"));
                }
                "a4".into()
            }
        };
        made.push(lay(fresh(s, "s"), t));
    }
    if made.is_empty() {
        return Err("It has no sound for a sound track".into());
    }
    if made.len() > 1 {
        let g = fresh(s, "g");
        for c in &mut made {
            c.group = Some(g.clone());
        }
    }
    s.clips.extend(made);
    grow(s, b, at + len);
    Ok(())
}

fn add_track(s: &mut Sequence, kind: TrackKind) {
    match kind {
        TrackKind::Video => {
            let n = count(s, kind) + 1;
            over_all(s, &format!("Overlays {n}"));
        }
        TrackKind::Audio => {
            // The first sound track is the added voice's: they are counted from after it.
            let mut n = count(s, kind) + 2;
            while s.tracks.iter().any(|t| t.id == format!("a{n}")) {
                n += 1;
            }
            let t = Track::new(&format!("a{n}"), kind, &format!("Sounds {n}"));
            s.tracks.push(t);
        }
    }
}

fn lay(s: &mut Sequence, b: &Bench, clips: &[Laid]) -> Result<()> {
    let mut end = 0.0_f64;
    for l in clips {
        if let Some(t) = &l.track {
            let kind = |id: &str| s.tracks.iter().find(|t| t.id == id).map(|t| t.kind);
            if kind(t).is_none() || kind(t) != kind(&find(s, &l.id)?.track) {
                return Err("A picture goes on a picture track, a sound on a sound track".into());
            }
        }
        let c = find_mut(s, &l.id)?;
        let on = l.on.max(0.0);
        b.lay(c, on, l.off.max(on + 0.03));
        if let Some(t) = &l.track {
            c.track = t.clone();
        }
        if let Some(from) = l.from {
            c.from = ms(from.max(0.0));
        }
        end = end.max(l.off);
    }
    grow(s, b, end);
    Ok(())
}

/// Names the change in plain words, for the list of steps: what it did, and to what.
pub fn named(what: &Do, seq: &Sequence, after: &Sequence) -> String {
    let name = |id: &String| {
        let c = seq.clips.iter().find(|c| c.id == *id);
        c.map_or_else(|| "a clip".to_owned(), |c| c.name(24))
    };
    let all = |ids: &[String]| match ids {
        [one] => name(one),
        _ => format!("{} clips", ids.len()),
    };
    let track = |id: &str| {
        let t = seq.tracks.iter().find(|t| t.id == id);
        t.map_or(id.to_owned(), |t| t.name.clone())
    };
    let new = |what: &New| {
        let n = if what.text.is_empty() {
            &what.label
        } else {
            &what.text
        };
        short(n, 24)
    };
    // How much longer or shorter a clip is now.
    let longer = |id: &String| {
        let len = |s: &Sequence| {
            let c = s.clips.iter().find(|c| c.id == *id);
            c.map_or(0.0, |c| c.end - c.start)
        };
        let by = len(after) - len(seq);
        let way = if by < 0.0 { "Trimmed" } else { "Made longer:" };
        (by.abs() > 0.02).then(|| format!("{way} {} by {:.1} s", name(id), by.abs()))
    };
    match what {
        Do::Remove { ids, close: false } => format!("Removed {}", all(ids)),
        Do::Remove { ids, .. } => format!("Removed {} and closed the gap", all(ids)),
        Do::Split { ids, .. } => format!("Split {}", all(ids)),
        Do::Duplicate { ids } => format!("Copied {}", all(ids)),
        Do::Paste { clips, .. } => match &clips[..] {
            [one] => format!("Pasted {}", one.name(24)),
            _ => format!("Pasted {} clips", clips.len()),
        },
        Do::Group { ids, on: true } => format!("Grouped {} clips", ids.len()),
        Do::Group { .. } => "Took a group apart".into(),
        Do::Crop { id, .. } => format!("Cropped {}", name(id)),
        Do::Insert { what, .. } => format!("Put in {}", new(what)),
        Do::Overwrite { what, .. } => format!("Put {} over what was there", new(what)),
        Do::Lift { from, to, .. } => format!("Lifted out {:.1} s", to - from),
        Do::Extract { from, to, .. } => format!("Took out {:.1} s", to - from),
        Do::Wait { len: Some(len), .. } => format!("The voice waits {len:.1} s"),
        Do::Wait { .. } => "The voice does not wait".into(),
        Do::Marks { .. } => "Marked a stretch".into(),
        Do::Marker { id: Some(_), .. } => "Changed a marker".into(),
        Do::Marker { .. } => "Set a marker".into(),
        Do::Unmark { ids } if ids.len() == 1 => "Removed a marker".into(),
        Do::Unmark { ids } => format!("Removed {} markers", ids.len()),
        Do::Add { what, .. } => {
            format!("Added {}", new(what))
        }
        Do::Replace { id, .. } => format!("Swapped {}", name(id)),
        Do::Set { id, set } => format!("{} {}", changed(set), name(id)),
        Do::Track { id, set } => {
            let on = |k: &str| set.get(k).map(|v| v.as_bool() == Some(true));
            match (on("off"), on("lock")) {
                (Some(true), _) => format!("Switched off {}", track(id)),
                (Some(false), _) => format!("Switched on {}", track(id)),
                (_, Some(true)) => format!("Locked {}", track(id)),
                (_, Some(false)) => format!("Unlocked {}", track(id)),
                _ if set.contains_key("gain") => format!("Changed how loud {} is", track(id)),
                _ => format!("Changed {}", track(id)),
            }
        }
        Do::Whole { set } => match set.keys().next().map(String::as_str) {
            Some("voice") => "Changed how loud your voice is".into(),
            Some("tail") => "Moved the end of the video".into(),
            Some("size") => "Changed the size of the video".into(),
            _ => "Changed the whole video".into(),
        },
        Do::AddTrack { .. } => "Added a track".into(),
        Do::Edge { id, how, .. } => match how {
            How::Slip => format!("Slipped {}", name(id)),
            How::Slide => format!("Slid {}", name(id)),
            How::Roll => format!("Moved the cut at {}", name(id)),
            _ => longer(id).unwrap_or_else(|| format!("Trimmed {}", name(id))),
        },
        Do::ToPlayhead {
            ids,
            side: Side::Start,
            ..
        } => format!("Trimmed the start of {}", all(ids)),
        Do::ToPlayhead { ids, .. } => format!("Trimmed the end of {}", all(ids)),
        Do::CloseGaps { track: id, to, .. } => match to {
            Some(_) => format!("Closed a gap on {}", track(id)),
            None => format!("Closed the gaps on {}", track(id)),
        },
        Do::Lay { clips } => {
            if let [one] = &clips[..]
                && let Some(said) = longer(&one.id)
            {
                return said;
            }
            let ids: Vec<String> = clips.iter().map(|l| l.id.clone()).collect();
            format!("Moved {}", all(&ids))
        }
    }
}

/// What a change of fields does, before the clip's name.
fn changed(set: &Map<String, Value>) -> &'static str {
    let has = |names: &[&str]| names.iter().any(|n| set.contains_key(*n));
    match () {
        () if has(&["grade"]) => "Changed the colours of",
        () if has(&["text"]) => "Wrote",
        () if has(&["gain", "fade_in", "fade_out", "duck", "pan", "loop"]) => {
            "Changed the sound of"
        }
        () if has(&["into", "out", "anim_in", "anim_out"]) => "Changed how it comes and goes:",
        () if has(&["keys", "move"]) => "Changed the movement of",
        () if has(&["place", "rotate", "tilt", "fit", "flip_x", "flip_y", "crop"]) => "Placed",
        () if has(&["label"]) => "Named",
        () => "Changed",
    }
}

/// At most `n` letters of the first line.
fn short(text: &str, n: usize) -> String {
    let line = text.lines().next().unwrap_or_default().trim();
    match line.char_indices().nth(n) {
        Some((i, _)) => format!("{}...", line[..i].trim_end()),
        None => line.to_owned(),
    }
}

impl Clip {
    /// What a person calls it: its words, its label or its file's name.
    pub fn name(&self, n: usize) -> String {
        let file = self
            .file
            .as_deref()
            .and_then(|f| f.rsplit(['/', '\\']).next());
        let all = [self.text.as_str(), self.label.as_str(), file.unwrap_or("")];
        let of = all.into_iter().find(|t| !t.trim().is_empty());
        short(of.unwrap_or(&self.id), n)
    }
}

#[cfg(test)]
mod tests;
