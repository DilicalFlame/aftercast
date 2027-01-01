//! Every change to a timeline, as one list: what the editor, `aftercast clip` and Claude do
//! to it. A change reads and writes no file, so each can be tried while a clip is dragged.

use super::*;
use serde_json::{Map, Value};
use std::collections::HashMap;

mod add;
mod carry;
mod fit;
mod marks;
mod pace;
mod pair;
mod range;
mod some;
mod trim;
mod words;
use add::add;
pub use fit::fit;
pub use marks::Note;
pub use pace::through;
pub use pair::adrift;
pub use range::make_way;
pub use some::SOME;
pub use trim::{How, Side};
pub use words::named;
use words::short;

/// The points of a sound: they stay with it where its start is moved.
const SOUND: &[&str] = &["gain", "pan"];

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
    /// Plays another file, and stays what it is.
    Replace {
        id: String,
        #[serde(default)]
        asset: Option<i64>,
        #[serde(default)]
        file: Option<String>,
        #[serde(default)]
        label: String,
        /// The second of it to begin with.
        #[serde(default)]
        from: f64,
        /// Begins where it sounds as what is there does: `from` is found by who has the files.
        #[serde(default)]
        by_sound: bool,
        /// One too short plays slower, to fill the time; else the clip gets shorter.
        #[serde(default)]
        slow: bool,
        /// It has a sound, for the other half of the clip.
        #[serde(default)]
        sound: bool,
    },
    /// Faster or slower: what follows comes along, or with `keep` the clips stay as long.
    Speed {
        ids: Vec<String>,
        speed: f64,
        #[serde(default)]
        keep: bool,
        /// Its voice goes up and down with the speed; none: as it was.
        #[serde(default)]
        tape: Option<bool>,
    },
    /// The last picture of a clip before `at` stands still for `len` seconds, and what follows
    /// makes room. `file` is that picture, made by who has the files; `voice`: it waits.
    Freeze {
        id: String,
        at: f64,
        len: f64,
        #[serde(default)]
        file: Option<String>,
        #[serde(default)]
        voice: bool,
    },
    /// Cuts through which one file goes on, joined again: those before these clips, or all.
    Rejoin {
        #[serde(default)]
        ids: Vec<String>,
    },
    /// Some of what `like` has, by the names of [`SOME`], for these clips.
    PasteSome {
        ids: Vec<String>,
        like: Box<Clip>,
        what: Vec<String>,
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
        /// Only this half of a piece of footage, its picture or its sound.
        #[serde(default)]
        alone: bool,
    },
    /// A picture and its sound moved and trimmed as one from here on, or each by itself.
    Link {
        ids: Vec<String>,
        on: bool,
    },
    /// The sound of a clip comes in so many seconds before its picture; below 0, after it.
    Lead {
        id: String,
        sound: f64,
    },
    /// The sound of a clip brought back in step with its picture: moved, or with `slip` where
    /// it is, playing another part.
    Step {
        id: String,
        #[serde(default)]
        slip: bool,
    },
    /// A sound and the one before it on its track overlap for so long.
    Cross {
        id: String,
        len: f64,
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
    /// A part of a file put in by its marks and those of the video: see [`fit`].
    Fit {
        what: New,
        #[serde(default)]
        from: Option<f64>,
        #[serde(default)]
        to: Option<f64>,
        #[serde(default)]
        track: Option<String>,
        /// Four marks: the part plays in the time there is, else its end is left out.
        #[serde(default)]
        speed: bool,
        /// What follows makes room, else what is there gives way.
        #[serde(default)]
        push: bool,
        #[serde(default)]
        voice: bool,
    },
    /// How these come in after what is before them; of several, each the next in turn.
    Ways {
        ids: Vec<String>,
        into: Vec<String>,
    },
    /// The recording's picture so large at every other cut; none: as it was recorded.
    Closer {
        #[serde(default)]
        size: Option<f64>,
        /// What stays where it is, in parts of the frame.
        #[serde(default)]
        about: Option<[f64; 2]>,
    },
    /// Taken out of its row and put in before another clip, or at the row's end.
    Move {
        id: String,
        #[serde(default)]
        before: Option<String>,
    },
    /// Cuts found in what a clip plays, at seconds of its source: as cuts or as markers.
    Scenes {
        id: String,
        at: Vec<f64>,
        #[serde(default)]
        cut: bool,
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
    /// Only the part of it between these seconds, and how fast it plays.
    pub from: Option<f64>,
    pub to: Option<f64>,
    pub speed: Option<f64>,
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
        let used = |of: &Option<String>| of.as_deref() == Some(id);
        (seq.clips.iter()).any(|c| c.id == id || used(&c.group) || used(&c.link))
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

fn cut(way: &str) -> bool {
    way.split_whitespace().next().is_none_or(|w| w == "cut")
}

fn known(way: &str) -> bool {
    cut(way) || way.starts_with("match") || transition(way).is_some()
}

/// What a change by marks comes to; none: it is one that says where it goes.
pub fn worked_out(what: &Do) -> Result<Option<Do>> {
    let Do::Fit {
        what,
        from,
        to,
        track,
        speed,
        push,
        voice,
    } = what
    else {
        return Ok(None);
    };
    fit(
        what,
        (*from, *to),
        *speed,
        track.as_deref(),
        (*push, *voice),
    )
    .map(Some)
}

/// `seq` after `what`, as far as the timeline goes: what the voice does is done by whoever
/// has the project (`aftercast`'s `clip_cmd::change`). The clips it makes are the ones with an id `seq` does not have.
pub fn apply(seq: &Sequence, b: &Bench, what: &Do) -> Result<Sequence> {
    if let Some(what) = worked_out(what)? {
        return apply(seq, b, &what);
    }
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
            paste(&mut s, b, &clips, end)?;
        }
        Do::Paste { clips, at } => paste(&mut s, b, clips, *at)?,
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
        Do::Replace {
            id,
            asset,
            file,
            label,
            from,
            slow,
            sound,
            ..
        } => {
            let to = (*asset, file.clone());
            replace(&mut s, b, id, to, label, *from, (*slow, *sound))?;
        }
        Do::Speed {
            ids,
            speed,
            keep,
            tape,
        } => pace::speed(&mut s, b, ids, *speed, *keep, *tape)?,
        Do::Freeze {
            id, at, len, file, ..
        } => {
            let file = file.as_ref().ok_or("The still is not made yet")?;
            pace::freeze(&mut s, b, id, (*at, *len), file)?;
        }
        Do::Rejoin { ids } => pace::rejoin(&mut s, b, ids)?,
        Do::PasteSome { ids, like, what } => some::paste(&mut s, b, ids, like, what)?,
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
        Do::Edge {
            id,
            side,
            to,
            how,
            alone,
        } => trim::trim(&mut s, b, id, *side, *to, (*how, *alone))?,
        Do::Link { ids, on } => pair::link(&mut s, b, ids, *on)?,
        Do::Lead { id, sound } => pair::lead(&mut s, b, id, *sound)?,
        Do::Step { id, slip } => pair::step(&mut s, b, id, *slip)?,
        Do::Cross { id, len } => pair::cross(&mut s, b, id, *len)?,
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
        Do::Lift { from, to, voice } => range::lift(&mut s, b, *from, *to, *voice)?,
        Do::Extract { from, to, voice } => range::extract(&mut s, b, *from, *to, *voice)?,
        Do::Scenes { id, at, cut } => fit::scenes(&mut s, b, id, at, *cut)?,
        Do::Ways { ids, into } => {
            if let Some(no) = into.iter().find(|w| !known(w)) {
                return Err(format!("{no}: there is no such way in"));
            }
            for (i, id) in ids.iter().enumerate() {
                let way = into.get(i % into.len().max(1)).filter(|w| !cut(w));
                find_mut(&mut s, id)?.into = way.cloned();
            }
        }
        Do::Closer { size, about } => {
            if size.is_some_and(|k| !(1.0..=2.0).contains(&k)) {
                return Err("It is 1 to 2 times as large".into());
            }
            let about = about.or(s.punch.as_ref().map(|p| p.about));
            s.punch = size.map(|k| Punch::new(k, about));
        }
        Do::Move { id, before } => carry::carry(&mut s, b, id, before.as_deref())?,
        Do::Wait { .. } | Do::Fit { .. } => {}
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

/// Has a clip play another file, and its other half too when both played the same and the new
/// one has a picture and a sound.
fn replace(
    s: &mut Sequence,
    b: &Bench,
    id: &str,
    (asset, file): (Option<i64>, Option<String>),
    label: &str,
    from: f64,
    (slow, sound): (bool, bool),
) -> Result<()> {
    if asset.is_none() && file.is_none() {
        return Err("Say what to put in its place".into());
    }
    let was = find(s, id)?.clone();
    let mut all = vec![id.to_owned()];
    if sound {
        let same =
            |h: &String| find(s, h).is_ok_and(|h| (h.asset, &h.file) == (was.asset, &was.file));
        all.extend(trim::halves(s, b, id)?.into_iter().filter(same));
    }
    for id in all {
        let c = find_mut(s, &id)?;
        (c.asset, c.file, c.from) = (asset, file.clone(), ms(from.max(0.0)));
        c.unreversed = None;
        if !label.is_empty() {
            c.label = label.chars().take(80).collect();
        }
        let c = c.clone();
        let Some(all) = (b.source)(&c).filter(|_| b.runs(&c)).and_then(|s| s.len) else {
            continue;
        };
        let (x, y) = (b.start(&c), b.end(&c));
        let has = c.shown_at(all);
        if c.repeat || has >= y - x - 0.01 {
            continue;
        }
        if has <= 0.1 {
            return Err("There is nothing left of the file from there".into());
        }
        let now = find_mut(s, &id)?;
        if slow {
            now.speed = fine((c.rate() * has / (y - x)).max(pace::PACE.0));
        }
        let has = now.shown_at(all).min(y - x);
        b.lay(now, x, x + has);
    }
    Ok(())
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
    let mut links = HashMap::new(); // the second halves are a pair of their own
    let mut all: Vec<String> = Vec::new();
    for id in ids {
        pair::tie(s, b, id)?;
        for id in [vec![id.clone()], trim::halves(s, b, id)?].concat() {
            if !all.contains(&id) {
                all.push(id);
            }
        }
    }
    for id in &all {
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
            d.from = ms(c.source_at(at - b.start(&c)));
        }
        // Its movement goes on: the points before it are before its start.
        let gone = at - b.start(&c);
        d.keys.moved(&[], |t| ms(t - gone));
        if let Some(l) = &c.link {
            let new = links.entry(l.clone()).or_insert_with(|| fresh(s, "l"));
            d.link = Some(new.clone());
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

fn paste(s: &mut Sequence, b: &Bench, clips: &[Clip], at: f64) -> Result<()> {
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
    let (mut groups, mut links) = (HashMap::new(), HashMap::new());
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
        if let Some(l) = &c.link {
            let new = links.entry(l.clone()).or_insert_with(|| fresh(s, "l"));
            c.link = Some(new.clone());
        }
        // Where its light was put off it does not go.
        let on = s.tracks.iter().find(|t| t.id == c.track);
        if let Some(t) = on.filter(|t| t.aim == Some(false)) {
            c.track = lit(s, t.kind)?;
        }
        c.id = fresh(s, "c");
        (c.into, c.scene) = (None, None);
        b.lay(&mut c, x - base + at, y - base + at);
        end = end.max(y - base + at);
        s.clips.push(c);
    }
    grow(s, b, end);
    Ok(())
}

/// The first track of a kind with its light on.
fn lit(s: &Sequence, kind: TrackKind) -> Result<String> {
    let on = |t: &&Track| t.kind == kind && t.aimed() && t.id != VOICEOVER;
    let what = match kind {
        TrackKind::Video => "a picture track",
        TrackKind::Audio => "a sound track",
    };
    let found = s.tracks.iter().find(on).map(|t| t.id.clone());
    found.ok_or_else(|| format!("Put the light of {what} on first: it says where this goes"))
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
