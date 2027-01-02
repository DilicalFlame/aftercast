//! What a recording seems to need put right: hum, clicks, crackle, sharp S. Heard once.

use super::*;
use rustfft::{FftPlanner, num_complex::Complex};

const RATE: usize = 48000;
/// As much of it is listened to.
const LISTEN_S: f64 = 300.0;

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct Needs {
    /// The mains it hums at, in hertz.
    pub hum: Option<f64>,
    pub clicks: bool,
    pub crackle: bool,
    pub ess: bool,
}

/// What a file needs, kept in the project.
pub fn needs(ctx: &mut Ctx, file: &Path) -> Result<Needs> {
    let kept = ctx.derived("needs.json");
    let key = format!("{} {}", file.display(), stamp(file));
    let mut all: std::collections::BTreeMap<String, Needs> =
        ac_post::read_json(&kept).unwrap_or_default();
    if let Some(n) = all.get(&key) {
        return Ok(*n);
    }
    let out = ctx.derived("needs.s16");
    ctx.begin_task("needs", ctx.derived("logs/sound.log"));
    let mut args: Vec<OsString> = vec!["-t".into(), LISTEN_S.to_string().into(), "-i".into()];
    args.extend([file.into(), "-vn".into()]);
    args.extend(["-ac", "1", "-ar", "48000", "-f", "s16le"].map(OsString::from));
    args.push(out.clone().into());
    let r = tool::ffmpeg(ctx, args, 0.0);
    ctx.end();
    r?;
    let bytes = fs::read(&out).map_err(|e| e.to_string())?;
    let _ = fs::remove_file(&out);
    let one = |b: &[u8]| f32::from(i16::from_le_bytes([b[0], b[1]])) / 32768.0;
    let pcm: Vec<f32> = bytes.chunks_exact(2).map(one).collect();
    let n = heard(&pcm);
    all.insert(key, n);
    ac_post::write_json(&kept, &all)?;
    Ok(n)
}

// ponytail: rules of thumb, set by made up faults on speech. A light that is wrong costs a look.
fn heard(pcm: &[f32]) -> Needs {
    let minutes = (pcm.len() as f64 / RATE as f64 / 60.0).max(1.0 / 60.0);
    Needs {
        hum: hum(pcm),
        clicks: clicks(pcm) as f64 / minutes > 6.0,
        crackle: flat(pcm) as f64 / minutes > 10.0,
        ess: sharp(pcm),
    }
}

/// The mains: at 50 or 60 hertz and its multiples, steady even where nobody speaks.
fn hum(pcm: &[f32]) -> Option<f64> {
    let spectra = spectra(pcm, RATE, 48000);
    // Of each height what is there nearly all the time, which speech is not.
    let steady = |hz: usize| {
        let mut all: Vec<f32> = spectra.iter().map(|s| s[hz]).collect();
        all.sort_by(f32::total_cmp);
        all.get(all.len() / 5).copied().unwrap_or(0.0)
    };
    let over = |hz: usize| {
        let beside = [hz - 7, hz - 5, hz + 5, hz + 7].map(steady);
        let beside = beside.iter().sum::<f32>() / 4.0;
        (steady(hz) > 1e-9).then(|| steady(hz) / beside.max(1e-12))
    };
    let count = |mains: usize| {
        let strong = |k: &usize| over(mains * k).is_some_and(|r| r > 20.0);
        (1..=4).filter(strong).count()
    };
    let (a, b) = (count(50), count(60));
    match a.max(b) {
        0 => None,
        _ if a >= b => Some(50.0),
        _ => Some(60.0),
    }
}

