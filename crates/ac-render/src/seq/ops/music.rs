//! A song made to fit, and pictures put on its beats. Where its beats are is told by who has
//! listened to it ([`crate::listen`]).

use super::*;
use crate::listen::Fitted;

/// How long two parts of a song cross.
const OVER_S: f64 = 0.08;

/// The clips that play one song with `id`: itself, and those it was fitted with.
pub fn song<'a>(s: &'a Sequence, id: &str) -> Result<Vec<&'a Clip>> {
    let c = find(s, id)?;
    let same = |o: &&Clip| {
        o.id == c.id
            || (o.group.is_some()
                && (&o.group, &o.track, o.asset, &o.file) == (&c.group, &c.track, c.asset, &c.file))
    };
    let mut all: Vec<&Clip> = s.clips.iter().filter(same).collect();
    all.sort_by(|a, b| a.start.total_cmp(&b.start));
    Ok(all)
}

/// A song in the place it has, as the parts of it that were found for its new length: clips like
/// any other that cross, picked and moved as one.
pub(super) fn refit(s: &mut Sequence, b: &Bench, id: &str, way: &Fitted) -> Result<()> {
    let all: Vec<Clip> = song(s, id)?.into_iter().cloned().collect();
    let (first, last) = (&all[0], &all[all.len() - 1]);
    let ids: Vec<&str> = all.iter().map(|c| c.id.as_str()).collect();
    let (on, fade_out) = (b.start(first), last.fade_out);
    let several = way.parts.len() > 1;
    let group = several.then(|| first.group.clone().unwrap_or_else(|| fresh(s, "g")));
    let others = s
        .clips
        .iter()
        .filter(|c| c.group.is_some() && c.group == first.group);
    // A group it is in with something else is left alone.
    let group = match others.clone().count() > all.len() {
        true if several => Some(fresh(s, "g")),
        _ => group,
    };
    s.clips.retain(|c| !ids.contains(&c.id.as_str()));
    let mut at = on;
    for (i, p) in way.parts.iter().enumerate() {
        let len = (p[1] - p[0]) / way.rate;
        let (before, after) = (
            if i == 0 { 0.0 } else { OVER_S / 2.0 },
            if i + 1 == way.parts.len() {
                0.0
            } else {
                OVER_S / 2.0
            },
        );
        let id = match i {
            0 => first.id.clone(),
            _ => fresh(s, "s"),
        };
        let mut c = Clip {
            id,
            from: ms(p[0] - before * way.rate),
            speed: way.rate,
            group: group.clone(),
            repeat: false,
            // A hair of pace is given by its pitch: nothing is heard of that, nor of a stretch.
            tape: first.tape || (way.rate - 1.0).abs() < 0.006,
            fade_in: if i == 0 { first.fade_in } else { 0.0 },
            fade_out: if after == 0.0 { fade_out } else { 0.0 },
            ..first.clone()
        };
        let gone = at - before - on;
        c.keys.moved(&[], |t| ms(t - gone));
        b.lay(&mut c, at - before, at + len + after);
        s.clips.push(c);
        at += len;
    }
    grow(s, b, at);
    Ok(())
}

/// These one after the other, each from one of `beats` (seconds of the edit) to the next. The
/// first begins at the beat nearest to where it is, and what followed them on their track still does.
pub(super) fn on_beats(s: &mut Sequence, b: &Bench, ids: &[String], beats: &[f64]) -> Result<()> {
    let mut all: Vec<Clip> = ids
        .iter()
        .map(|id| find(s, id).cloned())
        .collect::<Result<_>>()?;
    all.retain(|c| {
        s.tracks
            .iter()
            .any(|t| t.id == c.track && t.kind == TrackKind::Video)
    });
    all.sort_by(|p, q| b.start(p).total_cmp(&b.start(q)));
    let first = all.first().ok_or("Pick the pictures first (Shift click)")?;
    let on = b.start(first);
    let near = |a: &(usize, f64), c: &(usize, f64)| (a.1 - on).abs().total_cmp(&(c.1 - on).abs());
    let from = beats.iter().copied().enumerate().min_by(near);
    let from = from.ok_or("There is no music with a beat under them")?.0;
    if beats.len() < from + 2 {
        return Err("The music ends there".into());
    }
    // Past the last beat it goes on at the same pace.
    let gap = beats[beats.len() - 1] - beats[beats.len() - 2];
    let beat = |i: usize| match beats.get(from + i) {
        Some(t) => *t,
        None => beats[beats.len() - 1] + gap * (from + i + 1 - beats.len()) as f64,
    };
    let track = all[all.len() - 1].track.clone();
    let was = all.iter().map(|c| b.end(c)).fold(0.0, f64::max);
    let late = was - beat(all.len());
    let after = |c: &&Clip| c.track == track && !ids.contains(&c.id) && b.start(c) >= was - 0.05;
    let after = s.clips.iter().filter(after);
    let after: Vec<_> = after.map(|c| (c.id.clone(), late)).collect();
    trim::sooner(s, b, &after)?;
    for (i, c) in all.iter().enumerate() {
        let (x, y) = (beat(i), beat(i + 1));
        let has = (b.source)(c).filter(|_| b.runs(c)).and_then(|s| s.len);
        let has = has.map_or(f64::MAX, |l| c.shown_at(l));
        let halves = trim::halves(s, b, &c.id)?;
        for id in std::iter::once(&c.id).chain(&halves) {
            b.lay(find_mut(s, id)?, x, y.min(x + has));
        }
    }
    grow(s, b, beat(all.len()));
    Ok(())
}

#[cfg(test)]
mod tests;
