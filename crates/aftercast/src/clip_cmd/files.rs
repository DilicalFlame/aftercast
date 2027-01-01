//! What a change needs of the files themselves: the picture a clip stands still on, and where
//! another take of the same sound begins.

use std::fs;
use std::path::Path;
use std::process::Command;

use ac_render::seq::{Media, MediaKind};
use sha2::{Digest, Sha256};

use super::Words;

/// Samples a second sounds are compared at, and how many make one step of their loudness.
const RATE: usize = 8000;
const STEP: usize = 80;
/// How much alike two sounds are at least, 0 to 1, to be the same one.
const ALIKE: f64 = 0.5;

/// The picture at `at` seconds of a video, whole, as a file of the project: its name there.
pub(super) fn still(ffmpeg: &Path, dir: &Path, m: &Media, at: f64) -> Words<String> {
    if m.kind != MediaKind::Video {
        return Err("Only a video stands still: pick one first".into());
    }
    let of = format!("{}|{at:.4}", m.path.display());
    let name: String = Sha256::digest(of)
        .iter()
        .take(8)
        .map(|b| format!("{b:02x}"))
        .collect();
    let file = format!("elements/still-{name}.png");
    fs::create_dir_all(dir.join("elements")).map_err(|e| e.to_string())?;
    let out = Command::new(ffmpeg)
        .args(["-v", "error", "-y", "-ss", &format!("{at:.4}"), "-i"])
        .arg(&m.path)
        .args(["-frames:v", "1"])
        .arg(dir.join(&file))
        .output()
        .map_err(|e| format!("ffmpeg did not start: {e}"))?;
    match dir.join(&file).is_file() {
        true => Ok(file),
        false => Err(format!(
            "There is no picture there. {}",
            String::from_utf8_lossy(&out.stderr).trim()
        )),
    }
}

/// The sound of a file as samples, from `from`, `len` seconds of it or all.
fn samples(ffmpeg: &Path, path: &Path, from: f64, len: Option<f64>) -> Words<Vec<f32>> {
    let mut cmd = Command::new(ffmpeg);
    cmd.args(["-v", "error", "-ss", &format!("{from:.4}")]);
    if let Some(len) = len {
        cmd.args(["-t", &format!("{len:.4}")]);
    }
    let out = cmd
        .arg("-i")
        .arg(path)
        .args([
            "-vn",
            "-ac",
            "1",
            "-ar",
            &RATE.to_string(),
            "-f",
            "s16le",
            "-",
        ])
        .output()
        .map_err(|e| format!("ffmpeg did not start: {e}"))?;
    let all = out.stdout.chunks_exact(2);
    Ok(all
        .map(|b| f32::from(i16::from_le_bytes([b[0], b[1]])))
        .collect())
}

/// How alike `a` is to each stretch of `b` as long as it, and where the most: 0 to 1.
fn best(a: &[f32], b: &[f32], places: std::ops::Range<usize>) -> Option<(usize, f64)> {
    let n = a.len() as f64;
    let mean = a.iter().map(|v| f64::from(*v)).sum::<f64>() / n;
    let a: Vec<f64> = a.iter().map(|v| f64::from(*v) - mean).collect();
    let size = a.iter().map(|v| v * v).sum::<f64>();
    let places = places.start..places.end.min((b.len() + 1).saturating_sub(a.len()));
    let score = |at: usize| {
        let here = &b[at..at + a.len()];
        let (mut dot, mut sum, mut all) = (0.0, 0.0, 0.0);
        for (x, y) in a.iter().zip(here) {
            let y = f64::from(*y);
            (dot, sum, all) = (dot + x * y, sum + y, all + y * y);
        }
        dot / (size * (all - sum * sum / n)).max(1e-9).sqrt()
    };
    places
        .map(|at| (at, score(at)))
        .max_by(|p, q| p.1.total_cmp(&q.1))
}

/// The second of `b` where it sounds as `a` does from `from` on, for `len` seconds: by how
/// loud both are, and then by the sound itself.
// ponytail: every place is tried, a second or two for an hour; an FFT when whole days are matched.
pub(super) fn same_sound(ffmpeg: &Path, a: &Path, (from, len): (f64, f64), b: &Path) -> Words<f64> {
    let none = || "They do not sound alike: put it in from its start, and slip it".to_owned();
    let a = samples(ffmpeg, a, from, Some(len.min(30.0)))?;
    let b = samples(ffmpeg, b, 0.0, None)?;
    let loud = |s: &[f32]| -> Vec<f32> {
        let of = |w: &[f32]| (w.iter().map(|v| v * v).sum::<f32>() / STEP as f32).sqrt();
        s.chunks_exact(STEP).map(|w| (of(w) + 1.0).ln()).collect()
    };
    let (la, lb) = (loud(&a), loud(&b));
    if la.len() < 20 {
        return Err(none());
    }
    let (at, alike) = best(&la, &lb, 0..usize::MAX).ok_or_else(none)?;
    if alike < ALIKE {
        return Err(none());
    }
    let near = at * STEP;
    let (at, _) = best(&a, &b, near.saturating_sub(STEP)..near + STEP + 1).unwrap_or((near, 0.0));
    Ok(at as f64 / RATE as f64)
}
