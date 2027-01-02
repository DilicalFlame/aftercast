//! The list of every change there is to a timeline, and what each is told.

use super::*;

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
    /// The captions become clips on a track of their own, made from what is said. `off`: that
    /// goes again, and with it what was changed by hand. `another`: one more track of them,
    /// with the words written out, for another language.
    Captions {
        /// Where each comes on and goes off, and the stretch whose words it says, in seconds
        /// of the recording. Found by whoever has the project.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        lines: Vec<Said>,
        #[serde(default)]
        off: bool,
        #[serde(default)]
        another: bool,
        /// The language of one more track: `lines` are then its words.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        lang: Option<String>,
    },
    /// Captions beside each other become one.
    Join {
        ids: Vec<String>,
    },
    /// Captions say what is said again, when it is said.
    ToLine {
        ids: Vec<String>,
    },
    /// Captions stay `len` seconds, or as long as they can before the next one comes.
    Hold {
        ids: Vec<String>,
        len: f64,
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
    /// Sound tracks put in a group, which has a level and a chain of its own over theirs: in the
    /// group `to`, or the one the track `to` is in; else in a new one. `off`: out of theirs.
    Bus {
        ids: Vec<String>,
        #[serde(default)]
        to: Option<String>,
        #[serde(default)]
        off: bool,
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
    /// A song made `length` seconds long, cut where it goes on alike. Found in several ways:
    /// `nth` is which, and `way` is filled in by who has listened to it.
    Song {
        id: String,
        length: f64,
        #[serde(default)]
        nth: usize,
        #[serde(default)]
        way: Option<crate::listen::Fitted>,
    },
    /// Pictures one after the other on the beats of the music: on every one, every second, or
    /// every bar. `beats` is filled in by who has listened to it.
    Beats {
        ids: Vec<String>,
        #[serde(default)]
        every: Every,
        #[serde(default)]
        beats: Vec<f64>,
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

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Every {
    #[default]
    Beat,
    Second,
    Bar,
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
    /// What a sound is, when that is known.
    pub heard: Option<crate::listen::Kind>,
    /// Only the part of it between these seconds, and how fast it plays.
    pub from: Option<f64>,
    pub to: Option<f64>,
    pub speed: Option<f64>,
    /// From the beginning of the video to its end.
    pub whole: bool,
    /// Where it is put, though a sound on the track for your voice comes after the recording:
    /// it was spoken to what plays there.
    pub here: bool,
}

/// A caption as it is made from the words.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Said {
    pub start: f64,
    pub end: f64,
    pub line: [f64; 2],
    /// What is said there.
    pub text: String,
}
