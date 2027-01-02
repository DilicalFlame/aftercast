//! The timeline as it is written in `ai/timeline.json`: its tracks and its clips.

use super::*;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Sequence {
    #[serde(default = "size")]
    pub size: [u32; 2],
    #[serde(default = "fps")]
    pub fps: f64,
    /// What an export is also written as, next to the .mp4: one of [`FORMATS`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub format: Option<String>,
    #[serde(default = "tracks")]
    pub tracks: Vec<Track>,
    #[serde(default)]
    pub clips: Vec<Clip>,
    /// The voice's level (the edit, track A1): 1 as it is.
    #[serde(default = "one", skip_serializing_if = "is_one")]
    pub voice: f64,
    /// Silenced, all of it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub voice_off: bool,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub voice_pan: f64,
    /// What the voice goes through before it is mixed.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub voice_chain: Vec<Step>,
    /// How much of each take of the voice is heard.
    #[serde(default, skip_serializing_if = "is_default")]
    pub voice_mix: edit::VoiceMix,
    /// The voice's `gain` (dB) and `pan` where they change, at seconds of the recording.
    #[serde(default, skip_serializing_if = "Points::is_empty")]
    pub voice_keys: Points,
    /// Where the voice has no sound at all, the room is heard.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub room: bool,
    /// The mix as a whole.
    #[serde(default, skip_serializing_if = "is_default")]
    pub whole: Whole,
    /// Whether what is lifted or taken out is so of what you said too.
    #[serde(default = "yes", skip_serializing_if = "is_yes")]
    pub voice_aim: bool,
    /// Seconds the video goes on after the recording ends: silence and black, but for
    /// what the tracks put there. Clips there are at seconds past the recording's length.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub tail: f64,
    /// The recording's picture closer at every other cut.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub punch: Option<Punch>,
    /// The stretch between in and out.
    #[serde(default, skip_serializing_if = "is_default")]
    pub marks: Marks,
    /// Notes for whoever edits: nothing of them is in an export.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub markers: Vec<Marker>,
    /// The marks made while live and while listening are among the markers.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub marked: bool,
    /// What plays of the recording, for a video with a timeline of its own (see [`films`]); the
    /// project's are in `.trash/cuts.json`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cut: Option<edit::Cuts>,
    /// What a newer Aftercast wrote here and this one does not know: kept as it is.
    #[serde(flatten)]
    pub extra: serde_json::Map<String, serde_json::Value>,
}

impl Default for Sequence {
    fn default() -> Self {
        Self {
            size: size(),
            fps: fps(),
            format: None,
            tracks: tracks(),
            clips: Vec::new(),
            voice: 1.0,
            voice_off: false,
            voice_pan: 0.0,
            voice_chain: Vec::new(),
            voice_mix: edit::VoiceMix::default(),
            voice_keys: Points::default(),
            room: false,
            whole: Whole::default(),
            voice_aim: true,
            tail: 0.0,
            punch: None,
            marks: Marks::default(),
            markers: Vec::new(),
            marked: false,
            cut: None,
            extra: Default::default(),
        }
    }
}

impl Sequence {
    /// Whether the voice and the mix are left as they were recorded.
    pub fn untouched(&self) -> bool {
        self.voice == 1.0
            && !self.voice_off
            && self.voice_pan == 0.0
            && self.voice_chain.is_empty()
            && self.voice_keys.is_empty()
            && !self.room
            && self.whole == Whole::default()
    }
}

/// What all sounds go through together.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Whole {
    #[serde(default = "one", skip_serializing_if = "is_one")]
    pub gain: f64,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub chain: Vec<Step>,
    #[serde(default, skip_serializing_if = "Points::is_empty")]
    pub keys: Points,
}

impl Default for Whole {
    fn default() -> Self {
        Self {
            gain: 1.0,
            chain: Vec::new(),
            keys: Points::default(),
        }
    }
}

/// In and out, in seconds of the recording; either may be missing.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct Marks {
    #[serde(default, rename = "in", skip_serializing_if = "Option::is_none")]
    pub from: Option<f64>,
    #[serde(default, rename = "out", skip_serializing_if = "Option::is_none")]
    pub to: Option<f64>,
}

/// The colours a marker has.
pub const COLOURS: [&str; 4] = ["yellow", "blue", "green", "pink"];

