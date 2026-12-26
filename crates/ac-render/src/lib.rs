//! Rendering (specs/12-ai-handoff-and-render.md): validates `ai/suggestions.json`, snaps its
//! ranges to word edges and pads them, and cuts each item from the master with ffmpeg,
//! with captions and a keystroke overlay.

pub mod draw;
pub mod edit;
pub mod font;
pub mod seq;
pub mod spell;
mod subs;

use std::collections::HashSet;
use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use ac_core::config::{self, Captions, Encoder, KeysOverlay};
use ac_post::{Ctx, SegmentKind, Segments, Word, Words, overlap, read_json, tool, write_json};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

pub type Result<T> = std::result::Result<T, String>;

/// A short longer than this is an error, whatever `short_max_s` says.
const SHORT_HARD_MAX_S: f64 = 180.0;
/// How far a range edge moves to meet a word edge.
const SNAP_S: f64 = 0.3;
/// Share of dead air in an item that earns a warning.
const DEAD_WARN: f64 = 0.3;
/// Ranges faster than this are muted and get no captions.
pub const MUTE_ABOVE: f64 = 4.0;

const VIDEO: &str = "clip.mp4";
/// What an item of an audio-only master (a podcast, a voice-over) renders to.
const AUDIO: &str = "clip.m4a";
/// The words to paste when the video is uploaded: title, description, tags.
const UPLOAD: &str = "upload.txt";
const OUTPUTS: [&str; 10] = [
    UPLOAD,
    "captions.ass",
    VIDEO,
    AUDIO,
    "keys.mov",
    "keys.ass",
    "captions.srt",
    "thumb.jpg",
    "meta.json",
    "render.log",
];

/// `ai/suggestions.json` (schemas/suggestions.schema.json).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Suggestions {
    pub schema_version: u32,
    pub session: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub generated_by: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub generated_at: Option<String>,
    pub items: Vec<Item>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Short,
    Clip,
    Topic,
    Compilation,
    /// The whole recording as the edit leaves it: see [`with_full`].
    Full,
}

impl Kind {
    pub fn name(self) -> &'static str {
        match self {
            Self::Short => "short",
            Self::Clip => "clip",
            Self::Topic => "topic",
            Self::Compilation => "compilation",
            Self::Full => "full",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Item {
    pub id: String,
    pub kind: Kind,
    pub title: String,
    pub slug: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hook: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
    pub ranges: Vec<Range>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub evidence: Vec<String>,
    #[serde(default = "yes")]
    pub keys_overlay: bool,
    #[serde(default = "yes")]
    pub captions: bool,
    /// How burned-in captions look; plain when none is named.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub caption_skin: Option<Skin>,
    /// How the word being said stands out in burned-in captions; not at all when none is named.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub caption_highlight: Option<Highlight>,
    /// Where burned-in captions sit; at the bottom when none is named.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub caption_place: Option<Place>,
    /// The most words a burned-in caption shows at once; as many as fit when none is named.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub caption_words: Option<u8>,
    /// Where burned-in captions were put by hand, their size and typeface.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub caption_tune: Option<subs::Tune>,
    /// The same for the keys pressed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub keys_tune: Option<subs::Tune>,
    /// How the keys pressed look; boxed when none is named.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub keys_skin: Option<KeysSkin>,
    /// The corner the keys pressed sit in; bottom left when none is named.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub keys_place: Option<Corner>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub confidence: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notes: Option<String>,
    /// Exported upright (1080x1920) for phones; none: as wide as the recording.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vertical: Option<Vertical>,
}

/// How a wide picture becomes an upright one.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Vertical {
    /// Where the upright window sits across the picture: 0 at its left edge, 1 at its right.
    #[serde(default = "half")]
    pub x: f64,
    /// The whole picture, small, over a blurred fill of itself; `x` is not used.
    #[serde(default)]
    pub fit: bool,
    /// Parts of the picture placed in the upright frame, the first at the bottom of the
    /// stack; with any, `x` and `fit` are not used.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub layers: Vec<Layer>,
    /// The layers are kept but not used: `x` or `fit` frames it for now.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub plain: bool,
    /// The framing is kept but not used: the video is wide for now.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub off: bool,
}

/// A look for burned-in captions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Skin {
    /// White with a thin outline, small, at the bottom.
    Plain,
    /// On a dark box.
    Box,
    /// Large and bold with a heavy outline, higher up: for shorts.
    Big,
    /// As big, in yellow.
    Yellow,
    /// As big with the word being said in yellow: the old name of big with a highlight.
    Words,
}

/// How the word being said stands out in a caption.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Highlight {
    /// In another colour.
    Colour,
    /// Dark on a bright box.
    Box,
    /// Larger than the rest.
    Pop,
    Underline,
}

/// Where captions sit in the frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Place {
    Top,
    Middle,
    #[default]
    Bottom,
}

/// How the keys pressed look.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum KeysSkin {
    /// On boxes, shortcuts in the accent colour.
    #[default]
    Boxed,
    /// Outlined letters, no boxes.
    Plain,
    /// As boxed, larger.
    Big,
}

/// The corner or edge the keys pressed sit at.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Corner {
    #[default]
    BottomLeft,
    Bottom,
    BottomRight,
    TopLeft,
    Top,
    TopRight,
    Left,
    Middle,
    Right,
}

/// What is burned over a video, in its own time, for the editor to show on its preview.
#[derive(Debug, Serialize)]
pub struct Burned {
    /// `[start, end, text]` of every caption.
    pub captions: Vec<(f64, f64, String)>,
    /// `[start, text]` of every word, for the look that lights up the word being said.
    pub words: Vec<(f64, String)>,
    pub keys: Vec<subs::Line>,
}

/// The captions and keys of a checked video, as an export would burn them in.
pub fn burned(ctx: &Ctx, c: &Checked, tl: &Timeline) -> Burned {
    let captions = subs::captions(&tl.words, &c.cuts, c.item.caption_words)
        .into_iter()
        .map(|q| (q.start, q.end, q.text))
        .collect();
    let mut keys: Vec<(f64, ac_capture::keys::KeyRecord)> = ac_post::keys(ctx)
        .into_iter()
        .filter_map(|k| Some((ctx.rec(k.t)?, k)))
        .collect();
    keys.sort_by(|a, b| a.0.total_cmp(&b.0));
    Burned {
        captions,
        words: subs::said(&tl.words, &c.cuts),
        keys: subs::keys_lines(&keys, &c.cuts),
    }
}

/// The captions file an export of these cuts would write.
pub fn captions_srt(tl: &Timeline, cuts: &[Cut]) -> String {
    subs::srt(&subs::captions(&tl.words, cuts, None))
}

impl Item {
    /// How it is framed upright, when it is.
    pub fn upright(&self) -> Option<&Vertical> {
        self.vertical.as_ref().filter(|v| !v.off)
    }

    /// How stretch `i` is framed upright, and the layers it is framed with: its own when it
    /// has them, else the video's that show in it (all but those picked for other stretches).
    /// With none of them showing it is the plain frame.
    pub fn framing(&self, i: usize) -> Option<(Vertical, Vec<Layer>)> {
        let v = self.upright()?;
        let Some(r) = self.ranges.get(i).filter(|r| r.layers.is_empty()) else {
            let own = self.ranges.get(i).map_or(Vec::new(), |r| r.layers.clone());
            return Some((v.clone(), own));
        };
        let shown: Vec<Layer> = v
            .layers
            .iter()
            .filter(|l| !l.picked || r.with.contains(&l.id))
            .cloned()
            .collect();
        let plain = v.plain || (shown.is_empty() && !v.layers.is_empty());
        Some((Vertical { plain, ..v.clone() }, shown))
    }
}

/// A part of the picture, and where it sits in the upright frame.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Layer {
    /// What it is, for whoever reads the file: `screen`, `camera`.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    /// The part of the recording's picture, as fractions of its width and height.
    pub from: Rect,
    /// Where it goes in the upright frame, as fractions of that. The part fills it: what
    /// does not fit its shape is cropped evenly from both sides.
    pub to: Rect,
    /// The part of the picture at the end of the stretch, when the layer moves: the view
    /// glides from `from` to this (a smaller part zooms in, a shifted one pans).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end: Option<Rect>,
    /// Points of the movement between the start and the end of the stretch, each the part
    /// of the picture at that moment. Without `end` the last one is held to the end.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub keys: Vec<Key>,
    /// Shown only here: where another layer's part of the picture covers this one's, it is
    /// painted over there (the camera, which sits on the screen, is not seen twice).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub only: bool,
    /// What a stretch names the layer by in its `with`; 0: none names it.
    #[serde(default, skip_serializing_if = "is_none")]
    pub id: u32,
    /// Shown only in the stretches that name it in their `with`; else in every stretch.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub picked: bool,
    /// Turned, in degrees clockwise, about the middle of its place.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub rotate: f64,
    /// Lighter or darker: -1 is black, 0 as it is, 1 white.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub bright: f64,
    /// How much colour: 0 is grey, 1 as it is, 2 twice as strong.
    #[serde(default = "one", skip_serializing_if = "is_one")]
    pub sat: f64,
    /// Blurred, by this many pixels of the 1080 wide frame.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub blur: f64,
    /// Seconds over which it appears as the stretch begins, and goes as it ends.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub fade_in: f64,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub fade_out: f64,
}

fn is_none(v: &u32) -> bool {
    *v == 0
}

fn is_zero(v: &f64) -> bool {
    *v == 0.0
}

fn is_one(v: &f64) -> bool {
    *v == 1.0
}

