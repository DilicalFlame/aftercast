//! A song made as long as it is wanted: cut at bars that go on alike, with its own beginning and
//! its own ending.

use super::beats::dot;
use super::*;

/// A song fitted: what of it plays, one stretch after the other, in seconds of the file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Fitted {
    pub parts: Vec<[f64; 2]>,
    /// How much faster all of it plays, so that it ends where it should: 1, or a hair from it.
    pub rate: f64,
    /// How alike the worst join is, 0 to 1.
    pub alike: f64,
}

/// Beats before and after a join that are held against each other.
const BEFORE: usize = 8;
const AFTER: usize = 12;
/// Bars between two joins, at least.
const APART: usize = 4;
/// What a join costs, however good it is: fewer are better.
const EACH: f32 = 0.06;
/// A song this much faster or slower is not heard as such.
const PACE: f64 = 0.03;

/// `heard` from `from` to its end made `length` seconds long: up to three ways, the best first.
pub fn fit(heard: &Heard, from: f64, length: f64) -> Result<Vec<Fitted>> {
    let bars: Vec<(usize, f64)> = heard.bars().filter(|b| b.1 >= from - 0.05).collect();
    if bars.len() < 2 * APART + 2 {
        return Err("This has no beat to cut it by, or is too short for it".into());
    }
    let bar = (bars[bars.len() - 1].1 - bars[0].1) / (bars.len() - 1) as f64;
    // What plays before the first bar and after the last always does.
    let fixed = (bars[0].1 - from) + (heard.length - bars[bars.len() - 1].1);
    let wanted = ((length - fixed) / bar).round();
    if wanted < (2 * APART) as f64 {
        let least = fixed + bar * (2 * APART) as f64;
        return Err(format!("It can be {least:.0} seconds at the shortest"));
    }
    let wanted = (wanted as usize).min(1500);
    // A bar more or less, where a hair faster or slower makes up for it.
    let off = |n: usize| ((fixed + bar * n as f64) / length - 1.0).abs();
    let counts: Vec<(usize, f32)> = (wanted - 1..=wanted + 1)
        .map(|n| (n, 15.0 * off(n) as f32))
        .filter(|n| off(n.0) <= PACE)
        .collect();
    let mut costs = costs(heard, &bars);
    let mut out: Vec<Fitted> = Vec::new();
    for _ in 0..3 {
        let Some(joins) = way(&costs, bars.len(), &counts) else {
            break;
        };
        let mut parts = Vec::new();
        let (mut at, mut worst) = (from, 0.0_f32);
        for (i, j) in &joins {
            parts.push([at, bars[*i].1]);
            at = bars[*j].1;
            worst = worst.max(costs[*i][*j].unwrap_or(1.0));
            // The next way is another one: neither this join nor those right beside it.
            for (i, j) in (0..3).flat_map(|a| (0..3).map(move |b| (i + a, j + b))) {
                if let Some(Some(c)) = costs
                    .get_mut(i.wrapping_sub(1))
                    .and_then(|r| r.get_mut(j.wrapping_sub(1)))
                {
                    *c += 0.5;
                }
            }
        }
        parts.push([at, heard.length]);
        let plays: f64 = parts.iter().map(|p| p[1] - p[0]).sum();
        let rate = plays / length;
        if (rate - 1.0).abs() > PACE {
            break;
        }
        let fitted = Fitted {
            parts,
            rate: (rate * 1e5).round() / 1e5,
            alike: f64::from(1.0 - worst.min(1.0)),
        };
        if !out.iter().any(|o| o.parts == fitted.parts) {
            out.push(fitted);
        }
        if joins.is_empty() {
            break;
        }
    }
    match out.is_empty() {
        true => Err("No way was found to make it that long".into()),
        false => Ok(out),
    }
}