/// A note at a moment.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Marker {
    pub id: String,
    /// Seconds of the recording; of the clip's source, for one on a clip.
    pub at: f64,
    /// How long it goes on; 0: one moment.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub len: f64,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub words: String,
    /// One of [`COLOURS`]; none: the first.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub colour: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub clip: Option<String>,
}

impl Sequence {
    /// It without what is only for whoever edits, marks and markers, and without captions,
    /// which are burned in over what is made of it.
    pub fn plain(&self) -> Self {
        let words =
            |id: &str| (self.tracks.iter()).any(|t| t.id == id && t.kind == TrackKind::Words);
        let clips = self.clips.iter().filter(|c| !words(&c.track));
        let tracks = self.tracks.iter().filter(|t| t.kind != TrackKind::Words);
        Self {
            clips: clips.cloned().collect(),
            tracks: tracks.cloned().collect(),
            marks: Marks::default(),
            markers: Vec::new(),
            marked: false,
            ..self.clone()
        }
    }
}

/// The plan with the seconds added after the recording's end ([`Sequence::tail`]).
pub fn with_tail(mut plan: Vec<Seg>, recorded: f64, tail: f64) -> Vec<Seg> {
    if tail > 0.0 {
        plan.push(Seg {
            start: recorded,
            end: recorded + tail,
            speed: 1.0,
        });
    }
    plan
}

pub(super) fn size() -> [u32; 2] {
    [1920, 1080]
}

pub(super) fn fps() -> f64 {
    30.0
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Track {
    pub id: String,
    pub kind: TrackKind,
    pub name: String,
    /// Hidden (a video track) or muted (an audio one): left out of the render.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub off: bool,
    /// Its clips cannot be moved in the editor.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub lock: bool,
    /// Whether what is put in, lifted or taken out is on this track; none: as [`Track::aimed`]
    /// has it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub aim: Option<bool>,
    /// It stays where it is when what is on other tracks is pushed or closes up.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub free: bool,
    /// A sound track's level, over each clip's own: 1 as it is.
    #[serde(default = "one", skip_serializing_if = "is_one")]
    pub gain: f64,
    /// Its place between the speakers, as a clip's.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub pan: f64,
    /// What all of it goes through before it is mixed.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub chain: Vec<Step>,
    /// The group it goes through on its way out, a track of the kind `bus`. None: to the whole.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to: Option<String>,
    /// Its `gain` (dB) and `pan` where they change, at seconds of the recording.
    #[serde(default, skip_serializing_if = "Points::is_empty")]
    pub keys: Points,
    /// What a newer Aftercast wrote here and this one does not know: kept as it is.
    #[serde(flatten)]
    pub extra: serde_json::Map<String, serde_json::Value>,
}

impl Track {
    pub fn new(id: &str, kind: TrackKind, name: &str) -> Self {
        Self {
            id: id.into(),
            kind,
            name: name.into(),
            off: false,
            lock: false,
            aim: None,
            free: false,
            gain: 1.0,
            pan: 0.0,
            chain: Vec::new(),
            to: None,
            keys: Points::default(),
            extra: Default::default(),
        }
    }
}

impl Sequence {
    /// The captions that are clips, in order; none without a track for them. Of several tracks
    /// it is the first that is on.
    pub fn captions(&self) -> Option<Vec<crate::subs::Own>> {
        let tracks = self.tracks.iter().filter(|t| t.kind == TrackKind::Words);
        let mut tracks = tracks.peekable();
        tracks.peek()?;
        let on = tracks.find(|t| !t.off);
        let on = self
            .clips
            .iter()
            .filter(|c| on.is_some_and(|t| t.id == c.track));
        let mut all: Vec<_> = on
            .map(|c| crate::subs::Own {
                id: c.id.clone(),
                start: c.start,
                end: c.end,
                line: c.line,
                text: c.text.clone(),
            })
            .collect();
        all.sort_by(|a, b| a.start.total_cmp(&b.start));
        Some(all)
    }
}

impl Track {
    /// Music plays on under what is lifted and taken out, until its light is put on.
    pub fn aimed(&self) -> bool {
        // Captions go with the words, whatever is done beside them.
        !self.lock && self.kind != TrackKind::Words && self.aim.unwrap_or(self.id != "a3")
    }
}

/// The shape two sounds cross in, as `afade` names it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Cross {
    /// As loud all the way through, for two sounds that are not the same.
    #[default]
    Even,
    Straight,
    /// Slow to begin and to end.
    Soft,
    /// Most of it at once.
    Quick,
    /// Both in full.
    None,
}

