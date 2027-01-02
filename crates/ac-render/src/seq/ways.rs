//! The ways one picture comes in after another, and the filters that make them.

use super::*;

/// How one picture comes in after another: a name, and fields after it
/// (`wipe-left 0.6 soft=0.3 ease=out at=middle colour=#fff sound=a12`). One without fields is
/// as it always was.
#[derive(Debug, Clone, PartialEq)]
pub struct Way {
    /// What ffmpeg's xfade calls it (a whip is a slide: see [`whip_blur`]).
    pub(super) x: &'static str,
    pub(super) kind: String,
    /// The side it goes to, when it has one.
    pub(super) side: String,
    pub len: f64,
    /// How much of it comes before the cut: 0, a half, or all.
    pub ahead: f64,
    /// How soft the edge of a wipe or a circle is, 0 to 1.
    pub soft: Option<f64>,
    /// What a dip or a flash goes through.
    pub colour: Option<[u8; 3]>,
    pub ease: Ease,
    /// What is heard with it: `a12` of the library, or a file of the project (a space in it is
    /// written %20).
    pub sound: Option<String>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Ease {
    #[default]
    Even,
    In,
    Out,
    Both,
}

/// A way in by its words; none: a cut.
pub fn transition(words: &str) -> Option<Way> {
    let mut parts = words.split_whitespace();
    let name = parts.next()?;
    let (x, d) = match name {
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
        "cover-up" => ("coverup", 0.6),
        "cover-down" => ("coverdown", 0.6),
        "reveal-left" => ("revealleft", 0.6),
        "reveal-right" => ("revealright", 0.6),
        "reveal-up" => ("revealup", 0.6),
        "reveal-down" => ("revealdown", 0.6),
        "wipe-left" => ("wipeleft", 0.5),
        "wipe-right" => ("wiperight", 0.5),
        "wipe-up" => ("wipeup", 0.5),
        "wipe-down" => ("wipedown", 0.5),
        "zoom" => ("zoomin", 0.5),
        "flash" => ("fadewhite", 0.4),
        "dip" => ("fadeblack", 0.6),
        "iris" => ("circleopen", 0.6),
        "blur" => ("hblur", 0.5),
        "slice" => ("hlslice", 0.5),
        "dissolve" => ("fade", 0.6),
        _ => return None,
    };
    let (kind, side) = name.split_once('-').unwrap_or((name, ""));
    let mut way = Way {
        x,
        kind: kind.into(),
        side: side.into(),
        len: d,
        ahead: 0.0,
        soft: None,
        colour: None,
        ease: Ease::Even,
        sound: None,
    };
    for p in parts {
        match p.split_once('=') {
            None => way.len = p.parse().unwrap_or(way.len),
            Some(("at", "middle")) => way.ahead = 0.5,
            Some(("at", "before")) => way.ahead = 1.0,
            Some(("soft", v)) => way.soft = v.parse().ok().map(|v: f64| v.clamp(0.0, 1.0)),
            Some(("colour", v)) => way.colour = colour(v),
            Some(("ease", "in")) => way.ease = Ease::In,
            Some(("ease", "out")) => way.ease = Ease::Out,
            Some(("ease", "both")) => way.ease = Ease::Both,
            Some(("sound", v)) => way.sound = Some(v.replace("%20", " ")),
            Some(_) => {} // of a newer one
        }
    }
    way.len = way.len.clamp(0.05, 3.0);
    Some(way)
}

/// `#fff` or `#ffbf3f`.
fn colour(v: &str) -> Option<[u8; 3]> {
    let hex = v.strip_prefix('#').filter(|h| h.is_ascii())?;
    let part = |i: usize| match hex.len() {
        3 => u8::from_str_radix(&hex[i..=i], 16).ok().map(|v| v * 17),
        6 => u8::from_str_radix(&hex[i * 2..i * 2 + 2], 16).ok(),
        _ => None,
    };
    Some([part(0)?, part(1)?, part(2)?])
}

impl Way {
    /// What kind it is, without the side it goes to.
    pub fn name(&self) -> &str {
        &self.kind
    }

    /// The xfade between two pictures, `d` seconds of it, and what comes after it.
    pub(super) fn filter(&self, d: f64) -> String {
        let (x, blur) = whip_blur(self.x, d).unwrap_or((self.x.to_owned(), String::new()));
        let own = (self.soft.is_some() || self.colour.is_some() || self.ease != Ease::Even)
            .then(|| self.drawn())
            .flatten();
        match own {
            Some(e) => {
                format!("xfade=transition=custom:duration={d:.4}:offset=0:expr='{e}'{blur}")
            }
            None => format!("xfade=transition={x}:duration={d:.4}:offset=0{blur}"),
        }
    }

