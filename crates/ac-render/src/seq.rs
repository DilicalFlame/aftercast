//! The timeline: pictures, overlays and sounds laid over the edit on tracks
//! (`ai/timeline.json`), and its render. A clip's times are seconds of the recording, so it
//! stays with the words it was put on when the edit around it changes; it is drawn and
//! rendered at the edit's own times.
//!
//! The first video track holds the scenes: one after another, joined by transitions that
//! carry movement from one into the next (a whip, a push, a zoom through). Where it holds
//! nothing the recording's own picture shows, or black for a voice alone. Every other video
//! track is laid over it (titles, pictures in a box), and the audio tracks are mixed under
//! the voice, music ducking under it.

use std::ffi::OsString;
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use ac_core::config::Encoder;
use ac_post::{Ctx, tool};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::edit::{self, Seg};

pub const FILE: &str = "ai/timeline.json";
/// The low resolution render to watch while editing.
pub const PREVIEW: &str = "derived/seq/preview.mp4";
/// How far a moving picture zooms over its time on screen.
const ZOOM: f64 = 0.12;
/// The longest piece of the video made as one file, in seconds.
const PART_S: f64 = 10.0;
/// How many of those files are encoded at once.
// ponytail: fixed; with three videos encoding too this stays under a GeForce's sessions.
const SCENES_AT_ONCE: usize = 4;
const ONE_FORMAT: &str = "scale=out_range=tv:out_color_matrix=bt709,format=yuv420p,setparams=range=tv:color_primaries=bt709:color_trc=bt709:colorspace=bt709";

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
    /// Seconds the video goes on after the recording ends: silence and black, but for
    /// what the tracks put there. Clips there are at seconds past the recording's length.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub tail: f64,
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
            tail: 0.0,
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

fn size() -> [u32; 2] {
    [1920, 1080]
}