impl Cross {
    pub(super) fn curve(self) -> Option<&'static str> {
        Some(match self {
            Cross::Even => "qsin",
            Cross::Straight => "tri",
            Cross::Soft => "hsin",
            Cross::Quick => "cbr",
            Cross::None => return None,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TrackKind {
    Video,
    Audio,
    /// Captions: each clip has its words, or without them those that are said there.
    Words,
    /// Nothing lies on it: the sound tracks that name it with [`Track::to`] go through it.
    Bus,
}

/// The track whose sound is voice: it goes into the transcript.
pub const VOICEOVER: &str = "a1";

/// The tracks a new timeline has. The voice is the edit itself, under all of them.
pub(super) fn tracks() -> Vec<Track> {
    let t = Track::new;
    vec![
        t("v2", TrackKind::Video, "Overlays"),
        t("v1", TrackKind::Video, "Scenes"),
        t(VOICEOVER, TrackKind::Audio, "Voice +"),
        t("a2", TrackKind::Audio, "Effects"),
        t("a3", TrackKind::Audio, "Music"),
    ]
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Fit {
    /// Fills the frame, cropped to its shape.
    #[default]
    Cover,
    /// Whole, on a blurred copy of itself.
    Contain,
}

/// How the view moves over a picture while it is on screen.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Move {
    #[default]
    None,
    In,
    Out,
    Left,
    Right,
    Up,
    Down,
}

pub(super) fn is_default<T: Default + PartialEq>(v: &T) -> bool {
    *v == T::default()
}

pub(super) fn one() -> f64 {
    1.0
}

pub(super) fn is_one(v: &f64) -> bool {
    *v == 1.0
}

pub(super) fn yes() -> bool {
    true
}

pub(super) fn is_yes(v: &bool) -> bool {
    *v
}

pub(crate) fn is_zero(v: &f64) -> bool {
    *v == 0.0
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Clip {
    pub id: String,
    pub track: String,
    /// Where it begins and ends, in seconds of the recording.
    pub start: f64,
    pub end: f64,
    /// An asset of the library, by id.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub asset: Option<i64>,
    /// Or a file: relative to the project's folder, or a whole path.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
    /// Seconds into its source where it starts.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub from: f64,
    #[serde(default, skip_serializing_if = "is_default")]
    pub fit: Fit,
    #[serde(default, rename = "move", skip_serializing_if = "is_default")]
    pub motion: Move,
    /// How it comes in from what is before it on its track: a transition's name, and a
    /// length after a space (`whip-left 0.4`). None: a cut.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub into: Option<String>,
    /// How it goes out into what follows, when what follows is no clip.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub out: Option<String>,
    /// A sound's level (1 as it is).
    #[serde(default = "one", skip_serializing_if = "is_one")]
    pub gain: f64,
    /// A sound's place between the speakers: -1 left, 0 the middle, 1 right.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub pan: f64,
    /// What a sound goes through before it is mixed.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub chain: Vec<Step>,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub fade_in: f64,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub fade_out: f64,
    /// An overlay's place: x, y, width, height as fractions of the frame (height 0 keeps
    /// its own shape). None: the whole frame.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub place: Option<[f64; 4]>,
    #[serde(default = "one", skip_serializing_if = "is_one")]
    pub opacity: f64,
    /// Turned about its middle, in degrees clockwise.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub rotate: f64,
    /// Tilted in space, in degrees: how far the top goes back, and the right side.
    #[serde(default, skip_serializing_if = "is_default")]
    pub tilt: [f64; 2],
    /// Its filters.
    #[serde(default, skip_serializing_if = "is_default")]
    pub grade: Grade,
    /// The part of its source that shows: x, y, width, height as fractions of it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub crop: Option<[f64; 4]>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub flip_x: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub flip_y: bool,
    /// How an overlay comes on and goes off: one of [`ANIMATIONS`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub anim_in: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub anim_out: Option<String>,
    /// What the clip played before it was turned backwards: `file` is that, reversed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unreversed: Option<serde_json::Value>,
    /// Clips of one group are picked and moved together in the editor.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group: Option<String>,
    /// How fast it plays: 1 as it was made, 2 in half the time.
    #[serde(default = "one", skip_serializing_if = "is_one")]
    pub speed: f64,
    /// Its voice gets higher and lower with the speed, as on a tape; else it keeps its pitch.
    #[serde(default, skip_serializing_if = "is_default")]
    pub tape: bool,
    /// How many half tones its sound is higher.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub pitch: f64,
    /// The other half of a piece of footage has the same: its picture and its sound, which are
    /// moved and trimmed as one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub link: Option<String>,
    /// How a sound comes in over the one it overlaps on its track.
    #[serde(default, skip_serializing_if = "is_default")]
    pub cross: Cross,
    /// Played again from the start when it runs out (music under a long stretch).
    #[serde(default, rename = "loop", skip_serializing_if = "std::ops::Not::not")]
    pub repeat: bool,
    /// Quieter while the voice speaks.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub duck: bool,
    /// How it does.
    #[serde(default, skip_serializing_if = "is_default")]
    pub ducking: Ducking,
    /// A title: words drawn on the frame, in place of an asset or a file.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub text: String,
    /// A caption: the stretch of the recording whose words it says while it has no text of its
    /// own. It stays where they are when the caption is moved.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub line: Option<[f64; 2]>,
    /// What kind of sound it is, where somebody said so or it was heard clearly. A voice has the
    /// music go down as the recording's own does.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sound: Option<crate::listen::Kind>,
    /// What changes while it is there, at seconds into it (of the edit): `x`, `y` and
    /// `opacity` of an overlay, `gain` (in dB, in place of the clip's own) and `pan` of a sound.
    #[serde(default, skip_serializing_if = "Points::is_empty")]
    pub keys: Points,
    /// How the editor drew the picture of a text, a shape or an overlay (its `file`), for
    /// drawing it again. Only the page reads it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub style: Option<serde_json::Value>,
    /// The storyboard's scene it was made for.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scene: Option<u32>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub label: String,
    /// What a newer Aftercast wrote here and this one does not know: kept as it is.
    #[serde(flatten)]
    pub extra: serde_json::Map<String, serde_json::Value>,
}

/// A picture's filters, as CSS has them (the page draws them that way): 1 leaves
/// brightness, contrast and saturation as they are; blur is in pixels of a frame 1920 wide.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Grade {
    pub brightness: f64,
    pub contrast: f64,
    pub saturation: f64,
    pub blur: f64,
}

impl Default for Grade {
    fn default() -> Self {
        Self {
            brightness: 1.0,
            contrast: 1.0,
            saturation: 1.0,
            blur: 0.0,
        }
    }
}

impl Grade {
    /// Its filters for a frame `w` wide, each led by a comma; nothing when nothing is changed.
    pub(crate) fn filters(&self, w: u32) -> String {
        let mut f = String::new();
        let (b, c) = (self.brightness.max(0.0), self.contrast.max(0.0));
        if !is_one(&b) || !is_one(&c) {
            let v = format!("clip((clip(val*{b:.3},0,255)-128)*{c:.3}+128,0,255)");
            let _ = write!(
                f,
                ",format=rgba,lutrgb=r='{v}':g='{v}':b='{v}',format=yuva420p"
            );
        }
        if !is_one(&self.saturation) {
            let _ = write!(f, ",hue=s={:.3}", self.saturation.clamp(0.0, 10.0));
        }
        if self.blur > 0.0 {
            let _ = write!(f, ",gblur=sigma={:.2}", self.blur * f64::from(w) / 1920.0);
        }
        f
    }
}

/// The animations an overlay may come on or go off with. Lite ones: what needs more is
/// made in Motion.
pub const ANIMATIONS: [&str; 7] = [
    "fade",
    "slide-up",
    "slide-down",
    "slide-left",
    "slide-right",
    "zoom",
    "pop",
];

pub(super) const ANIM_S: f64 = 0.45;

/// The crop and the flips, on the source before anything else; each led by a comma.
pub(super) fn cut_and_flip(c: &Clip) -> String {
    let mut f = String::new();
    if let Some([x, y, w, h]) = c.crop {
        let (w, h) = (w.clamp(0.01, 1.0), h.clamp(0.01, 1.0));
        let (x, y) = (x.clamp(0.0, 1.0 - w), y.clamp(0.0, 1.0 - h));
        let _ = write!(f, ",crop=iw*{w:.4}:ih*{h:.4}:iw*{x:.4}:ih*{y:.4}");
    }
    if c.flip_x {
        f.push_str(",hflip");
    }
    if c.flip_y {
        f.push_str(",vflip");
    }
    f
}

/// What a clip's animations add to an overlay on the chunk's clock (it comes on at `a` and
/// goes at `b`): to its place across and down (in pixels of a `w` by `h` frame), and the
/// zoom of its picture over its own clock, if any.
pub(super) fn animated(
    c: &Clip,
    (a, b): (f64, f64),
    (w, h): (f64, f64),
) -> (String, String, Option<String>) {
    let (mut x, mut y, mut zoom) = (String::new(), String::new(), Vec::new());
    let d = ANIM_S.min((b - a) / 2.0).max(0.05);
    for (name, out) in [(&c.anim_in, false), (&c.anim_out, true)] {
        let Some(name) = name.as_deref() else {
            continue;
        };
        // How far from in place: 1 at the outer end, 0 once there, slowing as it arrives.
        let from = |t: &str, at: f64| {
            if out {
                format!("pow(clip(({t}-{:.4})/{d:.4},0,1),2)", at - d)
            } else {
                format!("pow(1-clip(({t}-{at:.4})/{d:.4},0,1),2)")
            }
        };
        let away = from("t", if out { b } else { a });
        let (dx, dy) = match name {
            "slide-up" => (0.0, 0.18 * h),
            "slide-down" => (0.0, -0.18 * h),
            "slide-left" => (0.18 * w, 0.0),
            "slide-right" => (-0.18 * w, 0.0),
            _ => (0.0, 0.0),
        };
        // It leaves the way it was going.
        let way = if out { -1.0 } else { 1.0 };
        if dx != 0.0 {
            let _ = write!(x, "+({:.1})*{away}", dx * way);
        }
        if dy != 0.0 {
            let _ = write!(y, "+({:.1})*{away}", dy * way);
        }
        let own = from("t", if out { b - a } else { 0.0 });
        match name {
            "zoom" => zoom.push(format!("(1-0.4*{own})")),
            // Past its size and back.
            "pop" => zoom.push(format!("(1-0.8*{own}+0.6*{own}*(1-{own}))")),
            _ => {}
        }
    }
    let zoom = (!zoom.is_empty()).then(|| zoom.join("*"));
    (x, y, zoom)
}

/// `rotate` turns about the middle, the picture's corners kept and nothing round them.
pub(super) fn turned(deg: f64) -> String {
    if deg == 0.0 {
        return String::new();
    }
    let a = deg.to_radians();
    format!(",format=yuva420p,rotate={a:.5}:ow=rotw({a:.5}):oh=roth({a:.5}):c=black@0")
}

/// A `w` by `h` picture tilted in space, about its middle: `ax` degrees about its level
/// axis, `ay` about its upright one, seen from 1.6 times its longer side away, as the
/// preview's CSS `perspective` has it. It comes out as large as it then looks.
pub(super) fn tilted([ax, ay]: [f64; 2], (w, h): (u32, u32)) -> String {
    if ax == 0.0 && ay == 0.0 {
        return String::new();
    }
    let (a, b) = (
        ax.clamp(-60.0, 60.0).to_radians(),
        ay.clamp(-60.0, 60.0).to_radians(),
    );
    let (w, h) = (f64::from(w), f64::from(h));
    let d = 1.6 * w.max(h);
    // Flat (x, y, 1) from the middle, to (u q, v q, q) on the screen.
    let m = [
        [d * b.cos(), 0.0, 0.0],
        [d * a.sin() * b.sin(), d * a.cos(), 0.0],
        [a.cos() * b.sin(), -a.sin(), d],
    ];
    let through = |m: &[[f64; 3]; 3], x: f64, y: f64| {
        let row = |r: [f64; 3]| r[0] * x + r[1] * y + r[2];
        (row(m[0]) / row(m[2]), row(m[1]) / row(m[2]))
    };
    let corners =
        |w: f64, h: f64| [(-w, -h), (w, -h), (-w, h), (w, h)].map(|(x, y)| (x / 2.0, y / 2.0));
    let reach = corners(w, h)
        .map(|(x, y)| through(&m, x, y))
        .iter()
        .fold((0.0_f64, 0.0_f64), |r, p| {
            (r.0.max(p.0.abs()), r.1.max(p.1.abs()))
        });
    let even = |v: f64| (v.ceil() as u32).div_ceil(2) * 2;
    let (ow, oh) = (even(2.0 * reach.0), even(2.0 * reach.1));
    // The canvas it is read from: the picture with nothing round it, at least as large
    // as what comes out.
    let (pw, ph) = (ow.max(w as u32) + 4, oh.max(h as u32) + 4);
    // The adjugate: the inverse to a factor, which does not matter here.
    let minor = |r: usize, c: usize| {
        m[(r + 1) % 3][(c + 1) % 3] * m[(r + 2) % 3][(c + 2) % 3]
            - m[(r + 1) % 3][(c + 2) % 3] * m[(r + 2) % 3][(c + 1) % 3]
    };
    let inverse = [0, 1, 2].map(|r| [0, 1, 2].map(|c| minor(c, r)));
    // Which points of that canvas are seen at the corners of what comes out.
    let from: Vec<String> = corners(f64::from(pw), f64::from(ph))
        .iter()
        .enumerate()
        .map(|(i, &(x, y))| {
            let (u, v) = through(&inverse, x, y);
            format!(
                "x{i}={:.2}:y{i}={:.2}",
                u + f64::from(pw) / 2.0,
                v + f64::from(ph) / 2.0
            )
        })
        .collect();
    format!(
        ",format=yuva420p,pad={pw}:{ph}:(ow-iw)/2:(oh-ih)/2:color=black@0,perspective={}:interpolation=linear,crop={ow}:{oh}",
        from.join(":")
    )
}

/// What is done to a clip's picture, at its box's size, for a still of it in a frame `w`
/// wide: crop, flips, filters, opacity, tilt and turn. `bh` 0: the picture's own height.
pub fn still(c: &Clip, w: u32, (bw, bh): (u32, u32)) -> String {
    let bh = if (c.rotate != 0.0 || c.tilt != [0.0; 2]) && bh == 0 {
        bw
    } else {
        bh
    };
    let size = if bh > 0 {
        format!("scale={bw}:{bh}:force_original_aspect_ratio=increase,crop={bw}:{bh}")
    } else {
        format!("scale={bw}:-2")
    };
    let mut f = format!("format=rgba{},{size},format=yuva420p", cut_and_flip(c));
    f.push_str(&c.grade.filters(w));
    if c.opacity < 1.0 {
        let _ = write!(f, ",colorchannelmixer=aa={:.3}", c.opacity.max(0.0));
    }
    f.push_str(&tilted(c.tilt, (bw, bh)));
    f.push_str(&turned(c.rotate));
    f
}

/// A side of a box, a fraction of the frame's, in even pixels.
pub(super) fn even(part: f64, of: u32) -> u32 {
    ((part * f64::from(of) / 2.0).round() as u32).max(1) * 2
}

impl Clip {
    /// Gives a title or a caption other words. What the page drew of them is the old ones:
    /// `style.old` has it drawn again.
    pub fn write(&mut self, text: &str) {
        let first = |t: &str| t.lines().next().unwrap_or_default().to_owned();
        if self.label == first(&self.text) {
            self.label = first(text).chars().take(80).collect();
        }
        text.clone_into(&mut self.text);
        if let Some(style) = self.style.as_mut().and_then(|s| s.as_object_mut()) {
            style.insert("old".into(), true.into());
        }
    }

    /// Its speed, within what is played.
    pub fn rate(&self) -> f64 {
        self.speed.clamp(0.1, 10.0)
    }

    /// The second of its source that is played `t` seconds after it comes on: the one place
    /// where time on the timeline becomes time in the file.
    pub fn source_at(&self, t: f64) -> f64 {
        self.from + t * self.rate()
    }

    /// The same the other way: how long after it comes on a second of its source is played.
    pub fn shown_at(&self, second: f64) -> f64 {
        (second - self.from) / self.rate()
    }

    pub fn new(id: impl Into<String>, track: impl Into<String>, start: f64, end: f64) -> Self {
        Self {
            id: id.into(),
            track: track.into(),
            start,
            end,
            asset: None,
            file: None,
            from: 0.0,
            fit: Fit::Cover,
            motion: Move::None,
            into: None,
            out: None,
            gain: 1.0,
            pan: 0.0,
            chain: Vec::new(),
            fade_in: 0.0,
            fade_out: 0.0,
            place: None,
            opacity: 1.0,
            rotate: 0.0,
            tilt: [0.0; 2],
            grade: Grade::default(),
            crop: None,
            flip_x: false,
            flip_y: false,
            anim_in: None,
            anim_out: None,
            unreversed: None,
            group: None,
            speed: 1.0,
            tape: false,
            pitch: 0.0,
            link: None,
            cross: Cross::default(),
            repeat: false,
            duck: false,
            text: String::new(),
            keys: Points::default(),
            ducking: Ducking::default(),
            sound: None,
            line: None,
            style: None,
            scene: None,
            label: String::new(),
            extra: Default::default(),
        }
    }
}
