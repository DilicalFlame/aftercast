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

use ac_post::{Ctx, tool};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::edit::{self, Seg};

pub const FILE: &str = "ai/timeline.json";
/// The low resolution render to watch while editing.
pub const PREVIEW: &str = "derived/seq/preview.mp4";
/// How far a moving picture zooms over its time on screen.
const ZOOM: f64 = 0.12;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Sequence {
    #[serde(default = "size")]
    pub size: [u32; 2],
    #[serde(default = "fps")]
    pub fps: f64,
    #[serde(default = "tracks")]
    pub tracks: Vec<Track>,
    #[serde(default)]
    pub clips: Vec<Clip>,
}

impl Default for Sequence {
    fn default() -> Self {
        Self {
            size: size(),
            fps: fps(),
            tracks: tracks(),
            clips: Vec::new(),
        }
    }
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
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TrackKind {
    Video,
    Audio,
}

/// The tracks a new timeline has. The voice is the edit itself, under all of them.
fn tracks() -> Vec<Track> {
    let t = |id: &str, kind, name: &str| Track {
        id: id.into(),
        kind,
        name: name.into(),
        off: false,
        lock: false,
    };
    vec![
        t("v2", TrackKind::Video, "Overlays"),
        t("v1", TrackKind::Video, "Scenes"),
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
    /// Played again from the start when it runs out (music under a long stretch).
    #[serde(default, rename = "loop", skip_serializing_if = "std::ops::Not::not")]
    pub repeat: bool,
    /// Quieter while the voice speaks.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub duck: bool,
    /// The storyboard's scene it was made for.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scene: Option<u32>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub label: String,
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
            fade_in: 0.0,
            fade_out: 0.0,
            place: None,
            opacity: 1.0,
            repeat: false,
            duck: false,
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
    match fs::read_to_string(&path) {
        Ok(text) => serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display())),
        Err(_) => Ok(Sequence::default()),
    }
}