/// How a layer comes to a point of its movement from the one before.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Ease {
    /// Slow away, slow in.
    #[default]
    Smooth,
    /// At one speed.
    Linear,
    /// Slow away, fast in.
    In,
    /// Fast away, slow in.
    Out,
    /// Not moving until then: a jump.
    Cut,
}

impl Ease {
    /// How far along at `u` (0 to 1) of the way in time.
    fn at(self, u: f64) -> f64 {
        match self {
            Self::Smooth => u * u * (3.0 - 2.0 * u),
            Self::Linear => u,
            Self::In => u * u,
            Self::Out => u * (2.0 - u),
            Self::Cut => 0.0,
        }
    }

    /// How far along, in ffmpeg's terms, at `u` (0 to 1) of the way in time.
    fn of(self, u: &str) -> String {
        match self {
            Self::Smooth => format!("{u}*{u}*(3-2*{u})"),
            Self::Linear => u.to_owned(),
            Self::In => format!("{u}*{u}"),
            Self::Out => format!("{u}*(2-{u})"),
            Self::Cut => "0".into(),
        }
    }
}

/// A point of a layer's movement. What it does not say stays as it was at the point before.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Key {
    /// When, as a fraction of the stretch: above 0, up to 1 (its end).
    pub at: f64,
    /// The part of the picture then.
    pub from: Rect,
    /// Its place in the frame then: the layer moves or changes size in the frame. Keep it
    /// in the shape of the layer's `to`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to: Option<Rect>,
    /// How it comes here from the point before.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ease: Option<Ease>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rotate: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bright: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sat: Option<f64>,
}

/// A layer at a moment of a stretch.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Point {
    at: f64,
    from: Rect,
    to: Rect,
    ease: Ease,
    rotate: f64,
    bright: f64,
    sat: f64,
}

impl Layer {
    /// The layer as it is at `p` (0 to 1) of a stretch, standing still: for one frame of it.
    pub fn at(&self, p: f64) -> Layer {
        let path = self.path();
        let i = path.iter().rposition(|k| k.at <= p).unwrap_or(0);
        let (a, b) = (path[i], path.get(i + 1).copied().unwrap_or(path[i]));
        let e = b
            .ease
            .at(((p - a.at) / (b.at - a.at).max(1e-6)).clamp(0.0, 1.0));
        let mix = |x: f64, y: f64| x + (y - x) * e;
        let rect = |x: Rect, y: Rect| Rect {
            x: mix(x.x, y.x),
            y: mix(x.y, y.y),
            w: mix(x.w, y.w),
            h: mix(x.h, y.h),
        };
        Layer {
            from: rect(a.from, b.from),
            to: rect(a.to, b.to),
            end: None,
            keys: Vec::new(),
            rotate: mix(a.rotate, b.rotate),
            bright: mix(a.bright, b.bright),
            sat: mix(a.sat, b.sat),
            fade_in: 0.0,
            fade_out: 0.0,
            ..self.clone()
        }
    }

