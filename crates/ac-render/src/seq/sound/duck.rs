//! What goes down when you speak: the rule, made into a line from the times of the words, so that
//! it is down before the first of them is heard. The page draws and plays the same
//! (`app/src/editor/audio/duck.js`).

use super::*;

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Ducking {
    /// How many dB it goes down.
    pub by: f64,
    /// Seconds before the first word that it is down.
    pub before: f64,
    /// How long it takes to come back.
    pub back: f64,
    /// A pause shorter than this is no reason to come back.
    pub pause: f64,
}

impl Default for Ducking {
    fn default() -> Self {
        Self {
            by: 6.0,
            before: 0.25,
            back: 0.8,
            pause: 1.5,
        }
    }
}

/// How long it takes to go down.
const DOWN_S: f64 = 0.3;

/// The line, in dB, for `spoken`: stretches in order.
pub(super) fn line(spoken: &[(f64, f64)], how: &Ducking) -> Vec<Pt> {
    let (by, before) = (how.by.clamp(0.0, 60.0), how.before.clamp(0.0, 5.0));
    let back = how.back.clamp(0.05, 10.0);
    // It must have the time to come up and go down again.
    let least = how.pause.max(before + DOWN_S + back);
    let mut whole: Vec<(f64, f64)> = Vec::new();
    for &(a, b) in spoken {
        match whole.last_mut() {
            Some(l) if a - l.1 < least => l.1 = l.1.max(b),
            _ => whole.push((a, b)),
        }
    }
    let smooth = |at, v| Pt {
        at,
        v,
        ease: keys::Ease::Smooth,
    };
    let of = |(a, b): (f64, f64)| {
        [
            pt(a - before - DOWN_S, 0.0),
            smooth(a - before, -by),
            pt(b, -by),
            smooth(b + back, 0.0),
        ]
    };
    whole.into_iter().flat_map(of).collect()
}

/// Where words are heard, in seconds of the edit: what is cut out or silenced is not.
pub(super) fn spoken(place: &Path, dir: &Path, plan: &[Seg]) -> Vec<(f64, f64)> {
    let Ok(all) = ac_post::read_json::<edit::Chunks>(&dir.join("derived/chunks.json")) else {
        return Vec::new(); // no words are known: nothing goes down
    };
    let muted = edit::load(place).map_or(Vec::new(), |c| edit::muted(&c));
    let mut said: Vec<(f64, f64)> = Vec::new();
    for c in all.chunks.iter().filter(|c| !c.is_noise()) {
        match c.words.is_empty() {
            true => said.push((c.start, c.end)),
            false => said.extend(c.words.iter().map(|w| (w.s, w.e))),
        }
    }
    said.retain(|(a, b)| {
        let mid = (a + b) / 2.0;
        !muted.iter().any(|r| mid >= r[0] && mid < r[1])
    });
    let mut out = Vec::new();
    let mut at = 0.0;
    for s in plan {
        for (a, b) in &said {
            let (a, b) = (a.max(s.start), b.min(s.end));
            if b - a > 0.01 && !s.waits() {
                out.push((at + (a - s.start) / s.speed, at + (b - s.start) / s.speed));
            }
        }
        at += (s.end - s.start) / s.speed;
    }
    out.sort_by(|p, q| p.0.total_cmp(&q.0));
    out
}

#[test]
fn it_is_down_before_the_first_word_and_up_after_a_pause() {
    let how = Ducking::default();
    let l = line(&[(3.0, 3.4), (3.9, 5.0), (8.0, 9.0)], &how);
    let at = |t| keys::value(&l, t).unwrap();
    assert_eq!((at(2.0), at(2.75), at(3.0)), (0.0, -6.0, -6.0));
    // Half a second is no pause; three are.
    assert_eq!(at(3.65), -6.0);
    assert_eq!((at(5.0), at(5.8), at(7.75)), (-6.0, 0.0, -6.0));
    assert!(line(&[], &how).is_empty());
}