fn fps() -> f64 {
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
    /// A sound track's level, over each clip's own: 1 as it is.
    #[serde(default = "one", skip_serializing_if = "is_one")]
    pub gain: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TrackKind {
    Video,
    Audio,
}

/// The track whose sound is voice: it goes into the transcript.
pub const VOICEOVER: &str = "a1";

/// The tracks a new timeline has. The voice is the edit itself, under all of them.
fn tracks() -> Vec<Track> {
    let t = |id: &str, kind, name: &str| Track {
        id: id.into(),
        kind,
        name: name.into(),
        off: false,
        lock: false,
        gain: 1.0,
    };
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

fn is_default<T: Default + PartialEq>(v: &T) -> bool {
    *v == T::default()
}

fn one() -> f64 {
    1.0
}

fn is_one(v: &f64) -> bool {
    *v == 1.0
}

fn is_zero(v: &f64) -> bool {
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
    /// Played again from the start when it runs out (music under a long stretch).
    #[serde(default, rename = "loop", skip_serializing_if = "std::ops::Not::not")]
    pub repeat: bool,
    /// Quieter while the voice speaks.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub duck: bool,
    /// A title: words drawn on the frame, in place of an asset or a file.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub text: String,
    /// An overlay's keyframes: where it is and how opaque, at seconds into it (of the
    /// edit), changing evenly from one to the next. Its size stays the place's.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub keys: Vec<Key>,
    /// How the editor drew the picture of a text, a shape or an overlay (its `file`), for
    /// drawing it again. Only the page reads it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub style: Option<serde_json::Value>,
    /// The storyboard's scene it was made for.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scene: Option<u32>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub label: String,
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
    fn filters(&self, w: u32) -> String {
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
const ANIM_S: f64 = 0.45;

/// The crop and the flips, on the source before anything else; each led by a comma.
fn cut_and_flip(c: &Clip) -> String {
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
fn animated(c: &Clip, (a, b): (f64, f64), (w, h): (f64, f64)) -> (String, String, Option<String>) {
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
fn turned(deg: f64) -> String {
    if deg == 0.0 {
        return String::new();
    }
    let a = deg.to_radians();
    format!(",format=yuva420p,rotate={a:.5}:ow=rotw({a:.5}):oh=roth({a:.5}):c=black@0")
}

/// A `w` by `h` picture tilted in space, about its middle: `ax` degrees about its level
/// axis, `ay` about its upright one, seen from 1.6 times its longer side away, as the
/// preview's CSS `perspective` has it. It comes out as large as it then looks.
fn tilted([ax, ay]: [f64; 2], (w, h): (u32, u32)) -> String {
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
fn even(part: f64, of: u32) -> u32 {
    ((part * f64::from(of) / 2.0).round() as u32).max(1) * 2
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Key {
    /// Seconds into the clip, as the edit plays it.
    pub at: f64,
    pub x: f64,
    pub y: f64,
    #[serde(default = "one", skip_serializing_if = "is_one")]
    pub opacity: f64,
}

/// An ffmpeg expression of `var` through `points` (time, value), even between them and
/// held before the first and after the last.
fn eased(points: &[(f64, f64)], var: &str) -> String {
    let Some(&(_, last)) = points.last() else {
        return "0".into();
    };
    let mut e = format!("{last:.4}");
    for w in points.windows(2).rev() {
        let ((t0, v0), (t1, v1)) = (w[0], w[1]);
        let dt = (t1 - t0).max(0.001);
        e = format!(
            "if(lt({var},{t1:.4}),{v0:.4}+({:.4})*({var}-{t0:.4})/{dt:.4},{e})",
            v1 - v0
        );
    }
    format!("if(lt({var},{:.4}),{:.4},{e})", points[0].0, points[0].1)
}

impl Clip {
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
            repeat: false,
            duck: false,
            text: String::new(),
            keys: Vec::new(),
            style: None,
            scene: None,
            label: String::new(),
        }
    }
}

/// A transition as ffmpeg's xfade names it, and its usual length.
pub fn transition(name: &str) -> Option<(&'static str, f64)> {
    let mut parts = name.split_whitespace();
    let kind = parts.next()?;
    let len: Option<f64> = parts.next().and_then(|l| l.parse().ok());
    let (x, d) = match kind {
        "cut" | "match" => return None,
        // A whip: a fast push, blurred along its way while it moves (see `whip_blur`).
        "whip-left" => ("whipleft", 0.3),
        "whip-right" => ("whipright", 0.3),
        "whip-up" => ("whipup", 0.3),
        "whip-down" => ("whipdown", 0.3),
        "push-left" => ("slideleft", 0.6),
        "push-right" => ("slideright", 0.6),
        "push-up" => ("slideup", 0.6),
        "push-down" => ("slidedown", 0.6),
        "cover-left" => ("coverleft", 0.6),
        "cover-right" => ("coverright", 0.6),
        "reveal-left" => ("revealleft", 0.6),
        "reveal-right" => ("revealright", 0.6),
        "wipe-left" => ("wipeleft", 0.5),
        "wipe-right" => ("wiperight", 0.5),
        "zoom" => ("zoomin", 0.5),
        "flash" => ("fadewhite", 0.4),
        "dip" => ("fadeblack", 0.6),
        "iris" => ("circleopen", 0.6),
        "blur" => ("hblur", 0.5),
        "slice" => ("hlslice", 0.5),
        "dissolve" => ("fade", 0.6),
        _ => return None,
    };
    Some((x, len.unwrap_or(d).clamp(0.05, 3.0)))
}

/// A whip is xfade's slide, with the picture smeared along the way it moves while it does.
fn whip_blur(x: &str, d: f64) -> Option<(String, String)> {
    let dir = x.strip_prefix("whip")?;
    let blur = if matches!(dir, "left" | "right") {
        "sizeX=40:sizeY=1"
    } else {
        "sizeX=1:sizeY=40"
    };
    Some((
        format!("slide{dir}"),
        format!(",avgblur={blur}:enable='lt(t,{d:.4})'"),
    ))
}

/// The names [`transition`] knows, for whoever picks one.
pub const TRANSITIONS: &[&str] = &[
    "cut",
    "match",
    "whip-left",
    "whip-right",
    "whip-up",
    "whip-down",
    "push-left",
    "push-right",
    "push-up",
    "push-down",
    "cover-left",
    "cover-right",
    "reveal-left",
    "reveal-right",
    "wipe-left",
    "wipe-right",
    "zoom",
    "flash",
    "dip",
    "iris",
    "blur",
    "slice",
    "dissolve",
];

pub fn load(dir: &Path) -> Result<Sequence> {
    let path = dir.join(FILE);
    let Ok(text) = fs::read_to_string(&path) else {
        return Ok(Sequence::default());
    };
    let mut seq: Sequence =
        serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?;
    // A timeline from before there was a voiceover track.
    if !seq.tracks.iter().any(|t| t.id == VOICEOVER) {
        let at = seq.tracks.iter().position(|t| t.kind == TrackKind::Audio);
        let track = tracks().into_iter().find(|t| t.id == VOICEOVER);
        seq.tracks.splice(
            at.unwrap_or(seq.tracks.len())..at.unwrap_or(seq.tracks.len()),
            track,
        );
    }
    Ok(seq)
}

pub fn save(dir: &Path, seq: &Sequence) -> Result<()> {
    let path = dir.join(FILE);
    ac_post::write_json(&path, seq)
}

type Result<T> = std::result::Result<T, String>;

/// What a clip plays, found by whoever knows the library.
#[derive(Debug, Clone, PartialEq)]
pub struct Media {
    pub path: PathBuf,
    /// Seconds into the file where the clip's source begins (an asset that is a scene of
    /// a longer film).
    pub from: f64,
    pub kind: MediaKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MediaKind {
    Image,
    Gif,
    Video,
    Audio,
}

/// A second of the recording as a second of the edit; a cut-out second goes to where the
/// edit goes on after it.
pub fn edit_at(plan: &[Seg], t: f64) -> f64 {
    let mut at = 0.0;
    for s in plan {
        if t < s.start {
            return at;
        }
        if t < s.end {
            return at + (t - s.start) / s.speed;
        }
        at += (s.end - s.start) / s.speed;
    }
    at
}

/// What fills a stretch of the scenes track.
#[derive(Debug, Clone, PartialEq)]
enum What {
    /// The recording's picture, or black.
    Gap,
    Clip(usize),
}

/// A stretch of the scenes track, in seconds of the edit.
#[derive(Debug, Clone, PartialEq)]
struct Shot {
    from: f64,
    to: f64,
    what: What,
    /// The transition into it from the shot before, and its length.
    into: Option<(&'static str, f64)>,
}

/// The scenes track laid out over the edit: shots end to end from 0 to `length`, a clip
/// that overlaps the one before starting where that one ends.
/// A track's clips with the lane each lies in: one that overlaps others goes in the first
/// lane free of them, in the order they are listed, and a higher lane lies in front. The
/// editor works them out the same way (`lanes` in `seq.svelte.js`).
fn lanes(seq: &Sequence, track: &str, plan: &[Seg], length: f64) -> Vec<(usize, usize)> {
    let mut taken: Vec<Vec<(f64, f64)>> = Vec::new();
    let mut out = Vec::new();
    for (i, c) in seq
        .clips
        .iter()
        .enumerate()
        .filter(|(_, c)| c.track == track)
    {
        let (a, b) = (edit_at(plan, c.start), edit_at(plan, c.end).min(length));
        let free = |l: &Vec<(f64, f64)>| l.iter().all(|&(x, y)| b <= x + 0.01 || a >= y - 0.01);
        let lane = taken.iter().position(free).unwrap_or_else(|| {
            taken.push(Vec::new());
            taken.len() - 1
        });
        taken[lane].push((a, b));
        out.push((i, lane));
    }
    out
}

fn shots(seq: &Sequence, track: &str, plan: &[Seg], length: f64) -> Vec<Shot> {
    let frame = 1.0 / seq.fps;
    // Only the lowest lane: what lies in front of it is laid over like an overlay.
    let mut placed: Vec<(f64, f64, usize)> = lanes(seq, track, plan, length)
        .into_iter()
        .filter(|&(_, lane)| lane == 0)
        .map(|(i, _)| (i, &seq.clips[i]))
        .map(|(i, c)| (edit_at(plan, c.start), edit_at(plan, c.end).min(length), i))
        .filter(|(a, b, _)| b - a >= frame)
        .collect();
    placed.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut out: Vec<Shot> = Vec::new();
    let mut at = 0.0;
    for (a, b, i) in placed {
        let a = a.max(at);
        if b - a < frame {
            continue;
        }
        if a - at >= frame {
            out.push(Shot {
                from: at,
                to: a,
                what: What::Gap,
                into: None,
            });
        } else if let Some(last) = out.last_mut() {
            last.to = a; // a sliver too short to show goes to the shot before
        }
        out.push(Shot {
            from: if out.is_empty() { 0.0 } else { a },
            to: b,
            what: What::Clip(i),
            into: None,
        });
        at = b;
    }
    if length - at >= frame || out.is_empty() {
        out.push(Shot {
            from: at,
            to: length,
            what: What::Gap,
            into: None,
        });
    } else if let Some(last) = out.last_mut() {
        last.to = length;
    }
    // The way into each shot: its own `into`, or into a gap the `out` of the clip before.
    for k in 1..out.len() {
        let named = match (&out[k].what, &out[k - 1].what) {
            (What::Clip(i), _) => seq.clips[*i].into.as_deref(),
            (What::Gap, What::Clip(i)) => seq.clips[*i].out.as_deref(),
            _ => None,
        };
        let room = (out[k].to - out[k].from) * 0.9;
        out[k].into = named
            .and_then(transition)
            .map(|(x, d)| (x, d.min(room)))
            .filter(|(_, d)| *d >= 2.0 * frame);
    }
    out
}

/// A path as a filter reads it inside quotes: `/` for `\`, the drive's colon escaped.
fn quoted(p: &Path) -> String {
    let s = p.to_string_lossy().replace('\\', "/").replace(':', "\\:");
    format!("'{}'", s.replace('\'', "'\\\\''"))
}

/// The view's zoom and its place over a picture `w0` seconds into a time on screen of
/// `span` seconds, as zoompan's expressions.
fn moving(m: Move, w0: f64, span: f64, fps: f64, w: u32, h: u32) -> String {
    let p = format!("min(1,max(0,(in/{fps}+{w0:.4})/{span:.4}))");
    let mid = ("iw/2-(iw/zoom/2)".to_owned(), "ih/2-(ih/zoom/2)".to_owned());
    let (z, (x, y)) = match m {
        Move::None => return String::new(),
        Move::In => (format!("1+{ZOOM}*{p}"), mid),
        Move::Out => (format!("1+{ZOOM}*(1-{p})"), mid),
        Move::Left => (
            format!("{}", 1.0 + ZOOM),
            (format!("(iw-iw/zoom)*(1-{p})"), mid.1),
        ),
        Move::Right => (
            format!("{}", 1.0 + ZOOM),
            (format!("(iw-iw/zoom)*{p}"), mid.1),
        ),
        Move::Up => (
            format!("{}", 1.0 + ZOOM),
            (mid.0, format!("(ih-ih/zoom)*(1-{p})")),
        ),
        Move::Down => (
            format!("{}", 1.0 + ZOOM),
            (mid.0, format!("(ih-ih/zoom)*{p}")),
        ),
    };
    format!(",zoompan=z='{z}':x='{x}':y='{y}':d=1:s={w}x{h}:fps={fps}")
}

/// How a render is made: its size and how hard it is encoded.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Look {
    pub w: u32,
    pub h: u32,
    pub fps: f64,
    pub draft: bool,
}

impl Look {
    pub fn of(seq: &Sequence, draft: bool) -> Self {
        let [w, h] = seq.size;
        if !draft {
            return Self {
                w,
                h,
                fps: seq.fps,
                draft,
            };
        }
        // 360 lines high, in the frame's shape.
        let even = |v: f64| ((v / 2.0).round() as u32).max(1) * 2;
        Self {
            w: even(360.0 * f64::from(w) / f64::from(h)),
            h: 360,
            fps: seq.fps.min(30.0),
            draft,
        }
    }

    /// A moving picture is drawn larger first, so the zoom glides (zoompan steps in whole
    /// pixels).
    fn over(&self) -> u32 {
        if self.draft { 4 } else { 2 }
    }

    /// On `render.encoder`, the GPU unless it says otherwise; a draft smaller and rougher.
    fn codec(&self, ctx: &Ctx) -> Vec<String> {
        if !self.draft {
            return crate::video_codec(ctx);
        }
        let args: &[&str] = match ctx.config.render.encoder {
            Encoder::H264Nvenc => &["-c:v", "h264_nvenc", "-preset", "p1", "-cq", "32"],
            Encoder::Libx264 => &["-c:v", "libx264", "-preset", "veryfast", "-crf", "30"],
        };
        args.iter()
            .chain(&["-pix_fmt", "yuv420p"])
            .map(|a| (*a).to_owned())
            .collect()
    }
}

/// A stretch of the made video's picture on its own, `from` to `to` seconds of the edit.
#[derive(Debug, Clone)]
pub struct Slice {
    pub from: f64,
    pub to: f64,
    pub path: PathBuf,
}

/// The made video only where videos are cut from it, at full size: its scenes as they are
/// in the edit, and its sound. [`Slices::cut`] reads a stretch of the recording from them.
#[derive(Debug, Clone)]
pub struct Slices {
    pub width: u32,
    pub height: u32,
    pub fps: f64,
    /// What they are made from (see [`made_of`]).
    pub of: String,
    pub plan: Vec<Seg>,
    pub sound: PathBuf,
    pub files: Vec<Slice>,
}

/// How a stretch of the recording is read from [`Slices`]: `len` seconds from `at` of the
/// file and `sound_at` of the sound, and the filters that put them where they were recorded.
pub(crate) struct Read<'a> {
    pub path: &'a Path,
    pub at: f64,
    pub sound_at: f64,
    pub len: f64,
    pub seen: String,
    pub heard: String,
}

impl Slices {
    /// Where the edit cut something out of the stretch, its last frame holds in silence.
    pub(crate) fn cut(&self, start: f64, end: f64) -> Result<Read<'_>> {
        // Read from a little before: a stretch that starts on what was cut out shows the
        // frame before it.
        const LEAD: f64 = 0.2;
        let (a, b) = (edit_at(&self.plan, start), edit_at(&self.plan, end));
        let file = self
            .files
            .iter()
            .find(|f| f.from <= a + 0.05 && f.to >= b - 0.05)
            .ok_or_else(|| format!("nothing was made at {start:.1} s"))?;
        let (e0, e1) = ((a - LEAD).max(file.from), (b + LEAD).min(file.to));
        let all = starts(&self.plan);
        let near: Vec<(f64, &Seg)> = all
            .into_iter()
            .filter(|(e, s)| *e < e1 && e + (s.end - s.start) / s.speed > e0)
            .collect();
        let (at, fps, len) = (recorded_at(&near, e0, start), self.fps, end - start);
        Ok(Read {
            path: &file.path,
            at: e0 - file.from,
            sound_at: e0,
            len: e1 - e0,
            seen: format!(
                "setpts=PTS-STARTPTS,setpts='({at})/TB',fps={fps}:start_time=0,tpad=stop_mode=clone:stop=-1,trim=duration={len:.4}"
            ),
            heard: format!(
                "asetpts=PTS-STARTPTS,asetpts='({at})/TB',aresample=48000:async=1:first_pts=0,apad,atrim=duration={len:.4}"
            ),
        })
    }

    /// Removes the files: they are made anew for each export.
    pub fn remove(&self) {
        for p in self.files.iter().map(|f| &f.path).chain([&self.sound]) {
            let _ = fs::remove_file(p);
        }
    }
}

/// One input of a segment and the filter chain that makes its picture: `dur` seconds of a
/// shot, from `w0` seconds into its time on screen, which lasts `span`.
struct Part {
    args: Vec<String>,
    chain: String,
    /// What the inputs are, for the cache.
    stamp: String,
}

#[allow(clippy::too_many_arguments)]
fn part(
    clip: Option<&Clip>,
    shot: &Shot,
    media: Option<&(Media, Fit, Move)>,
    base: Option<&Path>,
    w0: f64,
    dur: f64,
    span: f64,
    look: &Look,
    n: usize,
) -> Part {
    let (w, h, fps) = (look.w, look.h, look.fps);
    let d = format!("{dur:.4}");
    let Some((m, fit, motion)) = media else {
        // A gap: the recording's own picture there, or black.
        return match base {
            Some(b) => Part {
                args: vec![
                    "-ss".into(),
                    format!("{:.4}", shot.from + w0),
                    "-t".into(),
                    d.clone(),
                    "-i".into(),
                    b.to_string_lossy().into_owned(),
                ],
                chain: format!(
                    "[{n}:v]fps={fps},scale={w}:{h}:force_original_aspect_ratio=increase,crop={w}:{h},setsar=1,format=yuv420p,tpad=stop_mode=clone:stop_duration={d},trim=duration={d},setpts=PTS-STARTPTS[p{n}]"
                ),
                stamp: format!(
                    "{} {:.4} {stamp}",
                    b.display(),
                    shot.from + w0,
                    stamp = stamp(b)
                ),
            },
            None => Part {
                args: vec![
                    "-f".into(),
                    "lavfi".into(),
                    "-i".into(),
                    format!("color=c=black:s={w}x{h}:r={fps}:d={d}"),
                ],
                chain: format!("[{n}:v]setsar=1,format=yuv420p[p{n}]"),
                stamp: "black".into(),
            },
        };
    };
    let mut args: Vec<String> = match m.kind {
        MediaKind::Image => vec![
            "-loop".into(),
            "1".into(),
            "-framerate".into(),
            fps.to_string(),
        ],
        MediaKind::Gif => vec!["-ignore_loop".into(), "0".into()],
        MediaKind::Video | MediaKind::Audio => {
            vec!["-ss".into(), format!("{:.4}", m.from + w0)]
        }
    };
    args.extend([
        "-t".into(),
        d.clone(),
        "-i".into(),
        m.path.to_string_lossy().into_owned(),
    ]);
    let k = if *motion == Move::None {
        1
    } else {
        look.over()
    };
    // Moved, sized or turned: made at its box's size, then laid on black.
    let boxed = clip.filter(|c| c.place.is_some() || c.rotate != 0.0 || c.tilt != [0.0; 2]);
    let [px, py, pw, ph] = boxed.and_then(|c| c.place).unwrap_or([0.0, 0.0, 1.0, 1.0]);
    let (fw, fh) = (even(pw, w), even(if ph > 0.0 { ph } else { pw }, h));
    let (bw, bh) = (fw * k, fh * k);
    let fitted = match fit {
        Fit::Cover => {
            format!("scale={bw}:{bh}:force_original_aspect_ratio=increase,crop={bw}:{bh}")
        }
        Fit::Contain => format!(
            "split[a{n}][b{n}];[a{n}]scale={bw}:{bh}:force_original_aspect_ratio=increase,crop={bw}:{bh},boxblur=24:2[g{n}];[b{n}]scale={bw}:{bh}:force_original_aspect_ratio=decrease[f{n}];[g{n}][f{n}]overlay=(W-w)/2:(H-h)/2"
        ),
    };
    let mv = moving(*motion, w0, span, fps, fw, fh);
    let grade = clip.map_or_else(String::new, |c| c.grade.filters(w));
    let cut = clip.map_or_else(String::new, cut_and_flip);
    let end = format!(
        "setsar=1,format=yuv420p,tpad=stop_mode=clone:stop_duration={d},trim=duration={d},setpts=PTS-STARTPTS[p{n}]"
    );
    let chain = match boxed {
        None => format!("[{n}:v]fps={fps}{cut},{fitted}{mv}{grade},{end}"),
        Some(c) => {
            let turn = tilted(c.tilt, (fw, fh)) + &turned(c.rotate);
            let (x, y) = (
                (px * f64::from(w)).round() + f64::from(fw) / 2.0,
                (py * f64::from(h)).round() + f64::from(fh) / 2.0,
            );
            format!(
                "[{n}:v]fps={fps}{cut},{fitted}{mv}{grade}{turn}[q{n}];color=c=black:s={w}x{h}:r={fps}[k{n}];[k{n}][q{n}]overlay=x={x}-w/2:y={y}-h/2:shortest=1,{end}"
            )
        }
    };
    Part {
        args,
        chain,
        stamp: format!(
            "{} {:.4} {:?} {:?} {:.4} {:.4} {}",
            m.path.display(),
            m.from + w0,
            fit,
            motion,
            w0,
            span,
            stamp(&m.path)
        ),
    }
}

/// A file's size and time, so the cache sees a file that changed.
fn stamp(p: &Path) -> String {
    fs::metadata(p)
        .map(|m| format!("{} {:?}", m.len(), m.modified().ok()))
        .unwrap_or_default()
}

fn hash(text: &str) -> String {
    Sha256::digest(text)
        .iter()
        .take(12)
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// What a video is made from, the timeline and the edit, to tell when it no longer is.
pub fn made_of(dir: &Path) -> String {
    let read = |f: &str| fs::read_to_string(dir.join(f)).unwrap_or_default();
    hash(&(read(FILE) + &read(".trash/cuts.json")))
}

/// What of it is seen: the edit and the video tracks.
fn seen_of(dir: &Path) -> String {
    let seq = load(dir).unwrap_or_default();
    let tracks: Vec<&Track> = seq
        .tracks
        .iter()
        .filter(|t| t.kind == TrackKind::Video && !t.off)
        .collect();
    let clips: Vec<&Clip> = seq
        .clips
        .iter()
        .filter(|c| tracks.iter().any(|t| t.id == c.track))
        .collect();
    let cuts = fs::read_to_string(dir.join(".trash/cuts.json")).unwrap_or_default();
    let seen =
        serde_json::to_string(&(seq.size, seq.fps, seq.tail, tracks, clips)).unwrap_or_default();
    hash(&(seen + &cuts))
}

/// Whether the made video looks different from the timeline now: not so when only sounds
/// changed, which the editor plays beside it (an export still makes it again first).
pub fn picture_stale(ctx: &Ctx) -> bool {
    made_stale(ctx)
        && fs::read_to_string(ctx.derived("seq/picture.json")).is_ok_and(|t| {
            serde_json::from_str::<serde_json::Value>(&t)
                .is_ok_and(|p| p["seen"] != seen_of(&ctx.dir).as_str())
        })
}

/// Whether the made video that is the picture of a recording of sound alone (see
/// [`Ctx::shown`]) is of the timeline or the edit as they were: a track muted since is
/// still heard in it.
pub fn made_stale(ctx: &Ctx) -> bool {
    ctx.master().is_ok_and(|m| m.width == 0)
        && fs::read_to_string(ctx.derived("seq/picture.json")).is_ok_and(|t| {
            serde_json::from_str::<serde_json::Value>(&t)
                .is_ok_and(|p| p["of"] != made_of(&ctx.dir).as_str())
        })
}

/// The frame a second of the edit falls on.
fn frame_of(t: f64, fps: f64) -> u64 {
    (t * fps).round().max(0.0) as u64
}

/// The scenes track as one silent video of the edit's length, in `dir`: a file a shot,
/// each starting with the transition into it and carrying its overlays, joined without
/// encoding again. A file that did not change is not made again. Returns the video, and
/// each file's name with its seconds of the edit.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn scenes(
    ctx: &mut Ctx,
    (seq, plan, length): (&Sequence, &[Seg], f64),
    shots: &[Shot],
    media: &[Option<(Media, Fit, Move)>],
    // The recording's picture and how long it is: past that a gap is black.
    base: Option<(&Path, f64)>,
    look: &Look,
    dir: &Path,
    // Only the files showing in these stretches of the edit, and they are not joined.
    only: Option<&[(f64, f64)]>,
) -> Result<(PathBuf, Vec<(String, f64, f64)>)> {
    let under = |s: &Shot| base.filter(|b| s.from < b.1 - 0.05).map(|b| b.0);
    fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let fps = look.fps;
    let mut list = String::new();
    let mut made = Vec::new();
    // A long shot is made in pieces, so a change in it encodes only the pieces it touches.
    // A gif plays from its start, so it stays whole.
    let step = frame_of(PART_S, fps).max(1);
    let mut pieces = Vec::new();
    for (k, shot) in shots.iter().enumerate() {
        let gif = matches!(shot.what, What::Clip(i) if media[i].as_ref().is_some_and(|m| m.0.kind == MediaKind::Gif));
        let (first, end) = (frame_of(shot.from, fps), frame_of(shot.to, fps));
        let mut at = first;
        while at < end {
            let mut next = if gif { end } else { (at + step).min(end) };
            if end - next < step / 4 {
                next = end; // no sliver at the end
            }
            pieces.push((k, at - first, next - at));
            at = next;
        }
    }
    if let Some(only) = only {
        pieces.retain(|&(k, skip, frames)| {
            let a = (frame_of(shots[k].from, fps) + skip) as f64 / fps;
            let b = a + frames as f64 / fps;
            only.iter().any(|&(x, y)| a < y && b > x)
        });
    }
    let codec = look.codec(ctx);
    // The files still to make.
    let mut jobs: Vec<(Vec<OsString>, PathBuf)> = Vec::new();
    for &(k, skip, frames) in &pieces {
        let shot = &shots[k];
        let len = frames as f64 / fps;
        let w0 = skip as f64 / fps;
        let from = frame_of(shot.from, fps) as f64 / fps + w0;
        // A shot is on screen from its start until the transition out of it is over.
        let tail = shots
            .get(k + 1)
            .and_then(|s| s.into)
            .map_or(0.0, |(_, d)| d);
        let span = shot.to - shot.from + tail;
        let mine = |s: &Shot| match s.what {
            What::Clip(i) => media[i].as_ref(),
            What::Gap => None,
        };
        let clip = |s: &Shot| match s.what {
            What::Clip(i) => Some(&seq.clips[i]),
            What::Gap => None,
        };
        let mut parts = vec![part(
            clip(shot),
            shot,
            mine(shot),
            under(shot),
            w0,
            len,
            span,
            look,
            0,
        )];
        let mut graph = parts[0].chain.clone();
        let into = shot.into.filter(|_| skip == 0);
        if let (Some((x, d)), Some(prev)) = (into, k.checked_sub(1).map(|j| &shots[j])) {
            let pspan = prev.to - prev.from + d;
            parts.push(part(
                clip(prev),
                prev,
                mine(prev),
                under(prev),
                prev.to - prev.from,
                d,
                pspan,
                look,
                1,
            ));
            let (x, blur) = whip_blur(x, d).unwrap_or((x.to_owned(), String::new()));
            let _ = write!(
                graph,
                ";{};[p1][p0]xfade=transition={x}:duration={d:.4}:offset=0{blur}[p0x]",
                parts[1].chain
            );
        }
        let last = if into.is_some() && k > 0 {
            "[p0x]"
        } else {
            "[p0]"
        };
        let (last, over) = overlays(
            &mut graph,
            &last[1..last.len() - 1],
            (from, from + len),
            seq,
            plan,
            length,
            media,
            look,
        );
        // Every file in one format: they are joined as they are, and a reader that meets
        // another range or colour part way through starts its filters over, times and all.
        let _ = write!(graph, ";[{last}]{ONE_FORMAT}[out]");
        let last = "[out]".to_owned();
        let key = format!(
            "{w}x{h}@{fps} {frames} {codec:?} {graph} {over} {}",
            parts
                .iter()
                .map(|p| p.stamp.as_str())
                .collect::<Vec<_>>()
                .join(" | "),
            w = look.w,
            h = look.h
        );
        let name = format!("{}.mp4", hash(&key));
        let file = dir.join(&name);
        if !file.exists() && !jobs.iter().any(|j| j.1 == file) {
            let mut args: Vec<OsString> = Vec::new();
            for p in &parts {
                args.extend(p.args.iter().map(OsString::from));
            }
            args.extend([
                "-filter_complex".into(),
                graph.into(),
                "-map".into(),
                last.into(),
            ]);
            args.extend(codec.iter().map(OsString::from));
            args.extend([
                "-g".into(),
                fps.round().to_string().into(),
                "-r".into(),
                fps.to_string().into(),
                "-frames:v".into(),
                frames.to_string().into(),
                "-an".into(),
            ]);
            jobs.push((args, file));
        }
        let _ = writeln!(list, "file '{name}'");
        made.push((name, from, from + len));
    }
    tool::ffmpeg_many(ctx, jobs, SCENES_AT_ONCE)?;
    let out = dir.join("scenes.mp4");
    if only.is_some() {
        return Ok((out, made));
    }
    // Shots no longer on the timeline leave the cache.
    for e in fs::read_dir(dir).into_iter().flatten().flatten() {
        let n = e.file_name().to_string_lossy().into_owned();
        if n.ends_with(".mp4") && n != "scenes.mp4" && !made.iter().any(|m| m.0 == n) {
            let _ = fs::remove_file(e.path());
        }
    }
    fs::write(dir.join("list.txt"), list).map_err(|e| e.to_string())?;
    tool::ffmpeg_in(
        ctx,
        Some(dir),
        [
            "-f",
            "concat",
            "-safe",
            "0",
            "-i",
            "list.txt",
            "-c",
            "copy",
            "scenes.mp4",
        ],
        0.0,
    )?;
    Ok((out, made))
}

/// Lays the overlays showing between `from` and `to` (seconds of the edit) over the video
/// labelled `under`, which starts at `from`. Returns the label of the result, and what the
/// overlays' files are, for the cache.
#[allow(clippy::too_many_arguments)]
fn overlays(
    g: &mut String,
    under: &str,
    (from, to): (f64, f64),
    seq: &Sequence,
    plan: &[Seg],
    length: f64,
    media: &[Option<(Media, Fit, Move)>],
    look: &Look,
) -> (String, String) {
    let (w, h, fps) = (look.w, look.h, look.fps);
    let mut v = under.to_owned();
    let mut stamps = String::new();
    let video: Vec<&Track> = seq
        .tracks
        .iter()
        .filter(|t| t.kind == TrackKind::Video && !t.off)
        .collect();
    // Bottom up: what lies in front on the scenes track (the video track nearest the bottom
    // of the list), then the tracks above it, each lane over the one under it.
    let mut n = 0;
    for (up, track) in video.iter().rev().enumerate() {
        let mut here = lanes(seq, &track.id, plan, length);
        here.sort_by_key(|&(_, lane)| lane);
        for (i, lane) in here {
            if up == 0 && lane == 0 {
                continue; // a scene: it is the picture underneath
            }
            let c = &seq.clips[i];
            let Some((m, _, motion)) = &media[i] else {
                continue;
            };
            let (a, b) = (edit_at(plan, c.start), edit_at(plan, c.end).min(length));
            let dur = b - a;
            if dur < 1.0 / fps || a >= to || b <= from {
                continue;
            }
            stamps.push_str(&stamp(&m.path));
            let a = a - from; // on this stretch's own clock
            let src = match m.kind {
                MediaKind::Image => format!(
                    "movie={},loop=loop=-1:size=1,settb=1/{fps},setpts=N/{fps}/TB",
                    quoted(&m.path)
                ),
                // An animated PNG cannot be sought back, as `movie`'s loop does: its
                // frames are held and played round.
                MediaKind::Gif if m.path.extension().is_some_and(|x| x == "apng") => format!(
                    "movie={},loop=loop=-1:size=32767,setpts=N/FRAME_RATE/TB,fps={fps}",
                    quoted(&m.path)
                ),
                MediaKind::Gif => format!("movie={}:loop=0,fps={fps}", quoted(&m.path)),
                _ => format!(
                    "movie={}:seek_point={:.3},fps={fps},setpts=PTS-STARTPTS",
                    quoted(&m.path),
                    m.from
                ),
            };
            // A scene in front of another fills the frame, as it would underneath.
            let whole = [0.0, 0.0, 1.0, if up == 0 { 1.0 } else { 0.0 }];
            let [px, py, pw, ph] = match c.place {
                Some(p) if up > 0 || p[3] > 0.0 => p,
                Some(p) => [p[0], p[1], p[2], p[2]],
                None if up == 0 => whole,
                None => [0.0, 0.0, 1.0, 1.0],
            };
            let bw = even(pw, w);
            // A turned or tilted one needs its height to stay centred: without one, the
            // frame's shape.
            let spun = c.rotate != 0.0 || c.tilt != [0.0; 2];
            let ph = if spun && ph <= 0.0 { pw } else { ph };
            let bh = even(ph, h);
            let size = if ph > 0.0 {
                format!("scale={bw}:{bh}:force_original_aspect_ratio=increase,crop={bw}:{bh}")
            } else {
                format!("scale={bw}:-2")
            };
            // An animation fades as it moves.
            let soft = |own: f64, anim: &Option<String>| match anim {
                Some(_) => own.max(ANIM_S * 0.7),
                None => own,
            };
            let fi = soft(c.fade_in, &c.anim_in).min(dur / 2.0);
            let fo = soft(c.fade_out, &c.anim_out).min(dur / 2.0);
            let mut fades = String::new();
            let mut keys = c.keys.clone();
            keys.sort_by(|p, q| p.at.total_cmp(&q.at));
            let (mut x, mut y) = (
                format!("{}", (px * f64::from(w)).round()),
                format!("{}", (py * f64::from(h)).round()),
            );
            if !keys.is_empty() {
                let along = |f: &dyn Fn(&Key) -> f64| -> Vec<(f64, f64)> {
                    keys.iter().map(|k| (a + k.at, f(k))).collect()
                };
                x = format!(
                    "'{}'",
                    eased(&along(&|k| (k.x * f64::from(w)).round()), "t")
                );
                y = format!(
                    "'{}'",
                    eased(&along(&|k| (k.y * f64::from(h)).round()), "t")
                );
            }
            let grade = c.grade.filters(w);
            let turn = tilted(c.tilt, (bw, bh)) + &turned(c.rotate);
            let cut = cut_and_flip(c);
            let (dx, dy, zoom) = animated(c, (a - from, b - from), (f64::from(w), f64::from(h)));
            // Turned or zoomed, its picture is another size than its box: kept on its middle.
            let resized = spun || zoom.is_some();
            let bare = |e: &str| e.trim_matches('\'').to_owned();
            if resized || !dx.is_empty() || !dy.is_empty() {
                let (mid_x, mid_y) = if resized {
                    (format!("-(w-{bw})/2"), format!("-(h-{bh})/2"))
                } else {
                    (String::new(), String::new())
                };
                x = format!("'{}{dx}{mid_x}'", bare(&x));
                y = format!("'{}{dy}{mid_y}'", bare(&y));
            }
            let grow = zoom.map_or_else(String::new, |k| {
                format!(
                    ",scale=w='max(2,trunc(iw*{k}/2)*2)':h='max(2,trunc(ih*{k}/2)*2)':eval=frame"
                )
            });
            // Its move needs a box of a known shape.
            let mv = if ph > 0.0 {
                moving(*motion, 0.0, dur, fps, bw, bh)
            } else {
                String::new()
            };
            // ponytail: geq for changing opacity is slow on a big overlay; a lut by time if it shows.
            if keys.iter().any(|k| (k.opacity - c.opacity).abs() > 0.001) {
                let o: Vec<(f64, f64)> = keys
                    .iter()
                    .map(|k| (k.at, k.opacity.clamp(0.0, 1.0)))
                    .collect();
                let _ = write!(
                    fades,
                    ",geq=lum='lum(X,Y)':cb='cb(X,Y)':cr='cr(X,Y)':a='alpha(X,Y)*({})'",
                    eased(&o, "T")
                );
            } else if c.opacity < 1.0 {
                let _ = write!(fades, ",colorchannelmixer=aa={:.3}", c.opacity.max(0.0));
            }
            if fi > 0.0 {
                let _ = write!(fades, ",fade=t=in:st=0:d={fi:.3}:alpha=1");
            }
            if fo > 0.0 {
                let _ = write!(fades, ",fade=t=out:st={:.3}:d={fo:.3}:alpha=1", dur - fo);
            }
            let _ = write!(
                g,
                ";{src},tpad=stop_mode=clone:stop_duration={dur:.3},trim=duration={dur:.3}{cut},{size}{mv},format=yuva420p{grade}{fades}{turn}{grow},setpts=PTS+({a:.4})/TB[o{n}];[{v}][o{n}]overlay=x={x}:y={y}:eof_action=pass[v{n}]",
            );
            v = format!("v{n}");
            n += 1;
        }
    }
    (v, stamps)
}

/// The graph that mixes the sounds under the voice (input `from`), to `[aout]`.
fn sound(
    g: &mut String,
    seq: &Sequence,
    plan: &[Seg],
    length: f64,
    media: &[Option<(Media, Fit, Move)>],
    from: &str,
    loudness: Option<f64>,
) {
    // Sounds: each delayed to its place; the ducked ones together, pressed down by the voice.
    let mut plain = Vec::new();
    let mut ducked = Vec::new();
    for t in seq
        .tracks
        .iter()
        .filter(|t| t.kind == TrackKind::Audio && !t.off)
    {
        for (i, c) in seq
            .clips
            .iter()
            .enumerate()
            .filter(|(_, c)| c.track == t.id)
        {
            let Some((m, _, _)) = &media[i] else { continue };
            let (a, b) = (edit_at(plan, c.start), edit_at(plan, c.end).min(length));
            let dur = b - a;
            if dur < 0.02 {
                continue;
            }
            let fi = c.fade_in.max(0.01).min(dur / 2.0);
            let fo = c.fade_out.max(0.02).min(dur / 2.0);
            let ms = (a * 1000.0).round();
            let pan = if c.pan.abs() > 0.01 {
                format!(",stereotools=balance_out={:.3}", c.pan.clamp(-1.0, 1.0))
            } else {
                String::new()
            };
            let label = format!("s{}", plain.len() + ducked.len());
            let _ = writeln!(
                g,
                "amovie={}{},atrim=start={:.3}:duration={dur:.3},asetpts=PTS-STARTPTS,aresample=48000,aformat=channel_layouts=stereo,volume={:.3}{pan},afade=t=in:d={fi:.3},afade=t=out:st={:.3}:d={fo:.3},adelay={ms}:all=1[{label}];",
                quoted(&m.path),
                if c.repeat { ":loop=0" } else { "" },
                m.from,
                (c.gain * t.gain).max(0.0),
                dur - fo,
            );
            if c.duck {
                ducked.push(label)
            } else {
                plain.push(label)
            }
        }
    }
    // The voice at its level; the ducking still hears it as it is. Silent after it ends,
    // to the video's end.
    let level = format!(
        "volume={:.3},apad=whole_dur={length:.3}",
        seq.voice.max(0.0)
    );
    let voice = if ducked.is_empty() {
        format!("[{from}]aresample=48000,aformat=channel_layouts=stereo,{level}[voice];")
    } else {
        format!(
            "[{from}]aresample=48000,aformat=channel_layouts=stereo,asplit=2[v0][key0];\n[key0]apad=whole_dur={length:.3}[key];\n[v0]{level}[voice];"
        )
    };
    let _ = writeln!(g, "{voice}");
    let mut mix = vec!["[voice]".to_owned()];
    if !ducked.is_empty() {
        let ins: String = ducked.iter().map(|l| format!("[{l}]")).collect();
        let _ = writeln!(
            g,
            "{ins}amix=inputs={}:normalize=0[bed];\n[bed][key]sidechaincompress=threshold=0.015:ratio=6:attack=40:release=500:mix=0.6[ducked];",
            ducked.len()
        );
        mix.push("[ducked]".into());
    }
    mix.extend(plain.iter().map(|l| format!("[{l}]")));
    let level = loudness.map_or("alimiter=limit=0.95:level=0".to_owned(), |l| {
        format!("loudnorm=I={l:.1}:TP=-1.5:LRA=11,aresample=48000")
    });
    let _ = write!(
        g,
        "{}amix=inputs={}:normalize=0:duration=first,{level}[aout]",
        mix.concat(),
        mix.len()
    );
}

/// Where the timeline's export goes: beside the edit's own file, `<name>-video.mp4`.
pub fn out_path(ctx: &Ctx) -> PathBuf {
    let edit = edit::out_path(ctx);
    let stem = edit.file_stem().unwrap_or_default().to_string_lossy();
    edit.with_file_name(format!("{stem}-video.mp4"))
}

/// The formats an export can be written as, besides .mp4.
pub const FORMATS: [&str; 4] = ["mov", "mkv", "webm", "gif"];

/// How much of an export's bar is the video itself; the rest is [`also_as`], which for some
/// formats encodes it again, slowly.
pub fn main_part(ctx: &Ctx) -> f64 {
    match load(&ctx.dir).ok().and_then(|s| s.format).as_deref() {
        Some("webm") => 0.3,
        Some("gif") => 0.8,
        _ => 1.0,
    }
}

/// The export `file`, `length` seconds long, once more in the format the timeline names, next to it. Nothing when
/// it names none.
pub fn also_as(ctx: &mut Ctx, file: &Path, length: f64) -> Result<()> {
    let Some(format) = load(&ctx.dir)?
        .format
        .filter(|f| FORMATS.contains(&f.as_str()))
    else {
        return Ok(());
    };
    let how: &[&str] = match format.as_str() {
        "webm" => &[
            "-c:v",
            "libvpx-vp9",
            "-crf",
            "32",
            "-b:v",
            "0",
            "-row-mt",
            "1",
            "-c:a",
            "libopus",
        ],
        "gif" => &[
            "-vf",
            "fps=15,scale=640:-2:flags=lanczos,split[a][b];[a]palettegen[p];[b][p]paletteuse",
            "-an",
        ],
        _ => &["-c", "copy"],
    };
    let out = file.with_extension(&format);
    let mut args: Vec<OsString> = vec!["-i".into(), file.into()];
    args.extend(how.iter().map(OsString::from));
    args.push(out.into());
    ctx.begin_task(&format, ctx.derived("logs/seq.log"));
    let done = tool::ffmpeg(ctx, args, length).map(drop);
    ctx.end();
    done
}

/// What each clip plays (none: on a track that is off, or not found), its titles drawn for
/// a frame `width` wide, and the names of those not found.
#[allow(clippy::type_complexity)]
fn prepare(
    ctx: &mut Ctx,
    seq: &Sequence,
    width: u32,
    resolve: &dyn Fn(&Clip) -> Option<Media>,
) -> Result<(Vec<Option<(Media, Fit, Move)>>, Vec<String>)> {
    let mut titles = std::collections::HashMap::new();
    // A title the page drew itself has its picture already.
    let undrawn = |c: &&Clip| !c.text.trim().is_empty() && c.file.is_none();
    for c in seq.clips.iter().filter(undrawn) {
        titles.insert(c.id.clone(), title(ctx, &c.text, width)?);
    }
    let mut missing = Vec::new();
    let media: Vec<Option<(Media, Fit, Move)>> = seq
        .clips
        .iter()
        .map(|c| {
            let off = seq
                .tracks
                .iter()
                .find(|t| t.id == c.track)
                .is_none_or(|t| t.off);
            if off {
                return None;
            }
            let m = titles
                .get(&c.id)
                .map(|p| Media {
                    path: p.clone(),
                    from: 0.0,
                    kind: MediaKind::Image,
                })
                .or_else(|| resolve(c));
            if m.is_none() {
                missing.push(if c.label.is_empty() {
                    c.id.clone()
                } else {
                    c.label.clone()
                });
            }
            m.map(|m| {
                let from = m.from + c.from;
                (Media { from, ..m }, c.fit, c.motion)
            })
        })
        .collect();
    Ok((media, missing))
}

/// The clips heard or seen: those on a track that is on.
fn on(seq: &Sequence) -> impl Iterator<Item = (&Clip, TrackKind)> {
    seq.clips.iter().filter_map(|c| {
        let t = seq.tracks.iter().find(|t| t.id == c.track)?;
        (!t.off).then_some((c, t.kind))
    })
}

/// What the timeline adds to a video cut from a recording with its own picture, to tell one
/// exported with it as it was; none: nothing is added. (The made video of a recording of
/// sound alone has the timeline in it already.)
pub fn added(ctx: &Ctx) -> Option<String> {
    let seq = load(&ctx.dir).ok()?;
    if !ctx.master().is_ok_and(|m| m.width > 0) || (seq.voice == 1.0 && on(&seq).next().is_none()) {
        return None;
    }
    let tracks: Vec<&Track> = seq.tracks.iter().filter(|t| !t.off).collect();
    let clips: Vec<&Clip> = on(&seq).map(|(c, _)| c).collect();
    serde_json::to_string(&(seq.voice, tracks, clips))
        .ok()
        .map(|s| hash(&s))
}

/// Whether the timeline has pictures to lay over a video.
pub fn pictured(ctx: &Ctx) -> bool {
    load(&ctx.dir).is_ok_and(|seq| on(&seq).any(|(_, k)| k == TrackKind::Video))
}

/// Whether [`mix`] has anything to put into the edit's sound.
pub fn mixes(ctx: &Ctx) -> bool {
    load(&ctx.dir).is_ok_and(|seq| seq.voice != 1.0 || on(&seq).any(|(_, k)| k == TrackKind::Audio))
}

fn beside(file: &Path) -> PathBuf {
    let ext = file.extension().unwrap_or_default().to_string_lossy();
    file.with_extension(format!("part.{ext}"))
}

/// Puts the timeline's sounds and the voice's level into `file`, which plays `plan` of the
/// recording. Its picture, if it has one, is copied.
pub fn mix(
    ctx: &mut Ctx,
    file: &Path,
    plan: &[Seg],
    voice: Option<(PathBuf, Option<f64>)>,
    resolve: &dyn Fn(&Clip) -> Option<Media>,
) -> Result<Vec<String>> {
    let mut seq = load(&ctx.dir)?;
    let audio: Vec<String> = on(&seq)
        .filter(|(_, k)| *k == TrackKind::Audio)
        .map(|(c, _)| c.id.clone())
        .collect();
    seq.clips.retain(|c| audio.contains(&c.id));
    if seq.voice == 1.0 && seq.clips.is_empty() {
        return Ok(Vec::new());
    }
    let (media, missing) = prepare(ctx, &seq, seq.size[0], resolve)?;
    let length = edit::length(plan);
    let mut graph = String::new();
    let (from, loudness) = match &voice {
        Some((_, l)) => ("1:a", *l),
        None => ("0:a", None),
    };
    sound(&mut graph, &seq, plan, length, &media, from, loudness);
    // Beside the video it is for: several export at once.
    let filter = file.with_extension("filter");
    fs::create_dir_all(filter.parent().expect("has a parent")).map_err(|e| e.to_string())?;
    fs::write(&filter, graph).map_err(|e| e.to_string())?;
    let part = beside(file);
    let mut args: Vec<OsString> = vec!["-i".into(), file.into()];
    if let Some((v, _)) = &voice {
        args.extend(["-i".into(), v.into()]);
    }
    let rest: [OsString; 17] = [
        "-/filter_complex".into(),
        filter.into(),
        "-map".into(),
        "0:v?".into(),
        "-map".into(),
        "[aout]".into(),
        "-c:v".into(),
        "copy".into(),
        "-c:a".into(),
        "aac".into(),
        "-b:a".into(),
        "192k".into(),
        "-t".into(),
        format!("{length:.3}").into(),
        "-movflags".into(),
        "+faststart".into(),
        part.clone().into(),
    ];
    args.extend(rest);
    ctx.begin_task("export", ctx.derived("logs/seq.log"));
    let r = tool::ffmpeg(ctx, args, length);
    ctx.end();
    finish(r.map(drop), &part, file)?;
    Ok(missing)
}

fn finish(made: Result<()>, part: &Path, out: &Path) -> Result<()> {
    if let Err(e) = made {
        let _ = fs::remove_file(part);
        return Err(e);
    }
    fs::rename(part, out).map_err(|e| format!("{}: {e}", out.display()))
}

/// Lays the whole timeline over `file`, a video of `plan` of the recording, `frame` in size:
/// its sounds as [`mix`] does, and its pictures, scenes and titles, which need the picture
/// encoded again.
pub fn over(
    ctx: &mut Ctx,
    file: &Path,
    plan: &[Seg],
    frame: (u32, u32),
    fps: f64,
    resolve: &dyn Fn(&Clip) -> Option<Media>,
) -> Result<Vec<String>> {
    let seq = load(&ctx.dir)?;
    if !on(&seq).any(|(_, k)| k == TrackKind::Video) {
        return mix(ctx, file, plan, None, resolve);
    }
    let (media, missing) = prepare(ctx, &seq, frame.0, resolve)?;
    let length = edit::length(plan);
    let look = Look {
        w: frame.0,
        h: frame.1,
        fps,
        draft: false,
    };
    let scenes_track = seq
        .tracks
        .iter()
        .rev()
        .find(|t| t.kind == TrackKind::Video && !t.off)
        .map(|t| t.id.clone())
        .unwrap_or_default();
    let mut shots = shots(&seq, &scenes_track, plan, length);
    for s in &mut shots {
        if let What::Clip(i) = s.what
            && media[i].is_none()
        {
            s.what = What::Gap;
        }
    }
    let work = file.with_file_name("timeline");
    ctx.begin_task("scenes", ctx.derived("logs/seq.log"));
    let made = ctx.part(0.0, 0.9, |ctx| {
        scenes(
            ctx,
            (&seq, plan, length),
            &shots,
            &media,
            Some((file, length)),
            &look,
            &work,
            None,
        )
    });
    ctx.end();
    let (scenes_file, _) = made?;
    let audio = work.join("sound.m4a");
    ctx.begin_task("export", ctx.derived("logs/seq.log"));
    let r = ctx
        .part(0.9, 0.98, |ctx| {
            let of = (&seq, plan, length);
            mixed(ctx, of, &media, file, None, "192k", &audio)
        })
        .and_then(|()| {
            ctx.part(0.98, 1.0, |ctx| {
                mux(ctx, &scenes_file, &audio, length, file)
            })
        });
    ctx.end();
    r?;
    let _ = fs::remove_dir_all(&work);
    Ok(missing)
}

/// The voice (the sound of `voice`) with the timeline's sounds under it, to `out`.
fn mixed(
    ctx: &mut Ctx,
    (seq, plan, length): (&Sequence, &[Seg], f64),
    media: &[Option<(Media, Fit, Move)>],
    voice: &Path,
    loudness: Option<f64>,
    bitrate: &str,
    out: &Path,
) -> Result<()> {
    let mut graph = String::new();
    sound(&mut graph, seq, plan, length, media, "0:a", loudness);
    // Mixed already, of the same sounds: a short exported after the whole video.
    let plays: Vec<String> = media.iter().flatten().map(|m| stamp(&m.0.path)).collect();
    let key = hash(&format!("{graph} {bitrate} {} {plays:?}", stamp(voice)));
    let known = out.with_extension("key");
    if out.exists() && fs::read_to_string(&known).is_ok_and(|k| k == key) {
        return Ok(());
    }
    let _ = fs::remove_file(&known);
    let filter = out.with_extension("filter");
    fs::write(&filter, graph).map_err(|e| e.to_string())?;
    let args: Vec<OsString> = vec![
        "-i".into(),
        voice.into(),
        "-/filter_complex".into(),
        filter.into(),
        "-map".into(),
        "[aout]".into(),
        "-c:a".into(),
        "aac".into(),
        "-b:a".into(),
        bitrate.into(),
        "-t".into(),
        format!("{length:.3}").into(),
        out.into(),
    ];
    tool::ffmpeg(ctx, args, length)?;
    fs::write(&known, key).map_err(|e| e.to_string())
}

/// The picture of `video` and the sound of `audio` in one file, neither encoded again.
fn mux(ctx: &mut Ctx, video: &Path, audio: &Path, length: f64, out: &Path) -> Result<()> {
    let part = beside(out);
    let args: Vec<OsString> = vec![
        "-i".into(),
        video.into(),
        "-i".into(),
        audio.into(),
        "-map".into(),
        "0:v".into(),
        "-map".into(),
        "1:a".into(),
        "-c".into(),
        "copy".into(),
        "-t".into(),
        format!("{length:.3}").into(),
        "-movflags".into(),
        "+faststart".into(),
        part.clone().into(),
    ];
    let r = tool::ffmpeg(ctx, args, length);
    finish(r.map(drop), &part, out)
}

/// Renders the timeline over the edit: low resolution to [`PREVIEW`] when `draft`, else at
/// its full size to [`out_path`]. `resolve` finds what each clip plays; a clip it cannot
/// find is left out and named in what is returned.
pub fn render(
    ctx: &mut Ctx,
    draft: bool,
    resolve: &dyn Fn(&Clip) -> Option<Media>,
) -> Result<(PathBuf, Vec<String>)> {
    make(ctx, draft, resolve, None).map(|(out, missing, _)| (out, missing))
}

/// The made video of a recording of sound alone, at full size, only in the stretches that
/// hold `want` (seconds of the recording): what an export of a short needs, in place of
/// the whole of it.
pub fn slices(
    ctx: &mut Ctx,
    want: &[(f64, f64)],
    resolve: &dyn Fn(&Clip) -> Option<Media>,
) -> Result<Slices> {
    make(ctx, false, resolve, Some(want))?
        .2
        .ok_or_else(|| "nothing was made".into())
}

fn make(
    ctx: &mut Ctx,
    draft: bool,
    resolve: &dyn Fn(&Clip) -> Option<Media>,
    want: Option<&[(f64, f64)]>,
) -> Result<(PathBuf, Vec<String>, Option<Slices>)> {
    let _alone = edit::alone(ctx)?;
    let of = (made_of(&ctx.dir), seen_of(&ctx.dir)); // as read: a change while it renders is not in it
    let seq = load(&ctx.dir)?;
    let recorded = ctx.master()?.duration_s;
    let picture = ctx.master()?.width > 0;
    // A recording of sound alone: its made video is also the picture videos are cut from. An
    // export makes that one only when there is none: shorts have their own stretches made
    // ([`slices`]), and the small one is what is watched.
    let laid = !picture && want.is_none() && (draft || !ctx.derived("seq/picture.json").exists());
    // How the one bar is shared out, by how long each part takes.
    let whole = if draft || want.is_some() {
        1.0
    } else {
        main_part(ctx)
    };
    let (heard, seen, mixed_at) = match (picture, laid) {
        (true, _) => (0.3, 0.9, 1.0),
        (false, true) => (0.02, 0.43, 0.52),
        (false, false) => (0.02, 0.84, 1.0),
    };
    // The voice: the edit as it stands, with its picture if it has one.
    let voice = match picture {
        true => Some(ctx.part(0.0, heard * 0.9 * whole, edit::voice)?),
        false => None,
    };
    let (raw, loudness) = ctx.part(
        if picture { heard * 0.9 * whole } else { 0.0 },
        heard * whole,
        edit::voice_raw,
    )?;
    let plan = with_tail(edit::plan_for(ctx)?, recorded, seq.tail);
    let length = edit::length(&plan);
    let look = Look::of(&seq, draft);
    let (media, missing) = prepare(ctx, &seq, seq.size[0], resolve)?;
    let scenes_track = seq
        .tracks
        .iter()
        .rev()
        .find(|t| t.kind == TrackKind::Video && !t.off)
        .map(|t| t.id.clone())
        .unwrap_or_default();
    let mut shots = shots(&seq, &scenes_track, &plan, length);
    // A clip with nothing found plays as a gap.
    for s in &mut shots {
        if let What::Clip(i) = s.what
            && media[i].is_none()
        {
            s.what = What::Gap;
        }
    }
    let cache = ctx.derived(if draft { "seq/draft" } else { "seq/full" });
    // The stretches of the edit that are wanted, with a little around them.
    let only: Option<Vec<(f64, f64)>> = want.map(|want| {
        want.iter()
            .map(|&(a, b)| (edit_at(&plan, a) - 0.3, edit_at(&plan, b) + 0.3))
            .collect()
    });
    ctx.begin_task("scenes", ctx.derived("logs/seq.log"));
    let made = ctx.part(heard * whole, seen * whole, |ctx| {
        scenes(
            ctx,
            (&seq, &plan, length),
            &shots,
            &media,
            voice.as_deref().map(|v| (v, length - seq.tail)),
            &look,
            &cache,
            only.as_deref(),
        )
    });
    ctx.end();
    let (scenes_file, made) = made?;

    let out = if draft {
        ctx.dir.join(PREVIEW)
    } else {
        out_path(ctx)
    };
    fs::create_dir_all(out.parent().expect("has a parent")).map_err(|e| e.to_string())?;
    let audio = cache.with_extension("m4a");
    ctx.begin_task(
        if draft { "preview" } else { "export" },
        ctx.derived("logs/seq.log"),
    );
    let joined = seen + (mixed_at - seen) * 0.8;
    let r = ctx
        .part(seen * whole, joined * whole, |ctx| {
            let bitrate = if draft { "128k" } else { "192k" };
            let of = (&seq, &plan[..], length);
            mixed(ctx, of, &media, &raw, loudness, bitrate, &audio)
        })
        .and_then(|()| match want {
            Some(_) => Ok(()),
            None => ctx.part(joined * whole, mixed_at * whole, |ctx| {
                mux(ctx, &scenes_file, &audio, length, &out)
            }),
        });
    ctx.end();
    r?;
    let mut only_these = None;
    if want.is_some() {
        only_these = Some(Slices {
            width: look.w,
            height: look.h,
            fps: look.fps,
            of: of.0,
            files: in_runs(ctx, &cache, &made)?,
            sound: own(ctx, "m4a"),
            plan,
        });
        let sound = &only_these.as_ref().expect("just made").sound;
        fs::copy(&audio, sound).map_err(|e| format!("{}: {e}", sound.display()))?;
    } else if laid {
        ctx.part(mixed_at * whole, whole, |ctx| {
            let of_it = (scenes_file.as_path(), audio.as_path());
            lay_back(ctx, of_it, &made, &plan, &look, draft, of)
        })?;
    } else if !picture {
        // Made while videos were cut from the full one.
        let _ = fs::remove_dir_all(ctx.derived("seq/pieces"));
    }
    if !draft && want.is_none() {
        ctx.part(whole, 1.0, |ctx| also_as(ctx, &out, length))?;
    }
    Ok((out, missing, only_these))
}

/// A file of [`Slices`], each export its own: one may still be reading the last.
fn own(ctx: &Ctx, ext: &str) -> PathBuf {
    static MADE: AtomicUsize = AtomicUsize::new(0);
    let n = MADE.fetch_add(1, Ordering::Relaxed);
    ctx.derived(&format!("seq/part-{n}.{ext}"))
}

/// The scenes files `made` in `dir`, those that follow each other joined into one.
fn in_runs(ctx: &mut Ctx, dir: &Path, made: &[(String, f64, f64)]) -> Result<Vec<Slice>> {
    let mut files = Vec::new();
    for run in made.chunk_by(|a, b| (b.1 - a.2).abs() < 0.001) {
        let list: String = run.iter().map(|m| format!("file '{}'\n", m.0)).collect();
        fs::write(dir.join("part.txt"), list).map_err(|e| e.to_string())?;
        let path = std::path::absolute(own(ctx, "mp4")).map_err(|e| e.to_string())?;
        let mut args: Vec<OsString> =
            ["-f", "concat", "-safe", "0", "-i", "part.txt", "-c", "copy"]
                .map(OsString::from)
                .into();
        args.push(path.clone().into());
        tool::ffmpeg_in(ctx, Some(dir), args, 0.0)?;
        let (from, to) = (run[0].1, run[run.len() - 1].2);
        files.push(Slice { from, to, path });
    }
    Ok(files)
}

/// A title's picture: its words drawn once, white on a clear frame as wide as the timeline.
fn title(ctx: &mut Ctx, text: &str, w: u32) -> Result<PathBuf> {
    let font = ctx.config.overlay.font_sans.clone();
    let out = ctx.derived(&format!(
        "seq/titles/{}.png",
        hash(&format!("{text}\n{font}\n{w}"))
    ));
    if out.exists() {
        return Ok(out);
    }
    fs::create_dir_all(out.parent().expect("has a parent")).map_err(|e| e.to_string())?;
    let face = font_file(&font).map_or_else(
        || format!("font='{font}'"),
        |f| format!("fontfile={}", quoted(&f)),
    );
    let size = w / 18;
    let step = size * 3 / 2;
    let lines: Vec<&str> = text.trim().lines().map(str::trim).collect();
    let h = (step * lines.len() as u32 + size / 2).div_ceil(2) * 2;
    // Each line drawn alone, so each is centred and no line break is drawn as a glyph.
    let mut draw = Vec::new();
    for (i, line) in lines.iter().enumerate() {
        let words = out.with_extension(format!("{i}.txt"));
        fs::write(&words, line).map_err(|e| e.to_string())?;
        draw.push(format!(
            "drawtext=textfile={}:{face}:fontsize={size}:fontcolor=white:x=(w-tw)/2:y={}:shadowcolor=black@0.55:shadowx=2:shadowy=3",
            quoted(&words),
            size / 4 + step * i as u32
        ));
    }
    let draw = draw.join(",");
    let args: Vec<OsString> = [
        "-f".into(),
        "lavfi".into(),
        "-i".into(),
        format!("color=c=black@0.0:s={w}x{h},format=rgba"),
        "-vf".into(),
        draw,
        "-frames:v".into(),
        "1".into(),
    ]
    .into_iter()
    .map(OsString::from)
    .chain([out.clone().into()])
    .collect();
    tool::ffmpeg(ctx, args, 0.0)?;
    Ok(out)
}

/// A bold face of `name` among the installed fonts, else a bold one Windows has: ffmpeg
/// builds without fontconfig cannot find a font by name (and some crash trying).
fn font_file(name: &str) -> Option<PathBuf> {
    let want = name.replace(' ', "").to_lowercase();
    let dirs = [
        std::env::var_os("LOCALAPPDATA").map(|d| PathBuf::from(d).join("Microsoft/Windows/Fonts")),
        std::env::var_os("WINDIR").map(|d| PathBuf::from(d).join("Fonts")),
    ];
    let files: Vec<PathBuf> = dirs
        .into_iter()
        .flatten()
        .filter_map(|d| fs::read_dir(d).ok())
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("ttf") || e.eq_ignore_ascii_case("otf"))
        })
        .collect();
    let named = |p: &&PathBuf, part: &str| {
        let n = p
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .to_lowercase();
        n.starts_with(part)
    };
    let bold = |p: &&PathBuf| p.to_string_lossy().to_lowercase().contains("bold");
    files
        .iter()
        .filter(|p| named(p, &want))
        .max_by_key(|p| (bold(p), std::cmp::Reverse(p.as_os_str().len())))
        .or_else(|| {
            files
                .iter()
                .find(|p| named(p, "segoeuib") || named(p, "arialbd"))
        })
        .cloned()
}

/// Where the made video's picture and sound lie on the recording.
pub const PICTURE: &str = "derived/seq/picture.mp4";
/// The same, from the preview: small, to watch and plan with until the full one is made.
pub const PICTURE_DRAFT: &str = "derived/seq/picture-draft.mp4";

/// An expression of the second of a piece (from the recording's `r0`) at the second `T`
/// of the edit from `e0`: each kept stretch (at `e` in the edit) moved back to where it was
/// recorded. Halved at each step: ffmpeg takes no more than some 50 terms in a row.
fn recorded_at(stretches: &[(f64, &Seg)], e0: f64, r0: f64) -> String {
    match stretches {
        [] => "T".into(),
        [(e, s)] => format!("{:.4}+(T-({:.4}))*{:.4}", s.start - r0, e - e0, s.speed),
        _ => {
            let (a, b) = stretches.split_at(stretches.len() / 2);
            format!(
                "if(lt(T,{:.4}),{},{})",
                b[0].0 - e0,
                recorded_at(a, e0, r0),
                recorded_at(b, e0, r0)
            )
        }
    }
}

/// The plan with its long stretches in pieces, so a recording with few cuts still has short
/// groups to make on their own.
fn chunked(plan: &[Seg]) -> Vec<Seg> {
    let mut out = Vec::new();
    for s in plan {
        let step = 10.0 * s.speed;
        let mut at = s.start;
        while s.end - at > step * 1.5 {
            out.push(Seg {
                start: at,
                end: at + step,
                ..*s
            });
            at += step;
        }
        out.push(Seg { start: at, ..*s });
    }
    out
}

/// Each stretch of the edit with the second it starts at.
fn starts(plan: &[Seg]) -> Vec<(f64, &Seg)> {
    let mut e = 0.0;
    plan.iter()
        .map(|s| {
            let at = e;
            e += (s.end - s.start) / s.speed;
            (at, s)
        })
        .collect()
}

/// The stretches [`lay_back`] makes together: short groups, so a change on the timeline
/// encodes only the ones it shows in.
fn groups(stretches: &[(f64, &Seg)]) -> Vec<std::ops::Range<usize>> {
    let mut groups = Vec::new();
    let mut first = 0;
    for i in 1..=stretches.len() {
        if i == stretches.len() || stretches[i].0 - stretches[first].0 >= 30.0 {
            groups.push(first..i);
            first = i;
        }
    }
    groups
}

/// Lays the made video back on the recording's time: what the edit cut holds its last
/// frame in silence. Videos (shorts, clips, the full one) are then cut from it as from a
/// recorded picture ([`ac_post::Ctx::shown`]). Made in pieces, each
/// a whole number of frames and samples long, joined without encoding the picture again.
// ponytail: made again in whole with each export; per piece by its stretches if exports get long.
#[allow(clippy::too_many_arguments)]
fn lay_back(
    ctx: &mut Ctx,
    (video, audio): (&Path, &Path),
    shots: &[(String, f64, f64)],
    plan: &[Seg],
    look: &Look,
    draft: bool,
    (of, seen): (String, String),
) -> Result<()> {
    // The recording's length, and past it when the video goes on.
    let recorded = ctx.master()?.duration_s;
    let length = plan.last().map_or(recorded, |s| s.end.max(recorded));
    let file = if draft { PICTURE_DRAFT } else { PICTURE };
    let out = ctx.dir.join(file);
    let work = ctx.derived(if draft {
        "seq/pieces-draft"
    } else {
        "seq/pieces"
    });
    fs::create_dir_all(&work).map_err(|e| e.to_string())?;
    let fps = look.fps;
    let frame = |t: f64| (t * fps).round() / fps;
    let rate = 48000.0;
    let chunks = chunked(plan);
    let stretches = starts(&chunks);
    let groups: Vec<&[(f64, &Seg)]> = groups(&stretches)
        .into_iter()
        .map(|g| &stretches[g])
        .collect();
    let codec = look.codec(ctx);
    let (mut list, mut sounds) = (String::new(), String::new());
    let mut used = Vec::new();
    let listed = |p: &Path| format!("file '{}'\n", p.to_string_lossy().replace('\\', "/"));
    ctx.begin_task("picture", ctx.derived("logs/seq.log"));
    for (k, g) in groups.iter().enumerate() {
        ctx.set_progress(k as f64 / groups.len() as f64);
        let r0 = if k == 0 { 0.0 } else { frame(g[0].1.start) };
        let r1 = groups
            .get(k + 1)
            .map_or(frame(length), |n| frame(n[0].1.start));
        let frames = ((r1 - r0) * fps).round().max(1.0) as u64;
        let samples = (frames as f64 * rate / fps).round() as u64;
        let (e0, last) = (g[0].0, g[g.len() - 1]);
        let e1 = last.0 + (last.1.end - last.1.start) / last.1.speed;
        let at = recorded_at(g, e0, r0);
        let seen = format!(
            "[0:v]setpts=PTS-STARTPTS,setpts='({at})/TB',fps={fps}:start_time=0,tpad=stop_mode=clone:stop=-1,trim=end_frame={frames}[v]"
        );
        let heard = format!(
            "[0:a]asetpts=PTS-STARTPTS,asetpts='({at})/TB',aresample={rate}:async=1:first_pts=0,apad,atrim=end_sample={samples}[a]"
        );
        let under: String = shots
            .iter()
            .filter(|s| s.2 > e0 && s.1 < e1)
            .map(|s| format!("{} {:.4} ", s.0, s.1 - e0))
            .collect();
        let name = format!(
            "{}.mkv",
            hash(&format!(
                "{seen} {under} {e0:.4} {e1:.4} {}x{} {codec:?} g",
                look.w, look.h
            ))
        );
        let pictured = work.join(&name);
        let sounded = work.join(format!("{k}.wav"));
        let made = [
            (!pictured.exists()).then_some((video, e0, &seen, "[v]", &pictured)),
            Some((audio, e0, &heard, "[a]", &sounded)),
        ];
        for (from, ss, graph, map, out) in made.into_iter().flatten() {
            let filter = work.join("piece.filter");
            fs::write(&filter, graph).map_err(|e| e.to_string())?;
            let part = beside(out);
            let mut args: Vec<OsString> = vec![
                "-ss".into(),
                format!("{ss:.4}").into(),
                "-t".into(),
                format!("{:.4}", e1 - e0).into(),
                "-i".into(),
                from.into(),
                "-/filter_complex".into(),
                filter.into(),
                "-map".into(),
                map.into(),
            ];
            if map == "[v]" {
                args.extend(codec.iter().map(OsString::from));
                // A keyframe a second, so a player that jumps at a cut gets there at once.
                args.extend(["-g".into(), OsString::from(fps.round().to_string())]);
            } else {
                args.extend(["-c:a", "pcm_s16le"].map(OsString::from));
            }
            args.push(part.clone().into());
            let r = tool::ffmpeg(ctx, args, 0.0);
            if let Err(e) = finish(r.map(drop), &part, out) {
                ctx.end();
                return Err(e);
            }
        }
        list.push_str(&listed(&pictured));
        sounds.push_str(&listed(&sounded));
        used.push(name);
    }
    let list_file = work.join("pieces.txt");
    let same = fs::read_to_string(&list_file).is_ok_and(|was| was == list);
    fs::write(&list_file, list).map_err(|e| e.to_string())?;
    let sound_file = work.join("sounds.txt");
    fs::write(&sound_file, sounds).map_err(|e| e.to_string())?;
    let bitrate = if draft { "128k" } else { "192k" };
    let r = join(ctx, &list_file, &sound_file, bitrate, &out);
    ctx.end();
    r?;
    for e in fs::read_dir(&work).into_iter().flatten().flatten() {
        let n = e.file_name().to_string_lossy().into_owned();
        if n.ends_with(".mkv") && !used.contains(&n) {
            let _ = fs::remove_file(e.path());
        }
    }
    // The editor's small copy for scrubbing was of the picture before.
    if !same {
        let _ = fs::remove_file(ctx.dir.join("media/scrub.mp4"));
    }
    let about = serde_json::json!({
        "path": file, "width": look.w, "height": look.h, "fps": look.fps, "draft": draft, "of": of, "seen": seen,
    });
    fs::write(ctx.derived("seq/picture.json"), about.to_string()).map_err(|e| e.to_string())?;
    if draft {
        // The full one is not looked at any more, and is large.
        let _ = fs::remove_file(ctx.dir.join(PICTURE));
    }
    Ok(())
}

/// The pieces listed in `list` and their sounds as one file, the picture as it is.
fn join(ctx: &mut Ctx, list: &Path, sounds: &Path, bitrate: &str, out: &Path) -> Result<()> {
    let part = out.with_extension("part.mp4");
    let args: Vec<OsString> = ["-f", "concat", "-safe", "0", "-i"]
        .map(OsString::from)
        .into_iter()
        .chain([list.into()])
        .chain(["-f", "concat", "-safe", "0", "-i"].map(OsString::from))
        .chain([sounds.into()])
        .chain(
            [
                "-map",
                "0:v",
                "-map",
                "1:a",
                "-c:v",
                "copy",
                "-c:a",
                "aac",
                "-b:a",
                bitrate,
                "-movflags",
                "+faststart",
            ]
            .map(OsString::from),
        )
        .chain([part.clone().into()])
        .collect();
    let r = tool::ffmpeg(ctx, args, 0.0);
    finish(r.map(drop), &part, out)
}

/// Whether the preview is missing or older than the timeline or the edit.
pub fn preview_stale(dir: &Path) -> bool {
    let time = |p: PathBuf| fs::metadata(p).and_then(|m| m.modified()).ok();
    let Some(made) = time(dir.join(PREVIEW)) else {
        return true;
    };
    [dir.join(FILE), dir.join(".trash/cuts.json")]
        .into_iter()
        .filter_map(time)
        .any(|t| t > made)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seg(start: f64, end: f64) -> Seg {
        Seg {
            start,
            end,
            speed: 1.0,
        }
    }

    #[test]
    fn a_long_stretch_is_made_in_short_groups() {
        let chunks = chunked(&[seg(0.0, 1000.0)]);
        let starts = starts(&chunks);
        let groups = groups(&starts);
        assert_eq!(starts.last().unwrap().1.end, 1000.0);
        assert!(groups.len() > 30, "{}", groups.len());
    }

    #[test]
    fn a_short_is_read_from_the_scenes_of_the_edit() {
        let made = Slices {
            width: 1920,
            height: 1080,
            fps: 30.0,
            of: String::new(),
            plan: vec![seg(0.0, 10.0), seg(20.0, 30.0)],
            sound: "s.m4a".into(),
            files: vec![Slice {
                from: 5.0,
                to: 20.0,
                path: "a.mp4".into(),
            }],
        };
        // Over what was cut out: both sides are read, each put where it was recorded.
        let r = made.cut(8.0, 22.0).unwrap();
        assert!((r.at - 2.8).abs() < 1e-9 && (r.sound_at - 7.8).abs() < 1e-9);
        assert!((r.len - 4.4).abs() < 1e-9);
        let at = "if(lt(T,2.2000),-8.0000+(T-(-7.8000))*1.0000,12.0000+(T-(2.2000))*1.0000)";
        assert!(r.seen.contains(at), "{}", r.seen);
        assert!(r.seen.ends_with("trim=duration=14.0000"));
        assert!(made.cut(1.0, 3.0).is_err());
    }

    #[test]
    fn edit_time_skips_what_was_cut() {
        let plan = [seg(0.0, 10.0), seg(20.0, 30.0)];
        assert_eq!(edit_at(&plan, 5.0), 5.0);
        assert_eq!(edit_at(&plan, 15.0), 10.0);
        assert_eq!(edit_at(&plan, 25.0), 15.0);
        assert_eq!(edit_at(&plan, 99.0), 20.0);
    }

    #[test]
    fn a_tilted_picture_is_read_back_from_a_wider_canvas() {
        assert_eq!(tilted([0.0, 0.0], (400, 200)), "");
        // Turned about the upright axis: the near side comes out taller than it was.
        let f = tilted([0.0, 30.0], (400, 200));
        let out: Vec<u32> = f
            .rsplit("crop=")
            .next()
            .unwrap()
            .split(':')
            .map(|n| n.parse().unwrap())
            .collect();
        assert!(out[0] < 440 && out[1] > 200, "{f}");
    }

    #[test]
    fn shots_fill_the_edit_end_to_end() {
        let mut seq = Sequence::default();
        let mut a = Clip::new("a", "v1", 2.0, 6.0);
        a.into = Some("whip-left".into());
        let mut b = Clip::new("b", "v1", 6.0, 9.0);
        b.into = Some("push-up 0.3".into());
        seq.clips = vec![a, b, Clip::new("c", "v2", 0.0, 1.0)];
        let plan = [seg(0.0, 10.0)];
        let s = shots(&seq, "v1", &plan, 10.0);
        let spans: Vec<(f64, f64)> = s.iter().map(|s| (s.from, s.to)).collect();
        assert_eq!(spans, [(0.0, 2.0), (2.0, 6.0), (6.0, 9.0), (9.0, 10.0)]);
        assert_eq!(s[1].into, Some(("whipleft", 0.3)));
        assert_eq!(s[2].into, Some(("slideup", 0.3)));
        assert_eq!(s[3].into, None);
        assert_eq!(s[0].what, What::Gap);
        assert_eq!(s[1].what, What::Clip(0));
    }

    #[test]
    fn a_clip_on_cut_out_time_shrinks_with_the_edit() {
        let seq = Sequence {
            clips: vec![Clip::new("a", "v1", 8.0, 25.0)],
            ..Sequence::default()
        };
        let plan = [seg(0.0, 10.0), seg(20.0, 30.0)];
        let s = shots(&seq, "v1", &plan, 20.0);
        let spans: Vec<(f64, f64)> = s.iter().map(|s| (s.from, s.to)).collect();
        assert_eq!(spans, [(0.0, 8.0), (8.0, 15.0), (15.0, 20.0)]);
    }

    #[test]
    fn transitions_are_named_with_a_length() {
        assert_eq!(transition("cut"), None);
        assert_eq!(transition("zoom"), Some(("zoomin", 0.5)));
        assert_eq!(transition("flash 0.2"), Some(("fadewhite", 0.2)));
        assert_eq!(transition("nonsense"), None);
        for t in TRANSITIONS {
            assert!(transition(t).is_some() || matches!(*t, "cut" | "match"));
        }
    }

    #[test]
    fn paths_are_quoted_for_filters() {
        assert_eq!(quoted(Path::new(r"P:\a\b c.mp3")), r"'P\:/a/b c.mp3'");
    }

    #[test]
    fn keys_ease_between_and_hold_outside() {
        let e = eased(&[(1.0, 10.0), (3.0, 30.0)], "t");
        assert_eq!(
            e,
            "if(lt(t,1.0000),10.0000,if(lt(t,3.0000),10.0000+(20.0000)*(t-1.0000)/2.0000,30.0000))"
        );
        // The second piece: from 2 s into the edit, 4 s into the recording.
        let (a, b) = (seg(0.0, 2.0), seg(5.0, 6.0));
        let r = recorded_at(&[(2.0, &b)], 2.0, 4.0);
        assert_eq!(r, "1.0000+(T-(0.0000))*1.0000");
        let r = recorded_at(&[(0.0, &a), (2.0, &b)], 0.0, 0.0);
        assert_eq!(
            r,
            "if(lt(T,2.0000),0.0000+(T-(0.0000))*1.0000,5.0000+(T-(2.0000))*1.0000)"
        );
    }

    #[test]
    fn an_overlay_is_cropped_flipped_and_animated() {
        let mut c = Clip::new("a", "v2", 0.0, 4.0);
        c.crop = Some([0.5, 0.0, 0.9, 0.5]);
        c.flip_x = true;
        assert_eq!(
            cut_and_flip(&c),
            ",crop=iw*0.9000:ih*0.5000:iw*0.1000:ih*0.0000,hflip"
        );
        c.anim_in = Some("slide-up".into());
        c.anim_out = Some("pop".into());
        let (x, y, zoom) = animated(&c, (1.0, 5.0), (1000.0, 500.0));
        assert!(
            x.is_empty() && y.starts_with("+(90.0)*pow(1-clip((t-1.0000)/0.4500"),
            "{x} {y}"
        );
        assert!(zoom.unwrap().contains("(t-3.5500)"));
    }

    #[test]
    fn overlapping_clips_take_lanes_and_lie_in_front() {
        let seq = Sequence {
            clips: vec![
                Clip::new("a", "v1", 0.0, 4.0),
                Clip::new("b", "v1", 2.0, 6.0),
                Clip::new("c", "v1", 4.0, 8.0),
            ],
            ..Sequence::default()
        };
        let plan = [seg(0.0, 8.0)];
        assert_eq!(lanes(&seq, "v1", &plan, 8.0), [(0, 0), (1, 1), (2, 0)]);
        // The scenes underneath are the lowest lane alone, end to end.
        let under: Vec<(f64, f64)> = shots(&seq, "v1", &plan, 8.0)
            .iter()
            .map(|s| (s.from, s.to))
            .collect();
        assert_eq!(under, [(0.0, 4.0), (4.0, 8.0)]);
    }

    #[test]
    fn compose_mixes_ducked_music_under_the_voice() {
        let mut seq = Sequence::default();
        let mut m = Clip::new("m", "a3", 0.0, 10.0);
        m.duck = true;
        m.repeat = true;
        let mut o = Clip::new("o", "v2", 1.0, 3.0);
        o.place = Some([0.1, 0.1, 0.3, 0.0]);
        o.fade_in = 0.3;
        seq.clips = vec![m, o];
        let media = vec![
            Some((
                Media {
                    path: "m.mp3".into(),
                    from: 0.0,
                    kind: MediaKind::Audio,
                },
                Fit::Cover,
                Move::None,
            )),
            Some((
                Media {
                    path: "o.png".into(),
                    from: 0.0,
                    kind: MediaKind::Image,
                },
                Fit::Cover,
                Move::None,
            )),
        ];
        let look = Look::of(&seq, true);
        assert_eq!((look.w, look.h), (640, 360));
        let plan = [seg(0.0, 10.0)];
        let mut g = String::new();
        let all = (0.0, 10.0);
        overlays(&mut g, "0:v", all, &seq, &plan, 10.0, &media, &look);
        sound(&mut g, &seq, &plan, 10.0, &media, "1:a", None);
        assert!(g.contains("amovie='m.mp3':loop=0"), "{g}");
        assert!(g.contains("sidechaincompress"), "{g}");
        assert!(g.contains("[0:v][o0]overlay=x=64:y=36"), "{g}");
        assert!(g.contains("fade=t=in:st=0:d=0.300:alpha=1"), "{g}");
        assert!(g.ends_with("[aout]"), "{g}");
    }
}
