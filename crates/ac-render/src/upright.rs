//! An upright frame: its layers, where each stands, and how they move.

use super::*;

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

pub(super) fn is_none(v: &u32) -> bool {
    *v == 0
}

pub(super) fn is_zero(v: &f64) -> bool {
    *v == 0.0
}

pub(super) fn is_one(v: &f64) -> bool {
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
    pub(super) fn at(self, u: f64) -> f64 {
        match self {
            Self::Smooth => u * u * (3.0 - 2.0 * u),
            Self::Linear => u,
            Self::In => u * u,
            Self::Out => u * (2.0 - u),
            Self::Cut => 0.0,
        }
    }

    /// How far along, in ffmpeg's terms, at `u` (0 to 1) of the way in time.
    pub(super) fn of(self, u: &str) -> String {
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
pub(super) struct Point {
    pub(super) at: f64,
    pub(super) from: Rect,
    pub(super) to: Rect,
    pub(super) ease: Ease,
    pub(super) rotate: f64,
    pub(super) bright: f64,
    pub(super) sat: f64,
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
    pub(super) fn path(&self) -> Vec<Point> {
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
    pub(super) fn clamped(self) -> Self {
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
    pub(super) fn graph(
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

pub(super) fn half() -> f64 {
    0.5
}
