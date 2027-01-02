//! A sound put somewhere: a hall, a phone, the room next door. Each place is a short file, what
//! it makes of one clap, worked out here once; the page plays the same files.

use super::*;

const RATE: f64 = 48_000.0;
/// Counted up when a place sounds different from before.
const VERSION: u32 = 1;

/// How long a place rings on in seconds, low and high; how late that begins; and what it lets
/// through: from and to which hertz, each kept so many times.
struct Place {
    name: &'static str,
    ring: (f64, f64),
    after: f64,
    lets: Option<(f64, f64, usize)>,
    /// How loud the first sound is beside what rings.
    first: f64,
}

const PLACES: [Place; 6] = [
    Place {
        name: "hall",
        ring: (2.4, 0.9),
        after: 0.022,
        lets: None,
        first: 0.0,
    },
    Place {
        name: "church",
        ring: (5.0, 1.6),
        after: 0.04,
        lets: None,
        first: 0.0,
    },
    Place {
        name: "room",
        ring: (0.45, 0.25),
        after: 0.004,
        lets: None,
        first: 0.0,
    },
    Place {
        name: "phone",
        ring: (0.0, 0.0),
        after: 0.0,
        lets: Some((320.0, 3300.0, 3)),
        first: 1.0,
    },
    Place {
        name: "radio",
        ring: (0.06, 0.05),
        after: 0.001,
        lets: Some((180.0, 5000.0, 2)),
        first: 1.0,
    },
    Place {
        name: "next-door",
        ring: (0.6, 0.2),
        after: 0.006,
        lets: Some((70.0, 420.0, 2)),
        first: 0.9,
    },
];

/// The names a place goes by.
pub fn names() -> impl Iterator<Item = &'static str> {
    PLACES.iter().map(|p| p.name)
}

impl Place {
    fn named(name: &str) -> Option<&'static Self> {
        PLACES.iter().find(|p| p.name == name)
    }

    /// What is heard of one clap, left or right: as loud in all as the clap was.
    fn clap(&self, side: u32) -> Vec<f32> {
        let long = self.after + self.ring.0 * 1.1;
        let n = ((long.max(0.05)) * RATE) as usize;
        let mut seed = 0x9e37 + side * 7919;
        let mut noise = || {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            f64::from(seed >> 8) / f64::from(1 << 23) - 1.0
        };
        // High sounds die away sooner: two kinds of noise, each at its own pace.
        let from = (self.after * RATE) as usize;
        let mut low = 0.0;
        let falls = |t: f64, ring: f64| 10_f64.powf(-3.0 * t / ring.max(1e-3));
        let mut out: Vec<f64> = (0..n)
            .map(|i| {
                if i < from || self.ring.0 == 0.0 {
                    return 0.0;
                }
                let (t, v) = ((i - from) as f64 / RATE, noise());
                low += 0.22 * (v - low);
                let in_ = (t / 0.004).min(1.0);
                in_ * (2.2 * low * falls(t, self.ring.0) + 0.5 * (v - low) * falls(t, self.ring.1))
            })
            .collect();
        let size = |v: &[f64]| v.iter().map(|x| x * x).sum::<f64>().sqrt().max(1e-9);
        let rings = (1.0 - self.first * self.first).max(0.0).sqrt() / size(&out);
        out.iter_mut().for_each(|v| *v *= rings);
        out[0] += self.first;
        if let Some((low, high, times)) = self.lets {
            for _ in 0..times {
                filter(&mut out, low, true);
                filter(&mut out, high, false);
            }
            // What is left out is not made up for: a phone is quieter too, by no more than half.
            let now = size(&out).max(0.35);
            out.iter_mut().for_each(|v| *v *= 0.8 / now);
        }
        out.iter().map(|v| *v as f32).collect()
    }
}

/// A plain cut, 12 dB an octave.
fn filter(x: &mut [f64], hz: f64, above: bool) {
    let w = std::f64::consts::TAU * hz / RATE;
    let (c, a) = (w.cos(), w.sin() / std::f64::consts::SQRT_2);
    let b1 = if above { -(1.0 + c) } else { 1.0 - c };
    let (b0, a0) = (b1.abs() / 2.0, 1.0 + a);
    let (mut x1, mut x2, mut y1, mut y2) = (0.0, 0.0, 0.0, 0.0);
    for v in x {
        let y = (b0 * *v + b1 * x1 + b0 * x2 + 2.0 * c * y1 - (1.0 - a) * y2) / a0;
        (x2, x1, y2, y1) = (x1, *v, y1, y);
        *v = y;
    }
}