    /// How each dot is made, for what xfade has no setting for. The page draws the same
    /// (`drawn` in `app/src/editor/seq/ways.js`).
    fn drawn(&self) -> Option<String> {
        // xfade's P goes from 1 to 0.
        let q = match self.ease {
            Ease::Even => "(1-P)".to_owned(),
            Ease::In => "(1-P)*(1-P)".to_owned(),
            Ease::Out => "(1-P*P)".to_owned(),
            Ease::Both => "(1-P)*(1-P)*(1+2*P)".to_owned(),
        };
        let q = format!("({q})");
        let at = |of: char, x: &str, y: &str| {
            format!("if(eq(PLANE,0),{of}0({x},{y}),if(eq(PLANE,1),{of}1({x},{y}),{of}2({x},{y})))")
        };
        // How far the new one is behind its place, and where each dot of the old one comes from.
        let (long, axis, way) = match self.side.as_str() {
            "left" => ("W", "X", "+"),
            "right" => ("W", "X", "-"),
            "up" => ("H", "Y", "+"),
            _ => ("H", "Y", "-"),
        };
        let back = if way == "+" { "-" } else { "+" };
        let from = |of: char, by: String| {
            let moved = format!("{axis}{way}{by}");
            match axis {
                "X" => at(of, &moved, "Y"),
                _ => at(of, "X", &moved),
            }
        };
        let old_in = match way {
            "+" => format!("lt({axis}+{q}*{long},{long})"),
            _ => format!("gte({axis}-{q}*{long},0)"),
        };
        let soft = self
            .soft
            .unwrap_or(if self.kind == "iris" { 1.0 } else { 0.0 });
        let soft = soft.max(0.004);
        // Where the new one shows through: `u` from 0, first, to 1, last.
        let shown = |u: &str| {
            format!(
                "B+(A-B)*(1-clip(({q}*{:.4}-{u})/{soft:.4},0,1))",
                1.0 + soft
            )
        };
        Some(match self.kind.as_str() {
            "dissolve" => format!("A+(B-A)*{q}"),
            "push" | "whip" => format!(
                "if({old_in},{},{})",
                from('a', format!("{q}*{long}")),
                from('b', format!("{q}*{long}{back}{long}"))
            ),
            "cover" => {
                format!(
                    "if({old_in},A,{})",
                    from('b', format!("{q}*{long}{back}{long}"))
                )
            }
            "reveal" => format!("if({old_in},{},B)", from('a', format!("{q}*{long}"))),
            "wipe" => shown(&match self.side.as_str() {
                "left" => "(1-X/W)".to_owned(),
                "right" => "X/W".to_owned(),
                "up" => "(1-Y/H)".to_owned(),
                _ => "Y/H".to_owned(),
            }),
            "iris" => shown("(hypot(X-W/2,Y-H/2)/hypot(W/2,H/2))"),
            "dip" | "flash" => {
                let white = if self.kind == "flash" { 255 } else { 0 };
                let [y, u, v] = bt709(self.colour.unwrap_or([white; 3]));
                let c = format!("if(eq(PLANE,0),{y:.1},if(eq(PLANE,1),{u:.1},{v:.1}))");
                let base = format!("if(lt({q},0.5),A,B)");
                format!("{base}+({c}-{base})*(1-abs(2*{q}-1))")
            }
            // As xfade's own: into the middle of the old one, then the new one comes up.
            "zoom" => {
                let soft = |t: &str| format!("({t})*({t})*(3-2*({t}))");
                let near = soft(&format!("clip(1-2*{q},0,1)"));
                let old = at(
                    'a',
                    &format!("W/2+(X-W/2)*{near}"),
                    &format!("H/2+(Y-H/2)*{near}"),
                );
                format!("B+({old}-B)*{}", soft(&format!("clip(2-2*{q},0,1)")))
            }
            _ => return None, // a blur and slices have only a length
        })
    }
}

/// A colour as the numbers of a picture that is joined: BT.709, 16 to 235.
pub(super) fn bt709([r, g, b]: [u8; 3]) -> [f64; 3] {
    let [r, g, b] = [r, g, b].map(|v| f64::from(v) / 255.0);
    let y = 0.2126 * r + 0.7152 * g + 0.0722 * b;
    [
        16.0 + 219.0 * y,
        128.0 + 224.0 * (b - y) / 1.8556,
        128.0 + 224.0 * (r - y) / 1.5748,
    ]
}

impl Sequence {
    /// With the sounds that go with the ways in, as clips of their own: for who hears it.
    pub fn sounded(&self) -> Self {
        let mut out = self.clone();
        let Some(track) = out.tracks.iter().find(|t| t.id == "a2" && !t.off) else {
            return out;
        };
        let track = track.id.clone();
        for c in &self.clips {
            let way = c.into.as_deref().and_then(transition);
            let Some((way, sound)) = way.and_then(|w| Some((w.clone(), w.sound?))) else {
                continue;
            };
            let start = (c.start - way.len * way.ahead).max(0.0);
            let mut s = Clip::new(format!("{}~in", c.id), &track, start, start + SOUND_S);
            s.asset = sound.strip_prefix('a').and_then(|n| n.parse().ok());
            s.file = s.asset.is_none().then_some(sound);
            out.clips.push(s);
        }
        out
    }
}

/// The longest a sound of a way in is heard.
const SOUND_S: f64 = 4.0;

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
    "cover-up",
    "cover-down",
    "reveal-left",
    "reveal-right",
    "reveal-up",
    "reveal-down",
    "wipe-left",
    "wipe-right",
    "wipe-up",
    "wipe-down",
    "zoom",
    "flash",
    "dip",
    "iris",
    "blur",
    "slice",
    "dissolve",
];
