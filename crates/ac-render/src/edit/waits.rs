//! Places where the voice waits: silence put between two sentences, so a clip can stand there.
//!
//! A wait is a moment of the recording ([`WAIT_S`], taken from a pause) that plays as long as
//! the wait is. So every second of it is a second of the recording too, and whatever turns the
//! one into the other (clips, captions, the page) reads it as it reads any other stretch.

use super::*;

/// How much of the recording a wait stands on.
pub const WAIT_S: f64 = 0.02;
/// The shortest and the longest one.
const LENGTHS: (f64, f64) = (0.1, 600.0);

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Wait {
    /// Second of the recording.
    pub at: f64,
    /// How long the voice waits.
    pub len: f64,
}

impl Wait {
    pub(super) fn span(&self) -> [f64; 2] {
        [self.at, self.at + WAIT_S]
    }

    pub(super) fn speed(&self) -> f64 {
        WAIT_S / self.len
    }
}

impl Seg {
    /// A stretch where the voice waits: silence, and the picture of its first frame held.
    pub fn waits(&self) -> bool {
        waits(self.speed)
    }
}

/// Whether a stretch this slow is a wait: nothing that is heard plays below half speed.
pub fn waits(speed: f64) -> bool {
    speed < 0.25
}

/// Makes the voice wait `len` seconds at `at` of the recording, or with none no more. Where it
/// waits already, for this long instead. Says where the wait is.
pub fn set_wait(dir: &Path, at: f64, len: Option<f64>, recorded: f64) -> Result<f64> {
    if !(at.is_finite() && at >= 0.0 && at <= recorded) {
        return Err("The voice can wait only where something was recorded".into());
    }
    let mut cuts = load(dir)?;
    let on = |w: &Wait| at > w.at - WAIT_S && at < w.at + 2.0 * WAIT_S;
    let was = cuts.waits.iter().position(on);
    let at = match was {
        Some(i) => cuts.waits.remove(i).at,
        // To the hundredth, as the stretches of a whole video are kept.
        None => ((at.min(recorded - WAIT_S - 0.01) * 100.0).round() / 100.0).max(0.0),
    };
    if let Some(len) = len {
        let len = (len.clamp(LENGTHS.0, LENGTHS.1) * 1000.0).round() / 1000.0;
        cuts.waits.push(Wait { at, len });
        cuts.waits.sort_by(|a, b| a.at.total_cmp(&b.at));
    } else if was.is_none() {
        return Err("The voice does not wait there".into());
    }
    save(dir, &cuts)?;
    Ok(at)
}
