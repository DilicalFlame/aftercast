//! Speech, music, an effect or a room: guessed from how a sound goes up and down.

use super::*;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Voice,
    Music,
    #[default]
    Effect,
    /// A place, or a steady sound: rain, a street, a fan.
    Room,
}

/// What each of the measures of a sound says for voice, music, effect and room: fitted on a
/// thousand free sounds in named folders and on speech. It is right about two times in three, and
/// for speech nine in ten.
// ponytail: a small model that was taught on sounds if that is too seldom; a click puts one
// right, and that is kept.
const BIAS: [f64; 4] = [-6.148, 0.642, 2.719, 2.787];
const SAYS: [[f64; 4]; 10] = [
    [2.7506, -0.2801, -1.3705, -1.1001],
    [-0.1442, -2.3162, 2.6239, -0.1635],
    [-3.6323, 6.4149, 0.699, -3.4816],
    [1.7607, -0.9295, -0.8632, 0.032],
    [-3.5451, -1.7033, 2.4171, 2.8313],
    [0.0304, 0.0199, 0.0045, -0.0547],
    [-6.8578, 0.6823, -2.3855, 8.5609],
    [-0.4784, 0.1072, 0.1393, 0.2318],
    [25.4394, 13.0089, 19.8727, -58.321],
    [-1.4204, 0.8554, 0.7795, -0.2145],
];

pub(super) fn kind(looks: &[Look], pcm: &[f32], steady: f64) -> (Kind, f64) {
    let length = pcm.len() as f64 / RATE as f64;
    let db: Vec<f32> = looks
        .iter()
        .map(|l| 10.0 * (l.power + 1e-10).log10())
        .collect();
    let top = db.iter().copied().fold(-100.0, f32::max);
    let on: Vec<usize> = (0..db.len()).filter(|k| db[*k] > top - 45.0).collect();
    if on.is_empty() {
        return (Kind::Room, 0.3);
    }
    let share = |n: usize, of: usize| n as f64 / of.max(1) as f64;
    // A voice stops between its words, many times in a second; music and rain go on.
    let quiet = share(db.iter().filter(|v| **v < top - 22.0).count(), db.len());
    // How much it is one clear set of notes: the strongest against all of them.
    let clear = on.iter().map(|k| {
        let all: f32 = looks[*k].notes.iter().sum();
        f64::from(looks[*k].notes.iter().copied().fold(0.0, f32::max) / all.max(1e-9))
    });
    let clear = clear.sum::<f64>() / on.len() as f64;
    // How much its colour goes from look to look: a voice's most, a fan's hardly.
    let change = on.iter().filter(|k| **k >= 5).map(|k| {
        let (a, b) = (&looks[*k].bands, &looks[*k - 5].bands);
        let off: f32 = a.iter().zip(b).map(|(x, y)| (x - y).abs().min(30.0)).sum();
        f64::from(off) / BANDS as f64
    });
    let change = change.sum::<f64>() / on.len() as f64;
    // Ups and downs of the whole at the pace of syllables.
    let moves = syllables(&db);
    let spread = {
        let mut all: Vec<f32> = on.iter().map(|k| db[*k]).collect();
        all.sort_by(f32::total_cmp);
        all[all.len() * 9 / 10] - all[all.len() / 10]
    };
    let (long, spread) = (length.max(0.2).ln(), f64::from(spread));
    let measures = [
        long,
        quiet,
        clear,
        change,
        moves,
        spread,
        steady,
        long * long,
        steady * clear,
        change * change / 10.0,
    ];
    let mut says = BIAS;
    for (m, of) in measures.iter().zip(SAYS) {
        (0..4).for_each(|i| says[i] += m * of[i]);
    }
    let top = says.iter().copied().fold(f64::MIN, f64::max);
    let all: f64 = says.iter().map(|s| (s - top).exp()).sum();
    let best = says.iter().position(|s| *s == top).unwrap_or(2);
    let kinds = [Kind::Voice, Kind::Music, Kind::Effect, Kind::Room];
    (kinds[best], (100.0 / all).round() / 100.0)
}

/// How much of the ups and downs of the loudness is at 2 to 8 in a second.
fn syllables(db: &[f32]) -> f64 {
    let size = 512;
    if db.len() < size {
        return 0.0;
    }
    let fft = FftPlanner::<f32>::new().plan_fft_forward(size);
    let (mut of, mut all) = (0.0, 0.0);
    for part in db.chunks_exact(size) {
        let low = part.iter().copied().fold(0.0, f32::min).max(-70.0);
        let level: Vec<f32> = part.iter().map(|v| v.max(low)).collect();
        let mid = level.iter().sum::<f32>() / size as f32;
        let mut buf: Vec<Complex<f32>> = level.iter().map(|v| Complex::new(v - mid, 0.0)).collect();
        fft.process(&mut buf);
        for (i, c) in buf.iter().enumerate().take(size / 4).skip(1) {
            let hz = i as f32 * 100.0 / size as f32;
            all += c.norm_sqr();
            if (2.0..8.0).contains(&hz) {
                of += c.norm_sqr();
            }
        }
    }
    f64::from(of / all.max(1e-9))
}
