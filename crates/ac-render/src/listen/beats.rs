//! The beats of a piece of music: how fast it goes, then the row of moments that is both even and
//! on what is struck (after D. Ellis, "Beat Tracking by Dynamic Programming", 2007).

use super::*;

/// The beats in seconds, and how steady they are, 0 to 1.
pub(super) fn beats(looks: &[Look], pcm: &[f32]) -> (Vec<f64>, f64) {
    let struck = struck(looks);
    if struck.len() < 300 || struck.iter().all(|v| *v == 0.0) {
        return (Vec::new(), 0.0);
    }
    let (period, steady) = pace(&struck);
    let row = row(&struck, period);
    let fine = |k: usize| finer(pcm, k as f64 * HOP as f64 / RATE as f64);
    (row.into_iter().map(fine).collect(), steady)
}

/// How much louder each moment gets in any band, as far over what is usual around it.
fn struck(looks: &[Look]) -> Vec<f32> {
    // What is 60 dB under the loudest is no stroke of anything.
    let top = looks.iter().flat_map(|l| l.bands).fold(-90.0, f32::max);
    let floor = top - 60.0;
    let mut up: Vec<f32> = vec![0.0; looks.len()];
    for k in 2..looks.len() {
        let of = looks[k].bands.iter().zip(&looks[k - 2].bands);
        up[k] = of
            .map(|(a, b)| (a.max(floor) - b.max(floor)).max(0.0))
            .sum();
    }
    let around = 50;
    let sums: Vec<f32> = std::iter::once(0.0)
        .chain(up.iter().scan(0.0, |s, v| {
            *s += v;
            Some(*s)
        }))
        .collect();
    let over: Vec<f32> = (0..up.len())
        .map(|k| {
            let (a, b) = (k.saturating_sub(around), (k + around).min(up.len()));
            (up[k] - (sums[b] - sums[a]) / (b - a) as f32).max(0.0)
        })
        .collect();
    let power = over.iter().map(|v| v * v).sum::<f32>() / over.len().max(1) as f32;
    let size = power.sqrt().max(1e-6);
    over.iter().map(|v| v / size).collect()
}

/// Looks from one beat to the next, and how much of the strokes comes back after so many.
fn pace(struck: &[f32]) -> (f64, f64) {
    let back = |lag: usize| -> f64 {
        let n = struck.len() - lag;
        let sum: f64 = (0..n)
            .map(|k| f64::from(struck[k]) * f64::from(struck[k + lag]))
            .sum();
        sum / n as f64
    };
    let all: Vec<f64> = (0..=250.min(struck.len() / 2)).map(back).collect();
    // A beat is mostly near two in a second; one that comes back after two and four as well is
    // one more likely.
    let at = |lag: usize| all.get(lag).copied().unwrap_or(0.0);
    let wanted = |lag: usize| {
        let far = (lag as f64 / 50.0).log2() / 0.9;
        (at(lag) + 0.5 * at(lag * 2).max(at(lag * 2 + 1))) * (-0.5 * far * far).exp()
    };
    let best = (28..=120.min(all.len().saturating_sub(2)))
        .max_by(|a, b| wanted(*a).total_cmp(&wanted(*b)))
        .unwrap_or(50);
    // Between two looks.
    let (a, b, c) = (at(best - 1), at(best), at(best + 1));
    let off = match a - 2.0 * b + c {
        d if d < 0.0 => (0.5 * (a - c) / d).clamp(-0.5, 0.5),
        _ => 0.0,
    };
    (best as f64 + off, (b / at(0).max(1e-9)).clamp(0.0, 1.0))
}

/// The looks the beats are at: for each the best one before it, about a period back.
fn row(struck: &[f32], period: f64) -> Vec<usize> {
    const TIGHT: f64 = 300.0;
    let (near, far) = ((period * 0.5) as usize, (period * 2.0) as usize);
    let mut score: Vec<f64> = struck.iter().map(|v| f64::from(*v)).collect();
    let mut from: Vec<Option<usize>> = vec![None; struck.len()];
    for k in near.max(1)..struck.len() {
        let best = (k.saturating_sub(far)..=k - near.max(1))
            .map(|j| {
                let off = ((k - j) as f64 / period).ln();
                (score[j] - TIGHT * off * off, j)
            })
            .max_by(|a, b| a.0.total_cmp(&b.0));
        if let Some((s, j)) = best.filter(|b| b.0 > 0.0) {
            score[k] += s;
            from[k] = Some(j);
        }
    }
    let last = score.len().saturating_sub(period.ceil() as usize);
    let end = (last..score.len()).max_by(|a, b| score[*a].total_cmp(&score[*b]));
    let mut out: Vec<usize> = std::iter::successors(end, |k| from[*k]).collect();
    out.reverse();
    // None before the first stroke or after the last: a beat there is only counted.
    let first = struck.iter().position(|v| *v > 1.0).unwrap_or(0);
    let last = struck.iter().rposition(|v| *v > 1.0).unwrap_or(0);
    out.retain(|k| (first..=last).contains(&(*k + 5)) || (first..=last).contains(k));
    out
}