    /// The layer over a stretch, point by point; the first is at 0.
    fn path(&self) -> Vec<Point> {
        let mut keys: Vec<&Key> = self
            .keys
            .iter()
            .filter(|k| k.at > 0.0 && k.at <= 1.0)
            .collect();
        keys.sort_by(|a, b| a.at.total_cmp(&b.at));
        let mut last = Point {
            at: 0.0,
            from: self.from.clamped(),
            to: self.to.clamped(),
            ease: Ease::Smooth,
            rotate: self.rotate,
            bright: self.bright.clamp(-1.0, 1.0),
            sat: self.sat.clamp(0.0, 3.0),
        };
        let mut path = vec![last];
        for k in keys {
            last = Point {
                at: k.at,
                from: k.from.clamped(),
                to: k.to.map_or(last.to, Rect::clamped),
                ease: k.ease.unwrap_or_default(),
                rotate: k.rotate.unwrap_or(last.rotate),
                bright: k.bright.map_or(last.bright, |v| v.clamp(-1.0, 1.0)),
                sat: k.sat.map_or(last.sat, |v| v.clamp(0.0, 3.0)),
            };
            path.push(last);
        }
        // `end`: the short way to write a last point, for a layer with no point there.
        if let Some(e) = self.end.filter(|_| last.at < 1.0) {
            path.push(Point {
                at: 1.0,
                from: e.clamped(),
                ease: Ease::Smooth,
                ..last
            });
        }
        path
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

impl Rect {
    /// Inside the frame, and not empty.
    fn clamped(self) -> Self {
        let x = self.x.clamp(0.0, 0.98);
        let y = self.y.clamp(0.0, 0.98);
        Self {
            x,
            y,
            w: self.w.clamp(0.02, 1.0 - x),
            h: self.h.clamp(0.02, 1.0 - y),
        }
    }
}

/// The upright frame.
pub const UPRIGHT: (u32, u32) = (1080, 1920);

impl Vertical {
    /// The filters for one frame, from `[0:v]` to `[v]`: the layers (a stretch's own, or the
    /// video's) as they are at `p` of the stretch.
    pub fn still(&self, layers: &[Layer], p: f64, src: (u32, u32)) -> String {
        let base = if layers.is_empty() {
            &self.layers
        } else {
            layers
        };
        let now: Vec<Layer> = base.iter().map(|l| l.at(p)).collect();
        self.graph(&now, "0:v", "v", "s", src, 1.0, 30.0)
    }

    /// The filters from the wide picture `[inp]` to the upright `[out]`, with `tag` in the
    /// names of what lies between. `layers`: a stretch's own, in place of the video's.
    /// `src`: the size of the wide picture; `dur`: how long the stretch plays, for layers
    /// that move; `fps`: its frames a second.
    #[allow(clippy::too_many_arguments)]
    fn graph(
        &self,
        layers: &[Layer],
        inp: &str,
        out: &str,
        tag: &str,
        src: (u32, u32),
        dur: f64,
        fps: f64,
    ) -> String {
        let (w, h) = UPRIGHT;
        let layers = if self.plain {
            &[]
        } else if layers.is_empty() {
            &self.layers
        } else {
            layers
        };
        if !layers.is_empty() {
            let n = layers.len();
            let names: String = (0..n).map(|k| format!("[{tag}l{k}]")).collect();
            // The frame itself: a copy of the picture, painted black.
            let mut g = format!(
                "[{inp}]split={}[{tag}b]{names};[{tag}b]scale={w}:{h},drawbox=c=black:t=fill,setsar=1[{tag}c0]",
                n + 1
            );
            for (k, layer) in layers.iter().enumerate() {
                let f = layer.from.clamped();
                // What is only in other layers is painted over in this one's picture: a
                // strip from beside it, stretched across and blurred.
                // ponytail: a smear, good on a plain background; inpainting if it shows.
                let mut pic = format!("{tag}l{k}");
                for (j, other) in layers.iter().enumerate() {
                    if j == k || !other.only {
                        continue;
                    }
                    // All of it, wherever it moves.
                    let path = other.path();
                    let most =
                        |f: fn(&Rect) -> f64| path.iter().map(|p| f(&p.from)).fold(0.0, f64::max);
                    let least =
                        |f: fn(&Rect) -> f64| path.iter().map(|p| f(&p.from)).fold(1.0, f64::min);
                    let (sw, sh) = (f64::from(src.0), f64::from(src.1));
                    let px = |v: f64, side: f64| (v * side).round() as i64;
                    let (x, y) = (px(least(|r| r.x), sw), px(least(|r| r.y), sh));
                    let w = (px(most(|r| r.x + r.w), sw) - x).max(2);
                    let h = (px(most(|r| r.y + r.h), sh) - y).max(2);
                    let strip = if x >= 8 {
                        format!("crop=6:{h}:{}:{y}", x - 7)
                    } else if x + w + 8 <= i64::from(src.0) {
                        format!("crop=6:{h}:{}:{y}", x + w + 1)
                    } else if y >= 8 {
                        format!("crop={w}:6:{x}:{}", y - 7)
                    } else {
                        continue; // it is the whole picture: nothing beside it
                    };
                    let id = format!("{tag}{k}x{j}");
                    g.push_str(&format!(
                        ";[{pic}]split[{id}a][{id}s];[{id}s]{strip},scale={w}:{h},gblur=sigma=6[{id}f];[{id}a][{id}f]overlay={x}:{y}[{id}h]"
                    ));
                    pic = format!("{id}h");
                }
                let last = if k + 1 == n {
                    out.to_owned()
                } else {
                    format!("{tag}c{}", k + 1)
                };
                let path = layer.path();
                let dur = dur.max(0.04);
                // One number of the layer over time: from point to point, each reached in
                // its own way.
                let along_by = |pick: fn(&Point) -> f64, t: &str| {
                    let mut expr = format!("{:.4}", pick(&path[path.len() - 1]));
                    for pair in path.windows(2).rev() {
                        let (t0, t1) = (pair[0].at * dur, pair[1].at * dur);
                        let (a, b) = (pick(&pair[0]), pick(&pair[1]));
                        let u = format!("clip(({t}-{t0:.3})/{:.3},0,1)", (t1 - t0).max(0.04));
                        let seg = if a == b {
                            format!("{a:.4}")
                        } else {
                            format!("({a:.4}+({:.4})*{})", b - a, pair[1].ease.of(&u))
                        };
                        expr = format!("if(lt({t},{t1:.3}),{seg},{expr})");
                    }
                    expr
                };
                let along = |pick: fn(&Point) -> f64| along_by(pick, "t");
                let moves =
                    |pick: fn(&Point) -> f64| path.iter().any(|p| pick(p) != pick(&path[0]));
                let (fw_, fh_) = (f64::from(w), f64::from(h));
                // The picture of the layer is made at the largest its place gets.
                let even = |v: f64| ((v / 2.0).round() as u32 * 2).max(2);
                let most = |pick: fn(&Point) -> f64| path.iter().map(pick).fold(0.0, f64::max);
                let (dw, dh) = (even(most(|p| p.to.w) * fw_), even(most(|p| p.to.h) * fh_));
                if moves(|p| p.from.x)
                    || moves(|p| p.from.y)
                    || moves(|p| p.from.w)
                    || moves(|p| p.from.h)
                {
                    // The part of the picture that fills the place, frame by frame, to a
                    // fraction of a pixel: cut and scaled in whole pixels, a slow zoom
                    // shakes. `perspective` knows no time, only the count of frames.
                    let (sw, sh) = (f64::from(src.0), f64::from(src.1));
                    let now = format!("(in/{fps:.4})");
                    let (fx, fy) = (along_by(|p| p.from.x, &now), along_by(|p| p.from.y, &now));
                    let (fw, fh) = (along_by(|p| p.from.w, &now), along_by(|p| p.from.h, &now));
                    let z = format!("max({dw}/({fw}*{sw}),{dh}/({fh}*{sh}))");
                    let (rw, rh) = (format!("{dw}/{z}"), format!("{dh}/{z}"));
                    let at = |c: &str, len: &str, side: f64, r: &str| {
                        format!("clip(({c}+{len}/2)*{side}-{r}/2,0,{side}-{r})")
                    };
                    let (x, y) = (at(&fx, &fw, sw, &rw), at(&fy, &fh, sh, &rh));
                    g.push_str(&format!(
                        ";[{pic}]perspective=x0='{x}':y0='{y}':x1='{x}+{rw}':y1='{y}':x2='{x}':y2='{y}+{rh}':x3='{x}+{rw}':y3='{y}+{rh}':interpolation=cubic:eval=frame,scale={dw}:{dh},setsar=1",
                    ));
                } else {
                    g.push_str(&format!(
                        ";[{pic}]crop=iw*{:.4}:ih*{:.4}:iw*{:.4}:ih*{:.4},\
                         scale={dw}:{dh}:force_original_aspect_ratio=increase,crop={dw}:{dh},setsar=1",
                        f.w, f.h, f.x, f.y
                    ));
                }
                // What is done to it, in its place's own picture.
                if moves(|p| p.bright)
                    || moves(|p| p.sat)
                    || path[0].bright != 0.0
                    || path[0].sat != 1.0
                {
                    g.push_str(&format!(
                        ",eq=brightness='{}':saturation='{}':eval=frame",
                        along(|p| p.bright),
                        along(|p| p.sat)
                    ));
                }
                if layer.blur > 0.0 {
                    g.push_str(&format!(",gblur=sigma={:.2}", layer.blur.min(80.0)));
                }
                let turns = moves(|p| p.rotate) || path[0].rotate != 0.0;
                let (fade_in, fade_out) = (
                    layer.fade_in.clamp(0.0, dur),
                    layer.fade_out.clamp(0.0, dur),
                );
                if turns || fade_in > 0.0 || fade_out > 0.0 {
                    g.push_str(",format=yuva420p"); // what is behind it shows where it is not
                }
                if turns {
                    g.push_str(&format!(
                        ",rotate='({})*PI/180':c=black@0",
                        along(|p| p.rotate)
                    ));
                }
                if fade_in > 0.0 {
                    g.push_str(&format!(",fade=t=in:st=0:d={fade_in:.3}:alpha=1"));
                }
                if fade_out > 0.0 {
                    g.push_str(&format!(
                        ",fade=t=out:st={:.3}:d={fade_out:.3}:alpha=1",
                        dur - fade_out
                    ));
                }
                // Into the frame: where its place is, and as large, then.
                let t = path[0].to;
                if moves(|p| p.to.x) || moves(|p| p.to.y) || moves(|p| p.to.w) || moves(|p| p.to.h)
                {
                    g.push_str(&format!(
                        ",scale=w='2*trunc(({})*{fw_}/2)':h='2*trunc(({})*{fh_}/2)':eval=frame,setsar=1[{tag}p{k}];\
                         [{tag}c{k}][{tag}p{k}]overlay=x='({})*{fw_}':y='({})*{fh_}':eval=frame[{last}]",
                        along(|p| p.to.w),
                        along(|p| p.to.h),
                        along(|p| p.to.x),
                        along(|p| p.to.y),
                    ));
                } else {
                    g.push_str(&format!(
                        "[{tag}p{k}];[{tag}c{k}][{tag}p{k}]overlay={}:{}[{last}]",
                        (t.x * fw_).round(),
                        (t.y * fh_).round()
                    ));
                }
            }
            g
        } else if self.fit {
            format!(
                "[{inp}]split[{tag}f][{tag}b];[{tag}b]scale={w}:{h}:force_original_aspect_ratio=increase,\
                 crop={w}:{h},gblur=sigma=40[{tag}g];[{tag}f]scale={w}:-2[{tag}s];\
                 [{tag}g][{tag}s]overlay=(W-w)/2:(H-h)/2,setsar=1[{out}]"
            )
        } else {
            let x = self.x.clamp(0.0, 1.0);
            format!(
                "[{inp}]crop=ih*{w}/{h}:ih:(iw-ih*{w}/{h})*{x:.4}:0,scale={w}:{h},setsar=1[{out}]"
            )
        }
    }
}

fn half() -> f64 {
    0.5
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Range {
    pub start: f64,
    pub end: f64,
    #[serde(default = "one")]
    pub speed: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    /// This stretch's own layers in an upright video, in place of the video's.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub layers: Vec<Layer>,
    /// The ids of the video's picked layers that show in this stretch.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub with: Vec<u32>,
    /// Its start was set by ear: used as it is, not moved to a word's edge nor padded.
    #[serde(default, skip_serializing_if = "is_false")]
    pub exact_start: bool,
    /// The same for its end.
    #[serde(default, skip_serializing_if = "is_false")]
    pub exact_end: bool,
}

fn is_false(b: &bool) -> bool {
    !b
}

fn yes() -> bool {
    true
}

fn one() -> f64 {
    1.0
}

/// A range after snapping and padding, in master seconds.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Cut {
    pub start: f64,
    pub end: f64,
    pub speed: f64,
    /// The range as suggested.
    pub suggested: [f64; 2],
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
}

impl Cut {
    /// Length in the output.
    pub fn out_len(&self) -> f64 {
        (self.end - self.start) / self.speed
    }
}

/// What the renderer needs to know about the session's timeline.
pub struct Timeline {
    pub duration: f64,
    pub fps: f64,
    /// Every transcribed word, by start time.
    pub words: Vec<Word>,
    pub redacted: Vec<(f64, f64)>,
    pub dead: Vec<(f64, f64)>,
}

impl Timeline {
    pub fn load(ctx: &Ctx) -> Result<Self> {
        let master = ctx.master()?;
        let segments: Segments = read_json(&ctx.derived("segments.json"))
            .map_err(|e| format!("{e} (run aftercast post first)"))?;
        let of = |kind| {
            segments
                .segments
                .iter()
                .filter(|s| s.kind == kind)
                .map(|s| (s.start, s.end))
                .collect()
        };
        let mut words: Vec<Word> = read_json::<Words>(&ctx.derived("words.json"))
            .map(|w| w.segments.into_iter().flat_map(|s| s.words).collect())
            .unwrap_or_default();
        words.sort_by(|a, b| a.start.total_cmp(&b.start));
        Ok(Self {
            duration: master.duration_s + added_end(ctx),
            fps: master.fps,
            words,
            redacted: of(SegmentKind::Redacted),
            dead: of(SegmentKind::Dead),
        })
    }

    /// Snaps `r` to the nearest word edges within [`SNAP_S`], then pads it. Padding stops
    /// at the master's ends and at redacted segments.
    fn cut(&self, r: &Range, cfg: &config::Render) -> Cut {
        let snap = |t: f64, edge: fn(&Word) -> f64| {
            self.words
                .iter()
                .map(edge)
                .filter(|e| (e - t).abs() <= SNAP_S)
                .min_by(|a, b| (a - t).abs().total_cmp(&(b - t).abs()))
                .unwrap_or(t)
        };
        let start = snap(r.start, |w| w.start);
        let end = snap(r.end, |w| w.end);
        let lo = self
            .redacted
            .iter()
            .map(|&(_, e)| e)
            .filter(|&e| e <= start)
            .fold(0.0, f64::max);
        let hi = self
            .redacted
            .iter()
            .map(|&(s, _)| s)
            .filter(|&s| s >= end)
            .fold(self.duration, f64::min);
        // The padding is breath around the words, never a piece of the word before or
        // after: one cut out of the middle of a sentence stays out.
        let lo = self
            .words
            .iter()
            .map(|w| w.end)
            .filter(|&e| e <= start + 0.001)
            .fold(lo, f64::max);
        let hi = self
            .words
            .iter()
            .map(|w| w.start)
            .filter(|&s| s >= end - 0.001)
            .fold(hi, f64::min);
        // An edge set by ear is where the sound was heard to end: a word's times are only
        // near it.
        let from = if r.exact_start {
            r.start
        } else {
            (start - f64::from(cfg.pad_start_ms) / 1000.0).max(lo)
        };
        let to = if r.exact_end {
            r.end
        } else {
            (end + f64::from(cfg.pad_end_ms) / 1000.0).min(hi)
        };
        Cut {
            start: round_ms(from),
            end: round_ms(to),
            speed: r.speed,
            suggested: [r.start, r.end],
            label: r.label.clone(),
        }
    }
}

pub(crate) fn round_ms(s: f64) -> f64 {
    (s * 1000.0).round() / 1000.0
}

/// An item after validation: its cuts, warnings, and errors (an item with errors is not
/// rendered).
#[derive(Debug, Clone)]
pub struct Checked {
    pub item: Item,
    pub cuts: Vec<Cut>,
    pub warnings: Vec<String>,
    pub errors: Vec<String>,
}

impl Checked {
    pub fn out_len(&self) -> f64 {
        self.cuts.iter().map(Cut::out_len).sum()
    }
}

/// Validates every item (specs/12, "Validation").
pub fn check(s: &Suggestions, session: &str, tl: &Timeline, cfg: &config::Render) -> Vec<Checked> {
    let mut ids = HashSet::new();
    let mut slugs = HashSet::new();
    s.items
        .iter()
        .map(|item| {
            let mut errors = Vec::new();
            let mut warnings = Vec::new();
            if !ids.insert(item.id.as_str()) {
                errors.push(format!("duplicate id {}", item.id));
            }
            if !slugs.insert(item.slug.as_str()) {
                errors.push(format!("duplicate slug {}", item.slug));
            }
            if item.id.is_empty()
                || item.id.len() > 8
                || !item.id.chars().all(|c| c.is_ascii_alphanumeric())
            {
                errors.push("id must be 1 to 8 letters or digits".into());
            }
            let slug_ok = item.slug.len() <= 60
                && item.slug.split('-').all(|p| {
                    !p.is_empty()
                        && p.chars()
                            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
                });
            if !slug_ok {
                errors.push(format!(
                    "slug {:?} must be lowercase words joined by '-' (max 60)",
                    item.slug
                ));
            }
            if item.title.chars().count() > 100 {
                errors.push("title is longer than 100 characters".into());
            }
            if item.ranges.is_empty() {
                errors.push("no ranges".into());
            }
            let mut cuts = Vec::new();
            for (i, r) in item.ranges.iter().enumerate() {
                let n = i + 1;
                if let Some(other) = r.session.as_deref().filter(|o| *o != session) {
                    // ponytail: one session per render; open the other session's master when
                    // cross-session compilations are needed.
                    errors.push(format!(
                        "range {n}: other sessions ({other}) are not supported yet"
                    ));
                    continue;
                }
                if !(0.5..=16.0).contains(&r.speed) {
                    errors.push(format!("range {n}: speed {} is outside 0.5 to 16", r.speed));
                }
                if !(r.start >= 0.0 && r.start < r.end && r.end <= tl.duration + 0.001) {
                    errors.push(format!(
                        "range {n}: {:.3} to {:.3} is not a range inside the master (0 to {:.3})",
                        r.start, r.end, tl.duration
                    ));
                    continue;
                }
                if overlap(&tl.redacted, r.start, r.end) > 0.0 {
                    errors.push(format!(
                        "range {n}: {:.3} to {:.3} overlaps a redacted segment",
                        r.start, r.end
                    ));
                    continue;
                }
                cuts.push(tl.cut(r, cfg));
            }
            // Back-to-back ranges: padding would repeat footage, so they meet halfway.
            for i in 1..cuts.len() {
                let (prev, next) = (cuts[i - 1].suggested[1], cuts[i].suggested[0]);
                if cuts[i - 1].end > cuts[i].start && prev <= next {
                    let mid = round_ms((prev + next) / 2.0);
                    cuts[i - 1].end = mid;
                    cuts[i].start = mid;
                }
            }
            let total: f64 = cuts.iter().map(|c| c.end - c.start).sum();
            let dead: f64 = cuts.iter().map(|c| overlap(&tl.dead, c.start, c.end)).sum();
            if total > 0.0 && dead / total > DEAD_WARN {
                warnings.push(format!("{:.0}% of it is dead air", dead / total * 100.0));
            }
            let checked = Checked {
                item: item.clone(),
                cuts,
                warnings,
                errors,
            };
            let out = checked.out_len();
            let mut checked = checked;
            if item.kind == Kind::Short {
                if out > SHORT_HARD_MAX_S {
                    checked
                        .errors
                        .push(format!("short is {out:.1} s, over {SHORT_HARD_MAX_S} s"));
                } else if out > f64::from(cfg.short_max_s) {
                    checked.warnings.push(format!(
                        "short is {out:.1} s, over short_max_s ({})",
                        cfg.short_max_s
                    ));
                }
            }
            checked
        })
        .collect()
}

pub struct Options {
    /// Only these ids; empty = all.
    pub ids: Vec<String>,
    pub dry_run: bool,
    pub force: bool,
    pub keys: KeysOverlay,
    pub captions: Captions,
    /// What the timeline's clips play, by clip id: laid over a video cut from a recording
    /// with its own picture.
    pub media: std::collections::HashMap<String, seq::Media>,
    /// The made video in the stretches the chosen videos cut from, in place of the whole
    /// of it (see [`seq::slices`]).
    pub slices: Option<seq::Slices>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Outcome {
    /// `--dry-run`: valid, not rendered.
    Valid,
    Rendered {
        duration_s: f64,
    },
    UpToDate,
    Failed(String),
}

/// `upload.txt`: what is typed in where the video is uploaded, each under its name, to copy
/// from. Notes and the reasons it was picked are the owner's own and stay out.
fn upload_text(item: &Item) -> String {
    let tags: Vec<&str> = item.tags.iter().map(|t| t.trim()).collect();
    let hashtags: Vec<String> = tags
        .iter()
        .map(|t| format!("#{}", t.replace([' ', '-'], "")))
        .collect();
    let parts = [
        ("Title", item.title.trim().to_owned()),
        ("Hook", item.hook.as_deref().unwrap_or("").trim().to_owned()),
        (
            "Description",
            item.description.as_deref().unwrap_or("").trim().to_owned(),
        ),
        ("Tags", tags.join(", ")),
        ("Hashtags", hashtags.join(" ")),
    ];
    parts
        .iter()
        .filter(|(_, text)| !text.is_empty())
        .map(|(name, text)| {
            format!(
                "{name}
{text}
"
            )
        })
        .collect::<Vec<_>>()
        .join(
            "
",
        )
}

/// `meta.json` of a rendered item.
#[derive(Debug, Serialize, Deserialize)]
pub struct Meta {
    pub item: Item,
    pub ranges: Vec<Cut>,
    pub outputs: Vec<String>,
    pub input_hash: String,
    pub keys_overlay: String,
    pub captions: String,
    pub commands: Vec<String>,
    pub expected_duration_s: f64,
    pub duration_s: f64,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub warnings: Vec<String>,
    /// The timeline that was laid over it (see [`seq::added`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timeline: Option<String>,
}

/// Validates the suggestions and renders the selected items. A failing item does not stop
/// the others.
/// Stretches framed with layers of their own, as videos were once kept, become the video's
/// layers picked for those stretches: one list of layers, each in every stretch or in those
/// that name it. What each stretch shows stays as it was.
pub fn one_framing(list: &mut Suggestions) {
    for item in &mut list.items {
        let Some(v) = item.vertical.as_mut() else {
            continue;
        };
        if item.ranges.iter().all(|r| r.layers.is_empty()) {
            continue;
        }
        let bare = |l: &Layer| Layer {
            id: 0,
            picked: false,
            ..l.clone()
        };
        let mut next = v.layers.iter().map(|l| l.id).max().unwrap_or(0);
        // The video's own layers were in the stretches without layers of their own.
        for l in v.layers.iter_mut().filter(|l| !l.picked) {
            next += 1;
            (l.id, l.picked) = (next, true);
            for r in item.ranges.iter_mut().filter(|r| r.layers.is_empty()) {
                r.with.push(l.id);
            }
        }
        for r in item.ranges.iter_mut().filter(|r| !r.layers.is_empty()) {
            r.with.clear();
            for own in std::mem::take(&mut r.layers) {
                // The same as one the video has: that one, in this stretch too.
                let same = v.layers.iter().find(|l| bare(l) == bare(&own));
                let id = same.map(|l| l.id).unwrap_or_else(|| {
                    next += 1;
                    // Beside its namesake: a layer keeps its height in the stack.
                    let at = v.layers.iter().rposition(|l| l.name == own.name);
                    v.layers.insert(
                        at.map_or(v.layers.len(), |a| a + 1),
                        Layer {
                            id: next,
                            picked: true,
                            ..own
                        },
                    );
                    next
                });
                r.with.push(id);
            }
        }
        // No stretch names it any more.
        v.layers
            .retain(|l| !l.picked || item.ranges.iter().any(|r| r.with.contains(&l.id)));
        // In every stretch after all: no need to be picked.
        for l in &mut v.layers {
            if item.ranges.iter().all(|r| r.with.contains(&l.id)) {
                l.picked = false;
                for r in &mut item.ranges {
                    r.with.retain(|id| *id != l.id);
                }
            }
        }
    }
}

/// What a video made from the timeline goes on for past the recording's end.
fn added_end(ctx: &Ctx) -> f64 {
    let sound_only = ctx.master().is_ok_and(|m| m.width == 0);
    if sound_only {
        seq::load(&ctx.dir).map_or(0.0, |s| s.tail)
    } else {
        0.0
    }
}

/// The id of the full video.
pub const FULL: &str = "full";

/// The stretches the edit keeps of the recording, to the hundredth of a second: the ranges
/// of the full video. None before the project has lines.
pub fn full_plan(ctx: &Ctx) -> Option<Vec<edit::Seg>> {
    let cuts = edit::load(&ctx.dir).ok()?;
    let lines: edit::Chunks = read_json(&ctx.derived("chunks.json")).ok()?;
    let hundredth = |t: f64| (t * 100.0).round() / 100.0;
    let length = edit::duration(ctx).ok()?;
    let mut plan = edit::plan(&cuts, &lines.chunks, length);
    for s in &mut plan {
        // Rounded, but never past the recording's end (507.7376 is not 507.74).
        (s.start, s.end) = (hundredth(s.start), hundredth(s.end).min(length));
    }
    plan.retain(|s| s.end - s.start >= 0.01);
    Some(seq::with_tail(plan, hundredth(length), added_end(ctx)))
}

/// Puts the full video first in `list`: the recording as the edit leaves it, every stretch
/// the edit keeps a range taken as it is. Its looks and text are its own and stay as they
/// were kept; its ranges are always the edit's, so a cut in one is a cut in the other.
// ponytail: the edit's silenced parts and loudness are not in a video's export yet, only in
// the edit's own; carry them into `graph` when the full video is exported for good.
pub fn with_full(ctx: &Ctx, list: &mut Suggestions) {
    let Some(plan) = full_plan(ctx) else { return };
    let was = list
        .items
        .iter()
        .position(|i| i.kind == Kind::Full)
        .map(|i| list.items.remove(i));
    let old = was.as_ref().map(|i| i.ranges.clone()).unwrap_or_default();
    let ranges = plan
        .iter()
        .map(|s| {
            let mid = (s.start + s.end) / 2.0;
            let was = old.iter().find(|r| mid >= r.start && mid < r.end);
            Range {
                start: s.start,
                end: s.end,
                speed: s.speed,
                session: None,
                label: None,
                // A stretch framed on its own stays so while the edit still keeps its middle.
                layers: was.map(|r| r.layers.clone()).unwrap_or_default(),
                with: was.map(|r| r.with.clone()).unwrap_or_default(),
                exact_start: true,
                exact_end: true,
            }
        })
        .collect();
    let mut item = was.unwrap_or_else(|| {
        let title = ctx.session.meta.title_at_start.clone().unwrap_or_default();
        serde_json::from_value(serde_json::json!({
            "id": FULL, "kind": "full", "slug": FULL, "ranges": [],
            "title": if title.trim().is_empty() { "Full video" } else { title.trim() },
        }))
        .expect("an item")
    });
    item.ranges = ranges;
    list.items.insert(0, item);
}

pub fn run(ctx: &mut Ctx, opts: &Options) -> Result<Vec<(Checked, Outcome)>> {
    let path = ctx.dir.join("ai/suggestions.json");
    let mut suggestions: Suggestions = read_json(&path)?;
    with_full(ctx, &mut suggestions);
    one_framing(&mut suggestions);
    if suggestions.schema_version != 1 {
        return Err(format!(
            "{}: schema_version {} (expected 1)",
            path.display(),
            suggestions.schema_version
        ));
    }
    if let Some(id) = opts
        .ids
        .iter()
        .find(|id| !suggestions.items.iter().any(|i| &i.id == *id))
    {
        return Err(format!("no item {id} in {}", path.display()));
    }
    let tl = Timeline::load(ctx)?;
    let session = ctx.session.name();
    let mut report = Vec::new();
    for checked in check(&suggestions, &session, &tl, &ctx.config.render) {
        if !opts.ids.is_empty() && !opts.ids.contains(&checked.item.id) {
            continue;
        }
        let outcome = if !checked.errors.is_empty() {
            Outcome::Failed(checked.errors.join("; "))
        } else if opts.dry_run {
            Outcome::Valid
        } else {
            render(ctx, &checked, &tl, opts).unwrap_or_else(Outcome::Failed)
        };
        report.push((checked, outcome));
    }
    Ok(report)
}

/// The seconds of the recording the videos `ids` (empty: all) are cut from.
pub fn cuts(ctx: &mut Ctx, ids: &[String]) -> Result<Vec<(f64, f64)>> {
    let mut suggestions: Suggestions = read_json(&ctx.dir.join("ai/suggestions.json"))?;
    with_full(ctx, &mut suggestions);
    one_framing(&mut suggestions);
    let tl = Timeline::load(ctx)?;
    Ok(
        check(&suggestions, &ctx.session.name(), &tl, &ctx.config.render)
            .into_iter()
            .filter(|c| c.errors.is_empty() && (ids.is_empty() || ids.contains(&c.item.id)))
            .flat_map(|c| c.cuts.into_iter().map(|k| (k.start, k.end)))
            .collect(),
    )
}

/// `out/<kind>s/<id>_<slug>/` of an item.
pub fn out_dir(session_dir: &Path, item: &Item) -> PathBuf {
    session_dir
        .join("out")
        .join(format!("{}s", item.kind.name()))
        .join(format!("{}_{}", item.id, item.slug))
}

fn render(ctx: &mut Ctx, c: &Checked, tl: &Timeline, opts: &Options) -> Result<Outcome> {
    let item = &c.item;
    let dir = out_dir(&ctx.dir, item);
    let slices = opts.slices.as_ref();
    if slices.is_none() && ctx.shown_draft() {
        return Err(
            "the video is only made small so far: export this one in the app or with `aftercast render`"
                .into(),
        );
    }
    if slices.is_none() && seq::made_stale(ctx) {
        return Err(
            "the timeline changed since the video was made: export this one in the app or with `aftercast render`"
                .into(),
        );
    }
    let mut m = ctx.shown()?;
    let master = match slices {
        Some(s) => {
            (m.width, m.height, m.fps) = (s.width, s.height, s.fps);
            // Made again each time: the hash below goes by what it is made from.
            ctx.dir.join(&m.path)
        }
        None => ctx.shown_video()?,
    };
    let master = std::path::absolute(master).map_err(|e| e.to_string())?;
    let audio_only = m.width == 0;
    let clip = if audio_only { AUDIO } else { VIDEO };
    let keys_mode = if item.keys_overlay && !audio_only {
        opts.keys
    } else {
        KeysOverlay::None
    };
    let captions_mode = if item.captions {
        match opts.captions {
            Captions::Burn if audio_only => Captions::Srt,
            c => c,
        }
    } else {
        Captions::None
    };
    let timeline = slices.map(|s| s.of.clone()).or_else(|| seq::added(ctx));
    let cfg = &ctx.config.render;
    let theme = &ctx.config.overlay;
    let hash = {
        let stamp = |p: &Path| {
            fs::metadata(p)
                .ok()
                .map(|m| (m.len(), m.modified().ok().map(|t| format!("{t:?}"))))
        };
        // What is seen and heard alone: the words around a video (its title, description,
        // tags, notes) change `upload.txt`, and are no reason to encode it again.
        let seen = Item {
            title: String::new(),
            slug: String::new(),
            hook: None,
            description: None,
            tags: Vec::new(),
            evidence: Vec::new(),
            confidence: None,
            notes: None,
            ..item.clone()
        };
        let inputs = serde_json::json!({
            "item": seen,
            "cuts": c.cuts,
            "encoder": format!("{:?}", cfg.encoder),
            "cq": cfg.cq,
            "keys": format!("{keys_mode:?}"),
            "captions": format!("{captions_mode:?}"),
            "theme": [&theme.font_mono, &theme.font_sans, &theme.bg, &theme.accent, &theme.fg],
            "master": match slices {
                Some(s) => serde_json::json!(s.of),
                None => serde_json::json!([master.to_string_lossy(), format!("{:?}", stamp(&master))]),
            },
            "words": format!("{:?}", stamp(&ctx.derived("words.json"))),
            // The captions as they come out, not only the file they are made from: the
            // editor calls a video changed when these differ from the ones it was exported
            // with, and what it calls changed must export again.
            "said": (captions_mode != Captions::None).then(|| captions_srt(tl, &c.cuts)),
            "timeline": timeline,
            "keys_file": format!("{:?}", stamp(&ctx.dir.join("keys.jsonl.zst"))),
        });
        Sha256::digest(inputs.to_string())
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<String>()
    };
    // A new title gives the folder a new name: the one it was exported to follows.
    if !dir.exists()
        && let Some(was) = dir
            .parent()
            .and_then(|p| fs::read_dir(p).ok())
            .and_then(|d| {
                let mine = format!("{}_", item.id);
                d.flatten().map(|e| e.path()).find(|p| {
                    p.is_dir()
                        && p.file_name()
                            .is_some_and(|n| n.to_string_lossy().starts_with(&mine))
                })
            })
    {
        let _ = fs::rename(was, &dir);
    }
    let meta_path = dir.join("meta.json");
    if !opts.force
        && dir.join(clip).exists()
        && let Ok(mut meta) = read_json::<Meta>(&meta_path)
        && meta.input_hash == hash
    {
        // The same picture and sound; its words may be new.
        write(&dir.join(UPLOAD), &upload_text(item))?;
        if !meta.outputs.iter().any(|o| o == UPLOAD) {
            meta.outputs.push(UPLOAD.to_owned());
        }
        meta.item = item.clone();
        write_json(&meta_path, &meta)?;
        return Ok(Outcome::UpToDate);
    }
    fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    for name in OUTPUTS {
        let _ = fs::remove_file(dir.join(name));
    }

    let total = c.out_len();
    let frame = match item.upright() {
        Some(_) if !audio_only => UPRIGHT,
        _ => (m.width, m.height),
    };
    let mut outputs = vec![clip.to_owned(), UPLOAD.to_owned()];
    let mut warnings = c.warnings.clone();
    write(&dir.join(UPLOAD), &upload_text(item))?;

    let srt = (captions_mode != Captions::None)
        .then(|| subs::srt(&subs::captions(&tl.words, &c.cuts, None)))
        .filter(|s| !s.is_empty());
    if let Some(srt) = &srt {
        write(&dir.join("captions.srt"), srt)?;
        outputs.push("captions.srt".into());
    }
    // What is burned in: an .ass with the look the video names.
    if captions_mode == Captions::Burn
        && let Some(ass) = subs::captions_ass(
            &tl.words,
            &c.cuts,
            &theme.font_sans,
            item.upright().is_some(),
            item.caption_words,
            (
                item.caption_skin.unwrap_or(Skin::Plain),
                item.caption_highlight,
                item.caption_place.unwrap_or_default(),
            ),
        )
    {
        let ass = match &item.caption_tune {
            Some(t) => subs::tuned(&ass, t),
            None => ass,
        };
        write(&dir.join("captions.ass"), &ass)?;
        outputs.push("captions.ass".into());
    }
    let ass = if keys_mode == KeysOverlay::None {
        None
    } else {
        let mut keys: Vec<(f64, ac_capture::keys::KeyRecord)> = ac_post::keys(ctx)
            .into_iter()
            .filter_map(|k| Some((ctx.rec(k.t)?, k)))
            .collect();
        keys.sort_by(|a, b| a.0.total_cmp(&b.0));
        subs::keys_ass(
            &keys,
            &c.cuts,
            theme,
            frame,
            item.keys_skin.unwrap_or_default(),
            // Moved by hand: laid out from a corner, then put where it was dragged.
            match &item.keys_tune {
                Some(t) if t.at.is_some() => Corner::BottomLeft,
                _ => item.keys_place.unwrap_or_default(),
            },
        )
        .map(|a| match &item.keys_tune {
            Some(t) => subs::tuned(&a, t),
            None => a,
        })
    };
    if let Some(ass) = &ass {
        write(&dir.join("keys.ass"), ass)?;
        outputs.push("keys.ass".into());
    } else if keys_mode != KeysOverlay::None {
        warnings.push("no keystrokes in these ranges, so no keys overlay".into());
    }

    ctx.begin_task(
        &format!("{} {}", item.kind.name(), item.id),
        dir.join("render.log"),
    );
    let mut commands = Vec::new();
    // The one bar, shared by the encodes there are: this one, the timeline over it and the
    // format it is wanted in too.
    let whole = if audio_only { 1.0 } else { seq::main_part(ctx) };
    let over = slices.is_none() && timeline.is_some() && !audio_only;
    let first = match over {
        true if seq::pictured(ctx) => 0.5,
        true => 0.95,
        false => 1.0,
    };
    let result = ctx.part(0.0, first * whole, |ctx| {
        encode(
            ctx,
            c,
            &dir,
            &master,
            slices,
            &m,
            total,
            keys_mode,
            captions_mode,
            ass.is_some(),
            &mut commands,
        )
    });
    ctx.end();
    result?;

    // The recording's own picture: the timeline's sounds, pictures and titles go over it.
    if over {
        let plan: Vec<edit::Seg> = c
            .cuts
            .iter()
            .map(|k| edit::Seg {
                start: k.start,
                end: k.end,
                speed: k.speed,
            })
            .collect();
        // ponytail: a second encode where there are pictures, and they lie over the burned
        // captions and keys; one graph for both if either matters.
        let found = |k: &seq::Clip| opts.media.get(&k.id).cloned();
        let missing = ctx.part(first * whole, whole, |ctx| {
            seq::over(ctx, &dir.join(clip), &plan, frame, m.fps, &found)
        })?;
        if !missing.is_empty() {
            warnings.push(format!("left out, not found: {}", missing.join(", ")));
        }
    }

    if keys_mode == KeysOverlay::Alpha && ass.is_some() {
        let args: Vec<String> = vec![
            "-f".into(),
            "lavfi".into(),
            "-i".into(),
            format!(
                "color=c=black@0.0:s={}x{}:r={}:d={total:.3},format=rgba",
                frame.0, frame.1, m.fps
            ),
            "-vf".into(),
            format!(
                "ass=keys.ass:alpha=1{}",
                fontsdir(ctx.home.root(), &dir.join("keys.ass"))
            ),
            "-c:v".into(),
            "prores_ks".into(),
            "-profile:v".into(),
            "4444".into(),
            "-pix_fmt".into(),
            "yuva444p10le".into(),
            "keys.mov".into(),
        ];
        ctx.begin_task(&format!("keys {}", item.id), dir.join("render.log"));
        let result = ffmpeg(ctx, &dir, &args, total, &mut commands);
        ctx.end();
        result?;
        outputs.push("keys.mov".into());
    }

    let thumb = subs::thumb_time(&tl.words, &c.cuts, total);
    let args: Vec<String> = vec![
        "-ss".into(),
        format!("{thumb:.3}"),
        "-i".into(),
        VIDEO.into(),
        "-frames:v".into(),
        "1".into(),
        "-q:v".into(),
        "2".into(),
        "thumb.jpg".into(),
    ];
    if !audio_only {
        ctx.begin_task(&format!("thumb {}", item.id), dir.join("render.log"));
        let result = ffmpeg(ctx, &dir, &args, 0.0, &mut commands);
        ctx.end();
        result?;
        outputs.push("thumb.jpg".into());
        ctx.part(whole, 1.0, |ctx| seq::also_as(ctx, &dir.join(clip), total))?;
    }

    let probe = tool::probe(ctx, &dir.join(clip))?;
    let duration_s = probe["format"]["duration"]
        .as_str()
        .and_then(|d| d.parse::<f64>().ok())
        .ok_or("ffprobe gave no duration for the rendered clip")?;
    if (duration_s - total).abs() > 1.5 / tl.fps.max(1.0) {
        warnings.push(format!("rendered {duration_s:.3} s, expected {total:.3} s"));
    }
    write_json(
        &meta_path,
        &Meta {
            item: item.clone(),
            ranges: c.cuts.clone(),
            outputs,
            input_hash: hash,
            keys_overlay: format!("{keys_mode:?}").to_lowercase(),
            captions: format!("{captions_mode:?}").to_lowercase(),
            commands,
            expected_duration_s: round_ms(total),
            duration_s,
            warnings,
            timeline,
        },
    )?;
    Ok(Outcome::Rendered { duration_s })
}

/// The main encode: every cut from the master, speed-adjusted, concatenated, with burned-in
/// overlays when asked.
#[allow(clippy::too_many_arguments)]
fn encode(
    ctx: &mut Ctx,
    c: &Checked,
    dir: &Path,
    master: &Path,
    slices: Option<&seq::Slices>,
    m: &ac_post::Master,
    total: f64,
    keys: KeysOverlay,
    captions: Captions,
    has_ass: bool,
    commands: &mut Vec<String>,
) -> Result<()> {
    // Of a made video: read from the edit's scenes and sound, put back where it was recorded.
    let reads = match slices {
        None => Vec::new(),
        Some(s) => {
            let read = |k: &Cut| s.cut(k.start, k.end);
            c.cuts.iter().map(read).collect::<Result<Vec<_>>>()?
        }
    };
    let has_audio = slices.is_none()
        && tool::probe(ctx, master)?["streams"]
            .as_array()
            .is_some_and(|s| s.iter().any(|s| s["codec_type"] == "audio"));
    let n = c.cuts.len();
    let mut args: Vec<String> = Vec::new();
    let mut input = |path: &Path, at: f64, len: f64| {
        args.extend([
            "-ss".into(),
            format!("{at:.3}"),
            "-t".into(),
            format!("{len:.3}"),
            "-i".into(),
            path.to_string_lossy().into_owned(),
        ]);
    };
    if let Some(s) = slices {
        reads.iter().for_each(|r| input(r.path, r.at, r.len));
        reads
            .iter()
            .for_each(|r| input(&s.sound, r.sound_at, r.len));
    } else {
        for cut in &c.cuts {
            input(master, cut.start, cut.end - cut.start);
        }
    }
    if !has_audio && slices.is_none() {
        for cut in &c.cuts {
            args.extend([
                "-f".into(),
                "lavfi".into(),
                "-t".into(),
                format!("{:.3}", cut.end - cut.start),
                "-i".into(),
                "anullsrc=r=48000:cl=stereo".into(),
            ]);
        }
    }
    let audio_only = m.width == 0;
    let mut graph = Vec::new();
    for (i, cut) in c.cuts.iter().enumerate() {
        let s = cut.speed;
        if !audio_only {
            // An upright video is framed stretch by stretch: each may have its own layers.
            let wide = if c.item.upright().is_some() {
                format!("w{i}")
            } else {
                format!("v{i}")
            };
            let placed = reads.get(i).map_or(String::new(), |r| r.seen.clone() + ",");
            graph.push(format!(
                "[{i}:v]{placed}setpts=(PTS-STARTPTS)/{s},fps={}[{wide}]",
                m.fps
            ));
            if let Some((v, shown)) = c.item.framing(i) {
                graph.push(v.graph(
                    &shown,
                    &wide,
                    &format!("v{i}"),
                    &format!("u{i}"),
                    (m.width, m.height),
                    (cut.end - cut.start) / s,
                    m.fps,
                ));
            }
        }
        let a = if has_audio { i } else { n + i };
        let mut chain: Vec<String> = reads.get(i).map(|r| r.heard.clone()).into_iter().collect();
        chain.push("asetpts=PTS-STARTPTS".to_owned());
        chain.extend(atempo(s).into_iter().map(|f| format!("atempo={f}")));
        if s > MUTE_ABOVE {
            chain.push("volume=0".into());
        }
        graph.push(format!("[{a}:a]{}[a{i}]", chain.join(",")));
    }
    if audio_only {
        let inputs: String = (0..n).map(|i| format!("[a{i}]")).collect();
        graph.push(format!("{inputs}concat=n={n}:v=0:a=1[ca]"));
        args.extend(
            [
                "-filter_complex",
                &graph.join(";"),
                "-map",
                "[ca]",
                "-c:a",
                "aac",
                "-b:a",
                "192k",
                "-movflags",
                "+faststart",
                AUDIO,
            ]
            .map(String::from),
        );
        return ffmpeg(ctx, dir, &args, total, commands);
    }
    let inputs: String = (0..n).map(|i| format!("[v{i}][a{i}]")).collect();
    graph.push(format!("{inputs}concat=n={n}:v=1:a=1[cv][ca]"));
    let mut burn = Vec::new();
    if keys == KeysOverlay::Burn && has_ass {
        burn.push(format!(
            "ass=keys.ass{}",
            fontsdir(ctx.home.root(), &dir.join("keys.ass"))
        ));
    }
    if captions == Captions::Burn && dir.join("captions.ass").exists() {
        burn.push(format!(
            "ass=captions.ass{}",
            fontsdir(ctx.home.root(), &dir.join("captions.ass"))
        ));
    }
    if burn.is_empty() {
        burn.push("null".into());
    }
    graph.push(format!("[cv]{}[vout]", burn.join(",")));
    args.extend([
        "-filter_complex".into(),
        graph.join(";"),
        "-map".into(),
        "[vout]".into(),
        "-map".into(),
        "[ca]".into(),
    ]);
    args.extend(video_codec(ctx));
    args.extend(
        [
            "-c:a",
            "aac",
            "-b:a",
            "192k",
            "-movflags",
            "+faststart",
            VIDEO,
        ]
        .map(String::from),
    );
    ffmpeg(ctx, dir, &args, total, commands)
}

/// How a picture is encoded (`render.encoder`, `render.cq`).
pub(crate) fn video_codec(ctx: &Ctx) -> Vec<String> {
    let cq = ctx.config.render.cq.to_string();
    let args: &[&str] = match ctx.config.render.encoder {
        Encoder::H264Nvenc => &[
            "-c:v",
            "h264_nvenc",
            "-preset",
            "p5",
            "-rc",
            "vbr",
            "-cq",
            &cq,
            "-b:v",
            "0",
        ],
        Encoder::Libx264 => &["-c:v", "libx264", "-preset", "medium", "-crf", "20"],
    };
    args.iter()
        .chain(&["-pix_fmt", "yuv420p"])
        .map(|a| (*a).to_owned())
        .collect()
}

/// `:fontsdir=...` for the libass filter of `ass`: the aftercast folder's fonts when it
/// names one of them, else Windows' per-user fonts, which ffmpeg's libass does not see.
// ponytail: one folder a filter; a file naming both kinds gets the home's
fn fontsdir(home: &Path, ass: &Path) -> String {
    let own = home.join("fonts");
    let text = fs::read_to_string(ass).unwrap_or_default();
    let faces = font::faces(&own);
    let ours = text
        .lines()
        .filter_map(|l| l.strip_prefix("Style: ")?.split(',').nth(1))
        .any(|name| faces.iter().any(|(_, f)| f.eq_ignore_ascii_case(name)));
    ours.then_some(own)
        .or_else(|| {
            std::env::var_os("LOCALAPPDATA")
                .map(|d| PathBuf::from(d).join("Microsoft/Windows/Fonts"))
        })
        .filter(|d| d.is_dir())
        .map_or_else(String::new, |d| {
            let d = d.to_string_lossy().replace('\\', "/").replace(':', "\\:");
            format!(":fontsdir='{d}'")
        })
}

/// `atempo` factors for `speed`, each within the filter's 0.5 to 2.0.
fn atempo(mut speed: f64) -> Vec<f64> {
    let mut out = Vec::new();
    while speed > 2.0 {
        out.push(2.0);
        speed /= 2.0;
    }
    while speed < 0.5 {
        out.push(0.5);
        speed /= 0.5;
    }
    if (speed - 1.0).abs() > 1e-9 {
        out.push(speed);
    }
    out
}

fn ffmpeg(
    ctx: &mut Ctx,
    dir: &Path,
    args: &[String],
    total: f64,
    commands: &mut Vec<String>,
) -> Result<()> {
    // The filters go in a file: layers that move make a graph longer than a command line may
    // be on Windows (32 767 characters), and then ffmpeg is not even started.
    // ponytail: `-/filter_complex` needs ffmpeg 7 or later; `-filter_complex_script` is the
    // way for older ones, if those must be supported.
    let mut args = args.to_vec();
    if let Some(i) = args.iter().position(|a| a == "-filter_complex") {
        write(&dir.join("graph.txt"), &args[i + 1])?;
        args[i] = "-/filter_complex".into();
        args[i + 1] = "graph.txt".into();
    }
    let args = &args[..];
    let mut cmd = Command::new("ffmpeg");
    cmd.args(args);
    commands.push(tool::command_line(&cmd));
    let args: Vec<OsString> = args.iter().map(OsString::from).collect();
    tool::ffmpeg_in(ctx, Some(dir), args, total).map(drop)
}

fn write(path: &Path, text: &str) -> Result<()> {
    fs::write(path, text).map_err(|e| format!("{}: {e}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn word(w: &str, start: f64, end: f64) -> Word {
        Word {
            w: w.into(),
            start,
            end,
            p: Some(0.9),
        }
    }

    #[test]
    fn an_upright_frame_is_a_window_or_layers() {
        let at = |x| {
            Vertical {
                x,
                ..Vertical::default()
            }
            .graph(&[], "a", "b", "t", (1920, 1080), 5.0, 30.0)
        };
        assert_eq!(
            at(0.0),
            "[a]crop=ih*1080/1920:ih:(iw-ih*1080/1920)*0.0000:0,scale=1080:1920,setsar=1[b]"
        );
        assert!(at(7.0).contains("*1.0000:0"));
        let fit = Vertical {
            fit: true,
            ..Vertical::default()
        }
        .graph(&[], "a", "b", "t", (1920, 1080), 5.0, 30.0);
        assert!(fit.contains("gblur") && fit.ends_with("setsar=1[b]"));
        let item: Item = serde_json::from_value(serde_json::json!({
            "id": "1", "kind": "short", "title": "t", "slug": "t",
            "ranges": [{"start": 0, "end": 1}],
            "vertical": {"layers": [
                {"name": "screen", "from": {"x": 0, "y": 0, "w": 0.7, "h": 1}, "to": {"x": 0, "y": 0, "w": 1, "h": 0.65}},
                {"name": "camera", "from": {"x": 0.75, "y": 0.6, "w": 0.25, "h": 0.4}, "to": {"x": 0, "y": 0.65, "w": 1, "h": 0.35}}
            ]}
        }))
        .unwrap();
        let v = item.vertical.clone().unwrap();
        assert_eq!((v.x, v.layers.len()), (0.5, 2));
        let g = v.graph(&[], "a", "b", "t", (1920, 1080), 5.0, 30.0);
        assert!(g.starts_with("[a]split=3[tb][tl0][tl1];"));
        assert!(g.contains("scale=1080:1248:force_original_aspect_ratio=increase,crop=1080:1248"));
        assert!(g.ends_with("[tc1][tp1]overlay=0:1248[b]"));
        // A stretch's own layers take the place of the video's.
        let mut moving = v.layers[..1].to_vec();
        moving[0].end = Some(Rect {
            x: 0.2,
            y: 0.2,
            w: 0.35,
            h: 0.5,
        });
        // Layers kept but not used; a framing kept but not used.
        let mut plain = v.clone();
        plain.plain = true;
        assert!(
            plain
                .graph(&v.layers, "a", "b", "t", (1920, 1080), 5.0, 30.0)
                .starts_with("[a]crop=")
        );
        plain.off = true;
        let wide = Item {
            vertical: Some(plain),
            ..item.clone()
        };
        assert!(wide.upright().is_none() && item.upright().is_some());
        // What is only in the camera layer is painted over in the screen's picture.
        let mut once = v.layers.clone();
        once[1].only = true;
        let g = v.graph(&once, "a", "b", "t", (1920, 1080), 5.0, 30.0);
        assert!(g.contains("[tl0]split[t0x1a][t0x1s];[t0x1s]crop=6:432:1433:648,scale=480:432"));
        assert!(g.contains("[t0x1h]crop=") && g.contains("[tl1]crop="));
        // A layer with an end moves: its part of the picture, frame by frame over the stretch.
        let g = v.graph(&moving, "a", "b", "t", (1920, 1080), 5.0, 30.0);
        assert!(
            g.contains("perspective=x0='clip((")
                && g.contains("eval=frame")
                && g.contains("clip(((in/30.0000)-0.000)/5.000,0,1)")
        );
        assert!(g.ends_with("overlay=0:0[b]"));
        // Points between: there by then, and held after the last when there is no end.
        moving[0].end = None;
        let key = |at, x| Key {
            at,
            from: Rect {
                x,
                y: 0.0,
                w: 0.35,
                h: 0.5,
            },
            to: None,
            ease: None,
            rotate: None,
            bright: None,
            sat: None,
        };
        moving[0].keys = vec![key(0.4, 0.1)];
        let g = v.graph(&moving, "a", "b", "t", (1920, 1080), 5.0, 30.0);
        assert!(g.contains(
            "if(lt((in/30.0000),2.000),(0.0000+(0.1000)*clip(((in/30.0000)-0.000)/2.000,0,1)"
        ));
        assert!(g.contains(",0.1000)"));
        // Its place moves, it turns, it fades, and it gets there at one speed.
        moving[0].keys = vec![Key {
            to: Some(Rect {
                x: 0.5,
                y: 0.0,
                w: 0.5,
                h: 0.325,
            }),
            ease: Some(Ease::Linear),
            rotate: Some(10.0),
            sat: Some(0.0),
            ..key(1.0, 0.0)
        }];
        moving[0].fade_in = 0.5;
        let g = v.graph(&moving, "a", "b", "t", (1920, 1080), 5.0, 30.0);
        assert!(g.contains(
            "saturation='if(lt(t,5.000),(1.0000+(-1.0000)*clip((t-0.000)/5.000,0,1)),0.0000)'"
        ));
        assert!(g.contains(",format=yuva420p,rotate='(if(lt(t,5.000),(0.0000+(10.0000)*clip("));
        assert!(g.contains(
            ",fade=t=in:st=0:d=0.500:alpha=1,scale=w='2*trunc((if(lt(t,5.000),(1.0000+(-0.5000)*"
        ));
        assert!(
            g.contains("overlay=x='(if(lt(t,5.000),(0.0000+(0.5000)*")
                && g.ends_with(":eval=frame[b]")
        );
        let own = v.graph(&v.layers[..1], "a", "b", "t", (1920, 1080), 5.0, 30.0);
        assert!(own.starts_with("[a]split=2[tb][tl0];") && own.ends_with("overlay=0:0[b]"));
    }

    fn timeline() -> Timeline {
        Timeline {
            duration: 600.0,
            fps: 30.0,
            words: vec![word("hello", 10.1, 10.5), word("there", 10.6, 19.8)],
            redacted: vec![(100.0, 160.0)],
            dead: vec![(300.0, 400.0)],
        }
    }

    #[test]
    fn upload_text_has_what_is_pasted_and_leaves_out_what_is_empty() {
        let mut it = item("s1", Kind::Short, &[(0.0, 5.0, 1.0)]);
        it.title = "A title ".into();
        it.tags = vec!["exit-codes".into(), "c".into()];
        it.notes = Some("for me alone".into());
        assert_eq!(
            upload_text(&it),
            "Title
A title

Tags
exit-codes, c

Hashtags
#exitcodes #c
"
        );
    }

    #[test]
    fn a_picked_layer_shows_only_in_the_stretches_that_name_it() {
        let rect = serde_json::json!({"x": 0, "y": 0, "w": 1, "h": 1});
        let item: Item = serde_json::from_value(serde_json::json!({
            "id": "1", "kind": "short", "title": "t", "slug": "t",
            "ranges": [{"start": 0, "end": 1, "with": [1]}, {"start": 2, "end": 3}],
            "vertical": {"layers": [
                {"name": "screen", "from": rect, "to": rect},
                {"name": "camera", "from": rect, "to": rect, "id": 1, "picked": true}
            ]}
        }))
        .unwrap();
        let names = |i| -> Vec<String> {
            let (_, shown) = item.framing(i).unwrap();
            shown.into_iter().map(|l| l.name).collect()
        };
        assert_eq!(names(0), ["screen", "camera"]);
        assert_eq!(names(1), ["screen"]);
        // With every layer picked for other stretches, a stretch is the plain frame.
        let mut alone = item.clone();
        alone.vertical.as_mut().unwrap().layers.remove(0);
        let (v, shown) = alone.framing(1).unwrap();
        assert!(v.plain && shown.is_empty());
    }

    #[test]
    fn a_stretch_with_layers_of_its_own_becomes_picked_layers() {
        let rect = serde_json::json!({"x": 0, "y": 0, "w": 1, "h": 1});
        let layer = |name: &str| serde_json::json!({"name": name, "from": rect, "to": rect});
        let mut list = Suggestions {
            schema_version: 1,
            session: "s".into(),
            generated_by: None,
            generated_at: None,
            items: vec![
                serde_json::from_value(serde_json::json!({
                    "id": "1", "kind": "short", "title": "t", "slug": "t",
                    "ranges": [
                        {"start": 0, "end": 1},
                        {"start": 2, "end": 3, "layers": [layer("screen"), layer("zoom")]},
                        {"start": 4, "end": 5}
                    ],
                    "vertical": {"layers": [layer("screen"), layer("camera")]}
                }))
                .unwrap(),
            ],
        };
        let before: Vec<Vec<String>> = (0..3).map(|i| names(&list.items[0], i)).collect();
        one_framing(&mut list);
        let item = &list.items[0];
        assert!(item.ranges.iter().all(|r| r.layers.is_empty()));
        let after: Vec<Vec<String>> = (0..3).map(|i| names(item, i)).collect();
        assert_eq!(before, after);
        assert_eq!(after[1], ["screen", "zoom"]);
        // The screen is in every stretch: it is not picked. The two others are.
        let v = item.vertical.as_ref().unwrap();
        let picked: Vec<_> = v
            .layers
            .iter()
            .map(|l| (l.name.as_str(), l.picked))
            .collect();
        assert_eq!(
            picked,
            [("screen", false), ("camera", true), ("zoom", true)]
        );
    }

    fn names(item: &Item, i: usize) -> Vec<String> {
        let (_, shown) = item.framing(i).unwrap();
        shown.into_iter().map(|l| l.name).collect()
    }

    fn item(id: &str, kind: Kind, ranges: &[(f64, f64, f64)]) -> Item {
        Item {
            id: id.into(),
            kind,
            title: "t".into(),
            slug: format!("item-{}", id.to_lowercase()),
            hook: None,
            description: None,
            tags: vec![],
            ranges: ranges
                .iter()
                .map(|&(start, end, speed)| Range {
                    start,
                    end,
                    speed,
                    session: None,
                    label: None,
                    layers: Vec::new(),
                    with: Vec::new(),
                    exact_start: false,
                    exact_end: false,
                })
                .collect(),
            evidence: vec![],
            keys_overlay: true,
            captions: true,
            caption_skin: None,
            caption_highlight: None,
            caption_place: None,
            caption_words: None,
            caption_tune: None,
            keys_tune: None,
            keys_skin: None,
            keys_place: None,
            confidence: None,
            notes: None,
            vertical: None,
        }
    }

    fn run_check(items: Vec<Item>) -> Vec<Checked> {
        let s = Suggestions {
            schema_version: 1,
            session: "s".into(),
            generated_by: None,
            generated_at: None,
            items,
        };
        check(&s, "s", &timeline(), &config::Render::default())
    }

    #[test]
    fn snaps_to_words_then_pads_but_not_into_redaction() {
        let c = &run_check(vec![item(
            "1",
            Kind::Clip,
            &[(10.0, 20.0, 1.0), (160.1, 170.0, 1.0)],
        )])[0];
        assert!(c.errors.is_empty(), "{:?}", c.errors);
        // 10.0 snaps to 10.1 then pads 250 ms; 20.0 snaps to 19.8 then pads 400 ms.
        assert_eq!((c.cuts[0].start, c.cuts[0].end), (9.85, 20.2));
        // Padding stops at the end of the redacted segment.
        assert_eq!(c.cuts[1].start, 160.0);
        assert_eq!(c.cuts[1].suggested, [160.1, 170.0]);

        // Back-to-back ranges meet at the boundary, not padded over it.
        let c = &run_check(vec![item(
            "2",
            Kind::Topic,
            &[(200.0, 220.0, 1.0), (220.0, 230.0, 4.0)],
        )])[0];
        assert_eq!((c.cuts[0].end, c.cuts[1].start), (220.0, 220.0));
        assert_eq!((c.cuts[0].start, c.cuts[1].end), (199.75, 230.4));

        // An edge set by ear stays where it was put; the other is still moved and padded.
        let mut by_ear = item("3", Kind::Clip, &[(10.0, 20.0, 1.0)]);
        by_ear.ranges[0].exact_end = true;
        let c = &run_check(vec![by_ear])[0];
        assert_eq!((c.cuts[0].start, c.cuts[0].end), (9.85, 20.0));
    }

    #[test]
    fn rejects_redaction_bad_ranges_long_shorts_and_duplicates() {
        let checked = run_check(vec![
            item("1", Kind::Clip, &[(90.0, 110.0, 1.0)]),
            item("2", Kind::Clip, &[(50.0, 40.0, 1.0), (590.0, 700.0, 1.0)]),
            item("3", Kind::Short, &[(200.0, 400.0, 1.0)]),
            item("4", Kind::Short, &[(200.0, 270.0, 1.0)]),
            item("4", Kind::Clip, &[(300.0, 400.0, 1.0)]),
        ]);
        assert!(checked[0].errors[0].contains("redacted"));
        assert_eq!(checked[1].errors.len(), 2);
        assert!(checked[2].errors[0].contains("over 180"));
        assert!(checked[3].errors.is_empty() && checked[3].warnings[0].contains("short_max_s"));
        assert!(checked[4].errors[0].contains("duplicate id"));
        assert!(checked[4].warnings[0].contains("dead air"));
    }

    #[test]
    fn atempo_chains_stay_in_range() {
        assert_eq!(atempo(1.0), Vec::<f64>::new());
        assert_eq!(atempo(4.0), vec![2.0, 2.0]);
        assert_eq!(atempo(3.0), vec![2.0, 1.5]);
        assert_eq!(atempo(0.5), vec![0.5]);
    }
}
