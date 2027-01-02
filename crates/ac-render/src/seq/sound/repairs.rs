//! What is wrong with a sound, put right before anything else is done with it: clicks, the
//! crackle of too loud, and stretches of one height turned down. In the file's own seconds.

use super::*;

/// The steps of a chain that are done on the file itself. The page cannot do the first two as it
/// plays: it is given the sound with them done ([`mend`]).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Repairs {
    clicks: f64,
    /// Done or not: there is no more or less of it.
    crackle: bool,
    parts: Vec<[f64; 5]>,
}

impl Repairs {
    pub fn of(chain: &[Step]) -> Self {
        let on = |name: &str| chain.iter().find(|s| s.on && s.name == name);
        let amount = |name: &str| on(name).map_or(0.0, |s| s.amount(0.5));
        let parts = on("parts").and_then(|s| s.values.get("boxes"));
        Self {
            clicks: amount("clicks"),
            crackle: amount("crackle") > 0.0,
            parts: parts
                .and_then(|v| serde_json::from_value(v.clone()).ok())
                .unwrap_or_default(),
        }
    }

    pub fn is_none(&self) -> bool {
        *self == Self::default()
    }

    /// Clicks and crackle alone, as ffmpeg has them, led by a comma.
    pub fn mended(&self) -> String {
        let mut f = String::new();
        // Once by what the voice around it is like, and once by no more than how big it is: in a
        // pause the first takes a click for the sound itself. The more, the smaller a click goes.
        if self.clicks > 0.0 {
            let (near, big) = (4.0 - 2.0 * self.clicks, 10.0 - 4.0 * self.clicks);
            let _ = write!(f, ",adeclick=t={near:.2}:b=2,adeclick=t={big:.2}:b=10:a=0");
        }
        // Small windows: wide ones take as long as the recording is, and are no better.
        if self.crackle {
            f.push_str(",adeclip=w=20:o=50:a=8");
        }
        f
    }

    /// All of them, for a recording that begins at nothing.
    pub fn voice(&self) -> String {
        self.within(0.0)
    }

    /// All of them, for a file read from `from`.
    pub(super) fn within(&self, from: f64) -> String {
        let mut f = self.mended();
        for b in &self.parts {
            let (a, z) = (b[0] - from, b[1] - from);
            if z <= 0.0 {
                continue;
            }
            for [hz, q, db] in bells(b) {
                let _ = write!(
                    f,
                    ",equalizer=f={hz:.1}:t=q:w={q:.3}:g={db:.2}:enable='between(t,{:.3},{z:.3})'",
                    a.max(0.0)
                );
            }
        }
        f
    }
}

/// A box (from, to, lowest hertz, highest, dB) as bells side by side, none wider than a third of
/// an octave: hertz, how narrow, dB. A deep one reaches far to its sides, so each is several of
/// at most 10 dB in one place.
pub(super) fn bells(b: &[f64; 5]) -> Vec<[f64; 3]> {
    let (low, high) = (b[2].clamp(20.0, 19_000.0), b[3].clamp(21.0, 20_000.0));
    let octaves = (high / low).log2().max(0.02);
    let n = (octaves * 3.0).ceil();
    let each = octaves / n;
    // How narrow a bell of so many octaves is.
    let q = 2_f64.powf(each).sqrt() / (2_f64.powf(each) - 1.0);
    let db = b[4].clamp(-60.0, 0.0);
    let deep = (db / -10.0).ceil();
    let bell = |i: usize| {
        let hz = low * 2_f64.powf(each * (i as f64 + 0.5));
        vec![[hz, q.min(40.0), db / deep]; deep as usize]
    };
    (0..n as usize).flat_map(bell).collect()
}

/// A file with its clicks and crackle taken out, for the page to play: made once.
pub fn mend(ctx: &mut Ctx, file: &Path, chain: &[Step]) -> Result<PathBuf> {
    let filter = Repairs::of(chain).mended();
    if filter.is_empty() {
        return Ok(file.to_owned());
    }
    let key = hash(&format!("{} {} {filter}", file.display(), stamp(file)));
    let out = ctx.derived(&format!("mended/{key}.webm"));
    edit::keep(ctx, &out, &key, |ctx, part| {
        ctx.begin_task("repair", ctx.derived("logs/sound.log"));
        let mut args: Vec<OsString> = vec!["-i".into(), file.into(), "-vn".into(), "-af".into()];
        args.push(format!("aresample=48000:async=1:first_pts=0,{STEREO}{filter}").into());
        args.extend(["-c:a", "libopus", "-b:a", "192k"].map(OsString::from));
        args.push(part.into());
        let r = tool::ffmpeg(ctx, args, 0.0).map(drop);
        ctx.end();
        r
    })
}