/// The moment itself, near `at`: where the sound rises most, in steps of a millisecond. Where
/// nothing is struck it stays.
fn finer(pcm: &[f32], at: f64) -> f64 {
    const STEP: usize = RATE / 1000;
    const NEAR: usize = 30;
    let mid = (at * 1000.0).round() as usize;
    let power = |ms: usize| -> f32 {
        let part = pcm.get(ms * STEP..(ms + 1) * STEP).unwrap_or_default();
        part.iter().map(|v| v * v).sum()
    };
    let from = mid.saturating_sub(NEAR);
    let all: Vec<f32> = (from..mid + NEAR + 8).map(power).collect();
    let part = |a: usize, b: usize| all[a..b].iter().sum::<f32>();
    let rise =
        |i: usize| part(i, i + 6) - part(i.saturating_sub(6), i) * 6.0 / i.clamp(1, 6) as f32;
    let best = (1..all.len().saturating_sub(7)).max_by(|a, b| rise(*a).total_cmp(&rise(*b)));
    let usual = part(0, all.len()) / all.len().max(1) as f32 * 6.0;
    match best {
        Some(i) if rise(i) > usual => (from + i) as f64 / 1000.0,
        _ => at,
    }
}

/// What each beat is like until the next: its twelve notes and its colour, each of one size.
pub(super) fn like(looks: &[Look], beats: &[f64]) -> Vec<Vec<f32>> {
    let look = |t: f64| ((t * RATE as f64 / HOP as f64) as usize).min(looks.len());
    let ends = beats.iter().skip(1).copied();
    let ends = ends.chain(beats.last().map(|l| l + 0.5));
    (beats.iter().zip(ends))
        .map(|(a, b)| {
            let part = &looks[look(*a).min(looks.len().saturating_sub(1))..look(b).max(1)];
            let n = part.len().max(1) as f32;
            let mut notes: Vec<f32> = (0..12)
                .map(|i| part.iter().map(|l| l.notes[i]).sum::<f32>() / n)
                .collect();
            // Against the usual, or all chords look alike: each has some of every note.
            let usual = notes.iter().sum::<f32>() / 12.0;
            notes.iter_mut().for_each(|v| *v -= usual);
            let size = notes.iter().map(|v| v * v).sum::<f32>().sqrt().max(1e-6);
            notes.iter_mut().for_each(|v| *v /= size);
            let colour = (0..BANDS / 2).map(|i| {
                let sum: f32 = part
                    .iter()
                    .map(|l| l.bands[2 * i] + l.bands[2 * i + 1])
                    .sum();
                (sum / 2.0 / n + 60.0).max(0.0) / 60.0
            });
            let all = notes.iter().copied().chain(colour);
            all.map(|v| (v * 1000.0).round() / 1000.0).collect()
        })
        .collect()
}

/// Which beat begins a bar, and how many beats it has: there the low sounds are struck and the
/// notes change.
pub(super) fn bars(looks: &[Look], beats: &[f64], like: &[Vec<f32>]) -> (usize, usize) {
    if beats.len() < 12 {
        return (0, 4);
    }
    let look = |t: f64| ((t * RATE as f64 / HOP as f64) as usize).min(looks.len() - 1);
    let weight: Vec<f32> = (beats.iter().enumerate())
        .map(|(i, t)| {
            let (at, before) = (look(*t + 0.03), look((*t - 0.05).max(0.0)));
            let low = |k: usize| looks[k].bands[..4].iter().sum::<f32>() / 4.0;
            let hit = (low(at) - low(before)).clamp(0.0, 30.0) / 30.0;
            let turn = match i {
                0 => 0.0,
                _ => 1.0 - dot(&like[i][..12], &like[i - 1][..12]),
            };
            hit + 2.0 * turn
        })
        .collect();
    let of = |meter: usize, first: usize| {
        let on: Vec<f32> = weight.iter().skip(first).step_by(meter).copied().collect();
        on.iter().sum::<f32>() / on.len().max(1) as f32
    };
    let usual = weight.iter().sum::<f32>() / weight.len() as f32;
    let best = |meter: usize| {
        let firsts = (0..meter).map(|f| (of(meter, f) - usual, f));
        firsts.max_by(|a, b| a.0.total_cmp(&b.0)).expect("some")
    };
    let (four, three) = (best(4), best(3));
    // Nearly all of it is in four: three has to be much clearer.
    match three.0 > four.0 * 1.6 + 0.02 {
        true => (three.1, 3),
        false => (four.1, 4),
    }
}

pub(super) fn dot(a: &[f32], b: &[f32]) -> f32 {
    a.iter().zip(b).map(|(x, y)| x * y).sum()
}
