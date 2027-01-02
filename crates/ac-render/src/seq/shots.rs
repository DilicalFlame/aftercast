//! What of a track shows when, along the edit.

use super::*;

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
pub(super) enum What {
    /// The recording's picture, or black.
    Gap,
    Clip(usize),
}

/// A stretch of the scenes track, in seconds of the edit.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Shot {
    pub(super) from: f64,
    pub(super) to: f64,
    pub(super) what: What,
    /// The transition into it from the shot before, and its length.
    pub(super) into: Option<Way>,
    /// How much of that transition comes before the cut: what it shows begins so much earlier.
    pub(super) lead: f64,
    /// How close the recording's picture is here, and about which point: see [`Punch`].
    pub(super) close: [f64; 3],
}

/// The scenes track laid out over the edit: shots end to end from 0 to `length`, a clip
/// that overlaps the one before starting where that one ends.
/// A track's clips with the lane each lies in: one that overlaps others goes in the first
/// lane free of them, in the order they are listed, and a higher lane lies in front. The
/// editor works them out the same way (`lanes` in `seq.svelte.js`).
pub(super) fn lanes(seq: &Sequence, track: &str, plan: &[Seg], length: f64) -> Vec<(usize, usize)> {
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

pub(super) fn shots(seq: &Sequence, track: &str, plan: &[Seg], length: f64) -> Vec<Shot> {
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
                lead: 0.0,
                close: [1.0, 0.5, 0.5],
            });
        } else if let Some(last) = out.last_mut() {
            last.to = a; // a sliver too short to show goes to the shot before
        }
        out.push(Shot {
            from: if out.is_empty() { 0.0 } else { a },
            to: b,
            what: What::Clip(i),
            into: None,
            lead: 0.0,
            close: [1.0, 0.5, 0.5],
        });
        at = b;
    }
    if length - at >= frame || out.is_empty() {
        out.push(Shot {
            from: at,
            to: length,
            what: What::Gap,
            into: None,
            lead: 0.0,
            close: [1.0, 0.5, 0.5],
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
        let before = (out[k - 1].to - out[k - 1].from) * 0.9;
        let Some(mut way) = named.and_then(transition) else {
            continue;
        };
        let lead = (way.len * way.ahead).min(before);
        way.len = way.len.min(room + lead);
        if way.len < 2.0 * frame {
            continue;
        }
        out[k - 1].to -= lead;
        out[k].from -= lead;
        (out[k].lead, out[k].into) = (lead, Some(way));
    }
    out
}

/// A path as a filter reads it inside quotes: `/` for `\`, the drive's colon escaped.
pub(super) fn quoted(p: &Path) -> String {
    let s = p.to_string_lossy().replace('\\', "/").replace(':', "\\:");
    format!("'{}'", s.replace('\'', "'\\\\''"))
}

/// The view's zoom and its place over a picture `w0` seconds into a time on screen of
/// `span` seconds, as zoompan's expressions.
pub(super) fn moving(m: Move, w0: f64, span: f64, fps: f64, w: u32, h: u32) -> String {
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
#[derive(Debug, Clone, PartialEq)]
pub struct Look {
    pub w: u32,
    pub h: u32,
    pub fps: f64,
    pub draft: bool,
    /// Filters over the finished picture, at the times of the video; none: empty.
    pub burn: String,
    /// How the picture is packed; none: by the settings.
    pub codec: Option<Vec<String>>,
}

impl Look {
    pub fn of(asked: &ac_core::config::Asked, seq: &Sequence, draft: bool) -> Self {
        let [w, h] = asked.size.filter(|_| !draft).unwrap_or(seq.size);
        if !draft {
            return Self {
                w,
                h,
                fps: asked.fps.unwrap_or(seq.fps),
                draft,
                burn: String::new(),
                codec: None,
            };
        }
        // 360 lines high, in the frame's shape.
        let even = |v: f64| ((v / 2.0).round() as u32).max(1) * 2;
        Self {
            w: even(360.0 * f64::from(w) / f64::from(h)),
            h: 360,
            fps: seq.fps.min(30.0),
            draft,
            burn: String::new(),
            codec: None,
        }
    }

    /// A moving picture is drawn larger first, so the zoom glides (zoompan steps in whole
    /// pixels).
    pub(super) fn over(&self) -> u32 {
        if self.draft { 4 } else { 2 }
    }

    /// By the settings, unless an export has its own; a draft smaller and rougher.
    pub(super) fn codec(&self, ctx: &Ctx) -> Vec<String> {
        use crate::export::{Codec, encoders};
        match &self.codec {
            _ if self.draft => encoders::args(ctx, Codec::H264, 31, None, true),
            Some(own) => own.clone(),
            None => crate::video_codec(ctx),
        }
    }
}