pub fn save(dir: &Path, seq: &Sequence) -> Result<()> {
    let path = dir.join(FILE);
    fs::create_dir_all(path.parent().expect("has a parent")).map_err(|e| e.to_string())?;
    let text = serde_json::to_string_pretty(seq).map_err(|e| e.to_string())?;
    fs::write(&path, text).map_err(|e| format!("{}: {e}", path.display()))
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
fn shots(seq: &Sequence, track: &str, plan: &[Seg], length: f64) -> Vec<Shot> {
    let frame = 1.0 / seq.fps;
    let mut placed: Vec<(f64, f64, usize)> = seq
        .clips
        .iter()
        .enumerate()
        .filter(|(_, c)| c.track == track)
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
            fps: seq.fps.min(25.0),
            draft,
        }
    }

    /// A moving picture is drawn larger first, so the zoom glides (zoompan steps in whole
    /// pixels).
    fn over(&self) -> u32 {
        if self.draft { 1 } else { 2 }
    }

    fn codec(&self) -> Vec<String> {
        let crf = if self.draft { "30" } else { "18" };
        let preset = if self.draft { "veryfast" } else { "medium" };
        [
            "-c:v", "libx264", "-preset", preset, "-crf", crf, "-pix_fmt", "yuv420p",
        ]
        .map(String::from)
        .to_vec()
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
    let (bw, bh) = (w * k, h * k);
    let fitted = match fit {
        Fit::Cover => {
            format!("scale={bw}:{bh}:force_original_aspect_ratio=increase,crop={bw}:{bh}")
        }
        Fit::Contain => format!(
            "split[a{n}][b{n}];[a{n}]scale={bw}:{bh}:force_original_aspect_ratio=increase,crop={bw}:{bh},boxblur=24:2[g{n}];[b{n}]scale={bw}:{bh}:force_original_aspect_ratio=decrease[f{n}];[g{n}][f{n}]overlay=(W-w)/2:(H-h)/2"
        ),
    };
    let mv = moving(*motion, w0, span, fps, w, h);
    Part {
        args,
        chain: format!(
            "[{n}:v]fps={fps},{fitted}{mv},setsar=1,format=yuv420p,tpad=stop_mode=clone:stop_duration={d},trim=duration={d},setpts=PTS-STARTPTS[p{n}]"
        ),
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

/// The frame a second of the edit falls on.
fn frame_of(t: f64, fps: f64) -> u64 {
    (t * fps).round().max(0.0) as u64
}

/// The scenes track as one silent video of the edit's length, in `dir`: a file a shot,
/// each starting with the transition into it, joined without encoding again. A shot that
/// did not change is not made again.
#[allow(clippy::too_many_arguments)]
fn scenes(
    ctx: &mut Ctx,
    shots: &[Shot],
    media: &[Option<(Media, Fit, Move)>],
    base: Option<&Path>,
    look: &Look,
    dir: &Path,
) -> Result<PathBuf> {
    fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let fps = look.fps;
    let mut list = String::new();
    let mut made = Vec::new();
    let of = shots.len();
    for (k, shot) in shots.iter().enumerate() {
        if ctx.stopping() {
            return Err(tool::STOPPED.into());
        }
        ctx.set_progress(k as f64 / of as f64 * 0.5);
        let frames = frame_of(shot.to, fps).saturating_sub(frame_of(shot.from, fps));
        if frames == 0 {
            continue;
        }
        let len = frames as f64 / fps;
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
        let mut parts = vec![part(shot, mine(shot), base, 0.0, len, span, look, 0)];
        let mut graph = parts[0].chain.clone();
        if let (Some((x, d)), Some(prev)) = (shot.into, k.checked_sub(1).map(|j| &shots[j])) {
            let pspan = prev.to - prev.from + d;
            parts.push(part(
                prev,
                mine(prev),
                base,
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
        let last = if shot.into.is_some() && k > 0 {
            "[p0x]"
        } else {
            "[p0]"
        };
        let key = format!(
            "{w}x{h}@{fps} {frames} {graph} {}",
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
        if !file.exists() {
            let part_file = dir.join(format!("{name}.part.mp4"));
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
            args.extend(look.codec().into_iter().map(OsString::from));
            args.extend([
                "-g".into(),
                fps.round().to_string().into(),
                "-r".into(),
                fps.to_string().into(),
                "-frames:v".into(),
                frames.to_string().into(),
                "-an".into(),
                part_file.clone().into(),
            ]);
            tool::ffmpeg(ctx, args, 0.0)?;
            fs::rename(&part_file, &file).map_err(|e| e.to_string())?;
        }
        let _ = writeln!(list, "file '{name}'");
        made.push(name);
    }
    // Shots no longer on the timeline leave the cache.
    for e in fs::read_dir(dir).into_iter().flatten().flatten() {
        let n = e.file_name().to_string_lossy().into_owned();
        if n.ends_with(".mp4") && n != "scenes.mp4" && !made.contains(&n) {
            let _ = fs::remove_file(e.path());
        }
    }
    fs::write(dir.join("list.txt"), list).map_err(|e| e.to_string())?;
    let out = dir.join("scenes.mp4");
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
    Ok(out)
}

/// The filter graph that lays the overlays over the scenes (`[0:v]`) and mixes the sounds
/// under the voice (`[1:a]`), to `[vout]` and `[aout]`.
fn compose(
    seq: &Sequence,
    plan: &[Seg],
    length: f64,
    media: &[Option<(Media, Fit, Move)>],
    look: &Look,
) -> String {
    let (w, h, fps) = (look.w, look.h, look.fps);
    let mut g = String::new();
    let mut v = "0:v".to_owned();
    let video: Vec<&Track> = seq
        .tracks
        .iter()
        .filter(|t| t.kind == TrackKind::Video && !t.off)
        .collect();
    // The track nearest the bottom of the list is the scenes track; the ones above it lie over it.
    let over: Vec<&str> = video.iter().rev().skip(1).map(|t| t.id.as_str()).collect();
    let mut n = 0;
    for track in &over {
        for (i, c) in seq
            .clips
            .iter()
            .enumerate()
            .filter(|(_, c)| c.track == *track)
        {
            let Some((m, _, _)) = &media[i] else { continue };
            let (a, b) = (edit_at(plan, c.start), edit_at(plan, c.end).min(length));
            let dur = b - a;
            if dur < 1.0 / fps {
                continue;
            }
            let src = match m.kind {
                MediaKind::Image => format!(
                    "movie={},loop=loop=-1:size=1,settb=1/{fps},setpts=N/{fps}/TB",
                    quoted(&m.path)
                ),
                MediaKind::Gif => format!("movie={}:loop=0,fps={fps}", quoted(&m.path)),
                _ => format!(
                    "movie={}:seek_point={:.3},fps={fps},setpts=PTS-STARTPTS",
                    quoted(&m.path),
                    m.from
                ),
            };
            let [px, py, pw, ph] = c.place.unwrap_or([0.0, 0.0, 1.0, 1.0]);
            let bw = ((pw * f64::from(w) / 2.0).round() as u32).max(1) * 2;
            let size = if ph > 0.0 {
                let bh = ((ph * f64::from(h) / 2.0).round() as u32).max(1) * 2;
                format!("scale={bw}:{bh}:force_original_aspect_ratio=increase,crop={bw}:{bh}")
            } else {
                format!("scale={bw}:-2")
            };
            let fi = c.fade_in.min(dur / 2.0);
            let fo = c.fade_out.min(dur / 2.0);
            let mut fades = String::new();
            if c.opacity < 1.0 {
                let _ = write!(fades, ",colorchannelmixer=aa={:.3}", c.opacity.max(0.0));
            }
            if fi > 0.0 {
                let _ = write!(fades, ",fade=t=in:st=0:d={fi:.3}:alpha=1");
            }
            if fo > 0.0 {
                let _ = write!(fades, ",fade=t=out:st={:.3}:d={fo:.3}:alpha=1", dur - fo);
            }
            let _ = writeln!(
                g,
                "{src},tpad=stop_mode=clone:stop_duration={dur:.3},trim=duration={dur:.3},{size},format=yuva420p{fades},setpts=PTS+{a:.4}/TB[o{n}];\n[{v}][o{n}]overlay=x={x}:y={y}:eof_action=pass[v{n}];",
                x = (px * f64::from(w)).round(),
                y = (py * f64::from(h)).round(),
            );
            v = format!("v{n}");
            n += 1;
        }
    }
    let _ = writeln!(g, "[{v}]format=yuv420p[vout];");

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
            let label = format!("s{}", plain.len() + ducked.len());
            let _ = writeln!(
                g,
                "amovie={}{},atrim=start={:.3}:duration={dur:.3},asetpts=PTS-STARTPTS,aresample=48000,aformat=channel_layouts=stereo,volume={:.3},afade=t=in:d={fi:.3},afade=t=out:st={:.3}:d={fo:.3},adelay={ms}:all=1[{label}];",
                quoted(&m.path),
                if c.repeat { ":loop=0" } else { "" },
                m.from,
                c.gain.max(0.0),
                dur - fo,
            );
            if c.duck {
                ducked.push(label)
            } else {
                plain.push(label)
            }
        }
    }
    let voice = if ducked.is_empty() {
        "[1:a]aresample=48000,aformat=channel_layouts=stereo[voice];".to_owned()
    } else {
        "[1:a]aresample=48000,aformat=channel_layouts=stereo,asplit=2[voice][key];".to_owned()
    };
    let _ = writeln!(g, "{voice}");
    let mut mix = vec!["[voice]".to_owned()];
    if !ducked.is_empty() {
        let ins: String = ducked.iter().map(|l| format!("[{l}]")).collect();
        let _ = writeln!(
            g,
            "{ins}amix=inputs={}:normalize=0[bed];\n[bed][key]sidechaincompress=threshold=0.03:ratio=6:attack=40:release=500[ducked];",
            ducked.len()
        );
        mix.push("[ducked]".into());
    }
    mix.extend(plain.iter().map(|l| format!("[{l}]")));
    let _ = write!(
        g,
        "{}amix=inputs={}:normalize=0:duration=first,alimiter=limit=0.95[aout]",
        mix.concat(),
        mix.len()
    );
    g
}

/// Where the timeline's export goes: beside the edit's own file, `<name>-video.mp4`.
pub fn out_path(ctx: &Ctx) -> PathBuf {
    let edit = edit::out_path(ctx);
    let stem = edit.file_stem().unwrap_or_default().to_string_lossy();
    edit.with_file_name(format!("{stem}-video.mp4"))
}

/// Renders the timeline over the edit: low resolution to [`PREVIEW`] when `draft`, else at
/// its full size to [`out_path`]. `resolve` finds what each clip plays; a clip it cannot
/// find is left out and named in what is returned.
pub fn render(
    ctx: &mut Ctx,
    draft: bool,
    resolve: &dyn Fn(&Clip) -> Option<Media>,
) -> Result<(PathBuf, Vec<String>)> {
    let seq = load(&ctx.dir)?;
    // The voice: the edit as it stands.
    let voice = if edit::out_stale(ctx) {
        edit::render(ctx)?
    } else {
        edit::out_path(ctx)
    };
    let plan = edit::plan_for(ctx)?;
    let length = edit::length(&plan);
    let picture = ctx.master()?.width > 0;
    let look = Look::of(&seq, draft);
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
            let m = resolve(c);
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
    ctx.begin_task("scenes", ctx.derived("logs/seq.log"));
    let made = scenes(
        ctx,
        &shots,
        &media,
        picture.then_some(voice.as_path()),
        &look,
        &cache,
    );
    ctx.end();
    let scenes_file = made?;

    let out = if draft {
        ctx.dir.join(PREVIEW)
    } else {
        out_path(ctx)
    };
    fs::create_dir_all(out.parent().expect("has a parent")).map_err(|e| e.to_string())?;
    let graph = compose(&seq, &plan, length, &media, &look);
    let filter = ctx.derived("seq/compose.filter");
    fs::write(&filter, graph).map_err(|e| e.to_string())?;
    let part = out.with_extension("part.mp4");
    let mut args: Vec<OsString> = vec![
        "-i".into(),
        scenes_file.into(),
        "-i".into(),
        voice.into(),
        "-/filter_complex".into(),
        filter.into(),
        "-map".into(),
        "[vout]".into(),
        "-map".into(),
        "[aout]".into(),
    ];
    if draft {
        args.extend(look.codec().into_iter().map(OsString::from));
    } else {
        args.extend(crate::video_codec(ctx).into_iter().map(OsString::from));
    }
    args.extend(
        [
            "-r",
            &look.fps.to_string(),
            "-c:a",
            "aac",
            "-b:a",
            if draft { "128k" } else { "192k" },
            "-t",
            &format!("{length:.3}"),
            "-movflags",
            "+faststart",
        ]
        .map(OsString::from),
    );
    args.push(part.clone().into());
    ctx.begin_task(
        if draft { "preview" } else { "export" },
        ctx.derived("logs/seq.log"),
    );
    let r = tool::ffmpeg(ctx, args, length);
    ctx.end();
    if let Err(e) = r {
        let _ = fs::remove_file(&part);
        return Err(e);
    }
    fs::rename(&part, &out).map_err(|e| format!("{}: {e}", out.display()))?;
    Ok((out, missing))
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
    fn edit_time_skips_what_was_cut() {
        let plan = [seg(0.0, 10.0), seg(20.0, 30.0)];
        assert_eq!(edit_at(&plan, 5.0), 5.0);
        assert_eq!(edit_at(&plan, 15.0), 10.0);
        assert_eq!(edit_at(&plan, 25.0), 15.0);
        assert_eq!(edit_at(&plan, 99.0), 20.0);
    }

    #[test]
    fn shots_fill_the_edit_end_to_end() {
        let mut seq = Sequence::default();
        let mut a = Clip::new("a", "v1", 2.0, 6.0);
        a.into = Some("whip-left".into());
        let mut b = Clip::new("b", "v1", 5.0, 9.0); // overlaps a: starts where a ends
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
        let g = compose(&seq, &[seg(0.0, 10.0)], 10.0, &media, &look);
        assert!(g.contains("amovie='m.mp3':loop=0"), "{g}");
        assert!(g.contains("sidechaincompress"), "{g}");
        assert!(g.contains("[0:v][o0]overlay=x=64:y=36"), "{g}");
        assert!(g.contains("fade=t=in:st=0:d=0.300:alpha=1"), "{g}");
        assert!(g.ends_with("[aout]"), "{g}");
    }
}
