//! The recording's picture a little closer at every other cut, so that a cut looks meant.

use super::*;

/// Kept as a rule and not as sizes of clips: when the cuts change, so does what is closer.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Punch {
    /// How large the picture is from one cut to the next, and from there to the one after.
    pub sizes: [f64; 2],
    /// What stays where it is, in parts of the frame: the face.
    #[serde(default = "face")]
    pub about: [f64; 2],
}

impl Punch {
    pub fn new(close: f64, about: Option<[f64; 2]>) -> Self {
        Self {
            sizes: [1.0, close],
            about: about.unwrap_or_else(face),
        }
    }
}

fn face() -> [f64; 2] {
    [0.5, 0.42]
}

/// The seconds of the edit where the recording goes on somewhere else.
pub fn cuts(plan: &[Seg]) -> Vec<f64> {
    let mut at = 0.0;
    let mut out = Vec::new();
    for (i, s) in plan.iter().enumerate() {
        if i > 0 && (s.start - plan[i - 1].end).abs() > 0.02 {
            out.push(at);
        }
        at += (s.end - s.start) / s.speed;
    }
    out
}

/// The stretches where the recording's picture shows, divided at its cuts, each at its size.
pub(super) fn punched(shots: Vec<Shot>, punch: &Punch, plan: &[Seg], fps: f64) -> Vec<Shot> {
    let cuts = cuts(plan);
    let [x, y] = punch.about.map(|v| v.clamp(0.0, 1.0));
    let close = |t: f64| {
        let n = cuts.iter().filter(|c| **c <= t + 0.001).count();
        [punch.sizes[n % 2].clamp(1.0, 4.0), x, y]
    };
    let mut out = Vec::new();
    for mut s in shots {
        if s.what != What::Gap {
            out.push(s);
            continue;
        }
        let end = s.to;
        // Not where it is still coming in, and no piece shorter than can be made.
        let first = s.from + s.into.as_ref().map_or(0.0, |w| w.len);
        let mut from = s.from;
        for c in &cuts {
            if *c < from.max(first) + 2.0 / fps || *c > end - 2.0 / fps {
                continue;
            }
            s.close = close(c - 1.0 / fps);
            s.to = *c;
            out.push(s.clone());
            (s.from, s.into, s.lead) = (*c, None, 0.0);
            from = *c;
        }
        s.close = close(from.max(first) + 2.0 / fps);
        s.to = end;
        out.push(s);
    }
    out
}

/// The filter that brings a picture of this size closer.
pub(super) fn closer([size, x, y]: [f64; 3], w: u32, h: u32) -> String {
    if (size - 1.0).abs() < 1e-4 {
        return String::new();
    }
    format!(",crop=iw/{size:.4}:ih/{size:.4}:(iw-ow)*{x:.4}:(ih-oh)*{y:.4},scale={w}:{h}")
}
