//! What a sound is, by listening to it: where its beats and bars are, what each of them is like,
//! and whether it is speech, music, an effect or a room. Heard once for each file.

use std::ffi::OsString;
use std::fs;
use std::path::Path;

use ac_post::{Ctx, tool};
use rustfft::{FftPlanner, num_complex::Complex};
use serde::{Deserialize, Serialize};

use crate::Result;
use crate::seq::slices::{hash, stamp};

mod beats;
mod fit;
mod kind;
pub use fit::{Fitted, fit};
pub use kind::Kind;

const RATE: usize = 24_000;
/// A hundred looks a second.
const HOP: usize = 240;
const SIZE: usize = 2048;
/// More of a file than this is not listened to.
const MOST_S: f64 = 1200.0;
/// Counted up when what is heard changes: what was kept from before is heard again.
const VERSION: u32 = 1;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Heard {
    version: u32,
    /// Seconds of the file.
    pub length: f64,
    /// Beats, in seconds of the file. None where it has no steady ones.
    pub beats: Vec<f64>,
    /// Which beat is the first of a bar, and how many make one.
    pub first: usize,
    pub meter: usize,
    pub bpm: f64,
    pub kind: Kind,
    /// How sure that is, 0 to 1.
    pub sure: f64,
    /// What each beat is like: its notes and its colour. For finding places that sound alike.
    pub like: Vec<Vec<f32>>,
}

impl Heard {
    /// The beats that begin a bar.
    pub fn bars(&self) -> impl Iterator<Item = (usize, f64)> {
        let (first, meter) = (self.first, self.meter.max(1));
        let all = self.beats.iter().copied().enumerate();
        all.filter(move |(i, _)| *i >= first && (i - first) % meter == 0)
    }
}

/// Listens to a file, or says what was heard of it before.
pub fn listen(ctx: &mut Ctx, file: &Path) -> Result<Heard> {
    let key = hash(&format!("{} {}", file.display(), stamp(file)));
    let kept = ctx.home.join("state/heard").join(format!("{key}.json"));
    if let Ok(h) = ac_post::read_json::<Heard>(&kept)
        && h.version == VERSION
    {
        return Ok(h);
    }
    let out = ctx.derived(&format!("listen-{key}.s16"));
    ctx.begin_task("listening", ctx.derived("logs/sound.log"));
    let mut args: Vec<OsString> = vec!["-t".into(), MOST_S.to_string().into(), "-i".into()];
    args.extend([file.into(), "-vn".into()]);
    args.extend(["-ac", "1", "-ar", "24000", "-f", "s16le"].map(OsString::from));
    args.push(out.clone().into());
    let r = tool::ffmpeg(ctx, args, 0.0);
    ctx.end();
    r?;
    let bytes = fs::read(&out).map_err(|e| e.to_string())?;
    let _ = fs::remove_file(&out);
    let one = |b: &[u8]| f32::from(i16::from_le_bytes([b[0], b[1]])) / 32768.0;
    let pcm: Vec<f32> = bytes.chunks_exact(2).map(one).collect();
    let h = heard(&pcm);
    let _ = fs::create_dir_all(kept.parent().expect("has a parent"));
    ac_post::write_json(&kept, &h)?;
    Ok(h)
}

/// The same of samples, 24000 a second.
pub fn heard(pcm: &[f32]) -> Heard {
    let looks = looks(pcm);
    let (beats, steady) = beats::beats(&looks, pcm);
    let (kind, sure) = kind::kind(&looks, pcm, steady);
    // A voice or a door has no beat, whatever a count of its loud moments says.
    let beats = match steady > 0.25 && !matches!(kind, Kind::Room) {
        true => beats,
        false => Vec::new(),
    };
    let like = beats::like(&looks, &beats);
    let (first, meter) = beats::bars(&looks, &beats, &like);
    let gaps: Vec<f64> = beats.windows(2).map(|w| w[1] - w[0]).collect();
    Heard {
        version: VERSION,
        length: pcm.len() as f64 / RATE as f64,
        bpm: middle(&gaps).map_or(0.0, |g| (600.0 / g).round() / 10.0),
        beats,
        first,
        meter,
        kind,
        sure,
        like,
    }
}

/// What a moment sounds like: its bands from low to high (dB), and its twelve notes.
struct Look {
    bands: [f32; BANDS],
    notes: [f32; 12],
    /// All of it, as a power.
    power: f32,
}

const BANDS: usize = 24;

fn looks(pcm: &[f32]) -> Vec<Look> {
    let fft = FftPlanner::<f32>::new().plan_fft_forward(SIZE);
    let window: Vec<f32> = (0..SIZE)
        .map(|i| 0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / SIZE as f32).cos())
        .collect();
    let hz = |bin: usize| bin as f32 * RATE as f32 / SIZE as f32;
    // Bands as wide as the ear's: from 60 hertz to 11000.
    let mel = |hz: f32| (1.0 + hz / 700.0).ln();
    let (low, high) = (mel(60.0), mel(11_000.0));
    let band = |bin: usize| ((mel(hz(bin)) - low) / (high - low) * BANDS as f32).floor();
    let bands: Vec<f32> = (0..SIZE / 2).map(band).collect();
    let note = |bin: usize| {
        (hz(bin) / 440.0)
            .log2()
            .mul_add(12.0, 0.0)
            .round()
            .rem_euclid(12.0)
    };
    let notes: Vec<Option<usize>> = (0..SIZE / 2)
        .map(|b| (100.0..3000.0).contains(&hz(b)).then(|| note(b) as usize))
        .collect();
    let mut buf = vec![Complex::default(); SIZE];
    (0..pcm.len().div_ceil(HOP))
        .map(|k| {
            // The window stands over the moment it is about.
            let from = (k * HOP) as isize - (SIZE / 2) as isize;
            for (i, b) in buf.iter_mut().enumerate() {
                let v = usize::try_from(from + i as isize).ok();
                let v = v.and_then(|i| pcm.get(i)).copied().unwrap_or(0.0);
                *b = Complex::new(v * window[i], 0.0);
            }
            fft.process(&mut buf);
            let mut look = Look {
                bands: [1e-9; BANDS],
                notes: [0.0; 12],
                power: 0.0,
            };
            for bin in 2..SIZE / 2 {
                let p = buf[bin].norm_sqr() / (SIZE * SIZE / 16) as f32;
                look.power += p;
                if bands[bin] >= 0.0 && (bands[bin] as usize) < BANDS {
                    look.bands[bands[bin] as usize] += p;
                }
                if let Some(n) = notes[bin] {
                    look.notes[n] += p.sqrt();
                }
            }
            look.bands = look.bands.map(|p| 10.0 * p.log10());
            look
        })
        .collect()
}

fn middle(all: &[f64]) -> Option<f64> {
    let mut all = all.to_vec();
    all.sort_by(f64::total_cmp);
    all.get(all.len() / 2).copied()
}

#[cfg(test)]
mod tests;