/// What it costs to go on at bar `j` where bar `i` would begin: 0 for two that are the same.
fn costs(heard: &Heard, bars: &[(usize, f64)]) -> Vec<Vec<Option<f32>>> {
    let apart = |a: usize, b: usize| -> f32 {
        let (x, y) = (&heard.like[a], &heard.like[b]);
        let notes = 1.0 - dot(&x[..12], &y[..12]);
        let colour: f32 = x[12..]
            .iter()
            .zip(&y[12..])
            .map(|(p, q)| (p - q).abs())
            .sum();
        notes + 2.0 * colour / (x.len() - 12) as f32
    };
    let n = heard.beats.len();
    let one = |i: usize, j: usize| -> Option<f32> {
        // The ending is kept: nothing leaves for it from too near, nor goes back into it.
        if i == j || i + 1 == j || i < APART / 2 || j + APART > bars.len() {
            return None;
        }
        let (a, b) = (bars[i].0, bars[j].0);
        if a < BEFORE || b < BEFORE {
            return None;
        }
        // What comes after the join goes on as it would have; what came before led to the same.
        let after = (0..AFTER).filter(|k| a + k < n && b + k < n);
        let after: Vec<f32> = after.map(|k| apart(a + k, b + k)).collect();
        let before: f32 = (1..=BEFORE).map(|k| apart(a - k, b - k)).sum();
        if after.len() < heard.meter {
            return None;
        }
        // The first bar says most: there it is heard whether the song goes on.
        let (mut sum, mut all) = (0.0, 0.0);
        for (k, v) in after.iter().enumerate() {
            let weight = if k < heard.meter { 3.0 } else { 1.0 };
            (sum, all) = (sum + v * weight, all + weight);
        }
        let after: f32 = sum / all;
        Some(0.6 * after + 0.4 * before / BEFORE as f32)
    };
    (0..bars.len())
        .map(|i| (0..bars.len()).map(|j| one(i, j)).collect())
        .collect()
}

/// The joins of the cheapest way through `n` bars that plays as many of them as one of `counts`
/// says, each with what that costs by itself (the last is where the ending begins), or none.
fn way(
    costs: &[Vec<Option<f32>>],
    n: usize,
    counts: &[(usize, f32)],
) -> Option<Vec<(usize, usize)>> {
    let wanted = counts.iter().map(|c| c.0).max()?;
    /// What it cost to come here, from where, and the bar that was played in place of that one.
    #[derive(Clone, Copy)]
    struct Here(f32, usize, Option<usize>);
    // A place is a bar that is to play, and how many played since the last join.
    let at = |bar: usize, since: usize| bar * (APART + 1) + since;
    let none = Here(f32::INFINITY, 0, None);
    let mut all = vec![vec![none; n * (APART + 1)]; wanted + 1];
    all[0][at(0, APART)].0 = 0.0;
    // Of each bar the cheapest ways on.
    let cheapest = |row: &Vec<Option<f32>>| {
        let some = row.iter().enumerate();
        let mut ways: Vec<(usize, f32)> = some.filter_map(|(j, c)| Some((j, (*c)?))).collect();
        ways.sort_by(|a, b| a.1.total_cmp(&b.1));
        ways.truncate(24);
        ways
    };
    let on: Vec<Vec<(usize, f32)>> = costs.iter().map(cheapest).collect();
    for played in 0..wanted {
        let (now, next) = all.split_at_mut(played + 1);
        for bar in 0..n {
            for since in 0..=APART {
                let (from, cost) = (at(bar, since), now[played][at(bar, since)].0);
                if !cost.is_finite() {
                    continue;
                }
                let mut go = |to: usize, cost: f32, over: Option<usize>| {
                    if cost < next[0][to].0 {
                        next[0][to] = Here(cost, from, over);
                    }
                };
                if bar + 1 < n {
                    go(at(bar + 1, (since + 1).min(APART)), cost, None);
                }
                for (j, c) in on[bar].iter().filter(|_| since == APART) {
                    go(at(j + 1, 1), cost + c + EACH, Some(*j));
                }
            }
        }
    }
    let ends = counts
        .iter()
        .flat_map(|(count, more)| (0..=APART).map(move |since| (*count, at(n - 1, since), *more)));
    let cost = |e: &(usize, usize, f32)| all[e.0][e.1].0 + e.2;
    let (played, mut here, _) = ends.min_by(|a, b| cost(a).total_cmp(&cost(b)))?;
    if !all[played][here].0.is_finite() {
        return None;
    }
    let mut joins = Vec::new();
    for played in (1..=played).rev() {
        let Here(_, from, over) = all[played][here];
        if let Some(j) = over {
            joins.push((from / (APART + 1), j));
        }
        here = from;
    }
    joins.reverse();
    Some(joins)
}