/// A place's file, made the first time it is asked for.
pub fn place(home: &ac_core::home::Home, name: &str) -> Result<PathBuf> {
    let p = Place::named(name).ok_or_else(|| {
        let all: Vec<_> = names().collect();
        format!("{name}: the places are {}", all.join(", "))
    })?;
    let file = folder(home).join(format!("{name}.wav"));
    if file.exists() {
        return Ok(file);
    }
    let (l, r) = (p.clap(0), p.clap(1));
    let mut all = Vec::with_capacity(44 + l.len() * 8);
    let size = (l.len() * 8) as u32;
    all.extend(b"RIFF");
    all.extend((size + 36).to_le_bytes());
    all.extend(b"WAVEfmt ");
    all.extend(16_u32.to_le_bytes());
    all.extend([3, 0, 2, 0]); // as floats, two sides
    all.extend(48_000_u32.to_le_bytes());
    all.extend((48_000_u32 * 8).to_le_bytes());
    all.extend([8, 0, 32, 0]);
    all.extend(b"data");
    all.extend(size.to_le_bytes());
    for (a, b) in l.iter().zip(&r) {
        all.extend(a.to_le_bytes());
        all.extend(b.to_le_bytes());
    }
    fs::create_dir_all(folder(home)).map_err(|e| e.to_string())?;
    ac_core::write_atomic(&file, &all).map_err(|e| e.to_string())?;
    Ok(file)
}

pub(super) fn folder(home: &ac_core::home::Home) -> PathBuf {
    home.join(&format!("state/places-{VERSION}"))
}

/// How long it rings on after the sound has ended.
pub(super) fn rings(name: &str) -> f64 {
    Place::named(name).map_or(0.0, |p| p.after + p.ring.0)
}

/// Where the sound itself goes on beside the place, and where only the place is heard.
pub(super) fn beside(name: &str) -> bool {
    Place::named(name).is_some_and(|p| p.lets.is_none())
}

#[test]
fn a_hall_rings_on_after_the_clip() {
    let home = std::env::temp_dir().join(format!("ac-places-{}", std::process::id()));
    let file = place(&ac_core::home::Home::new(&home), "hall").unwrap();
    let at = file.parent().unwrap();
    let mut values = serde_json::Map::new();
    values.insert("in".into(), "hall".into());
    let chain = [step("place", values)];
    assert!((chain::tail(&chain) - 2.422).abs() < 1e-9);
    // A second of a tone, and what there is a second after it.
    let graph = format!(
        "sine=f=500:r=48000:d=1,{STEREO},apad=pad_dur=3{},astats=metadata=1:reset=1,ametadata=print:key=lavfi.astats.Overall.RMS_level:file=-",
        chain::filters(&chain, "x", at),
    );
    let out = std::process::Command::new("ffmpeg")
        .args([
            "-v", "error", "-f", "lavfi", "-i", &graph, "-f", "null", "-",
        ])
        .output();
    let Ok(out) = out else { return }; // no ffmpeg here
    let _ = fs::remove_dir_all(&home);
    let said = String::from_utf8_lossy(&out.stdout);
    let mut at = 0.0;
    let mut loud = Vec::new();
    for l in said.lines() {
        if let Some(t) = l.split("pts_time:").nth(1) {
            at = t.trim().parse::<f64>().unwrap();
        } else if let Some(v) = l.split("RMS_level=").nth(1) {
            loud.push((at, v.parse::<f64>().unwrap_or(-120.0)));
        }
    }
    let near = |t: f64| loud.iter().find(|l| l.0 >= t).unwrap().1;
    let (is, after, gone) = (near(0.5), near(1.5), near(3.6));
    assert!(after < is - 8.0 && after > is - 35.0, "{is} {after}");
    assert!(
        gone < is - 60.0,
        "{is} {gone} {}",
        String::from_utf8_lossy(&out.stderr)
    );
}