/// The power at each hertz (`size` to a second) of windows that follow each other.
fn spectra(pcm: &[f32], size: usize, step: usize) -> Vec<Vec<f32>> {
    let fft = FftPlanner::<f32>::new().plan_fft_forward(size);
    let hann = |i: usize| 0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / size as f32).cos();
    let starts = (0..(pcm.len() + 1).saturating_sub(size)).step_by(step);
    (starts.map(|at| {
        let part = pcm[at..at + size].iter().enumerate();
        let mut buf: Vec<Complex<f32>> =
            part.map(|(i, v)| Complex::new(v * hann(i), 0.0)).collect();
        fft.process(&mut buf);
        let scale = 4.0 / (size as f32 * size as f32);
        buf[..size / 2]
            .iter()
            .map(|c| c.norm_sqr() * scale)
            .collect()
    }))
    .collect()
}

/// Jumps of a few samples that the sound around them does not make.
fn clicks(pcm: &[f32]) -> usize {
    const AROUND: usize = 480;
    let turn: Vec<f32> = pcm.windows(3).map(|w| w[0] - 2.0 * w[1] + w[2]).collect();
    let mut n = 0;
    for part in turn.chunks(AROUND) {
        let mut sizes: Vec<f32> = part.iter().map(|v| v.abs()).collect();
        sizes.sort_by(f32::total_cmp);
        let usual = sizes[sizes.len() * 9 / 10].max(1e-3);
        let big = part.iter().filter(|v| v.abs() > usual * 12.0).count();
        n += usize::from((1..=12).contains(&big));
    }
    n
}

/// Tops cut off flat: samples in a row at the highest there is.
fn flat(pcm: &[f32]) -> usize {
    let top = pcm.iter().fold(0.0_f32, |m, v| m.max(v.abs()));
    if top < 0.3 {
        return 0;
    }
    let (mut n, mut run) = (0, 0);
    for v in pcm {
        run = if v.abs() > top * 0.995 { run + 1 } else { 0 };
        n += usize::from(run == 4);
    }
    n
}

/// Whether what is above 5 kilohertz now and then is about as loud as the voice itself.
fn sharp(pcm: &[f32]) -> bool {
    let all = spectra(pcm, 1024, 1024);
    let band = |s: &[f32], from: usize, to: usize| {
        s[from * 1024 / RATE..to * 1024 / RATE].iter().sum::<f32>()
    };
    let mut voice: Vec<f32> = all.iter().map(|s| band(s, 100, 4000)).collect();
    let mut high: Vec<f32> = all.iter().map(|s| band(s, 5500, 11_000)).collect();
    voice.sort_by(f32::total_cmp);
    high.sort_by(f32::total_cmp);
    let at = |v: &[f32], f: f64| v.get((v.len() as f64 * f) as usize).copied().unwrap_or(0.0);
    at(&voice, 0.8) > 1e-6 && at(&high, 0.97) > at(&voice, 0.8) * 0.5
}

#[test]
fn what_is_wrong_is_heard() {
    // Something like a voice: tones that come and go, with a little noise.
    let mut seed = 1_u32;
    let mut noise = move || {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        seed as f32 / u32::MAX as f32 - 0.5
    };
    let plain: Vec<f32> = (0..RATE * 20)
        .map(|i| {
            let t = i as f32 / RATE as f32;
            let on = f32::from(u8::from(t % 1.0 < 0.6));
            let wave = |hz: f32| (std::f32::consts::TAU * hz * t).sin();
            on * 0.2 * (wave(170.0) + 0.5 * wave(510.0)) + 0.002 * noise()
        })
        .collect();
    assert_eq!(heard(&plain), Needs::default());
    let with = |f: &dyn Fn(usize, f32) -> f32| -> Needs {
        heard(
            &plain
                .iter()
                .enumerate()
                .map(|(i, v)| f(i, *v))
                .collect::<Vec<_>>(),
        )
    };
    for mains in [50.0, 60.0] {
        let hums =
            with(&|i, v| v + 0.01 * (std::f32::consts::TAU * mains * i as f32 / RATE as f32).sin());
        assert_eq!(hums.hum, Some(f64::from(mains)));
    }
    assert!(with(&|i, v| if i % 90_000 == 500 { v + 0.3 } else { v }).clicks);
    assert!(with(&|_, v| (v * 3.0).clamp(-0.5, 0.5)).crackle);
}
