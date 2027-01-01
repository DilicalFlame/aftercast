//! A stretch taken out of the timeline, and something put in: what follows is pushed, or what
//! is under it gives way.

use super::*;

/// The tracks a stretch is taken from: those that are not locked.
fn open(s: &Sequence) -> Vec<String> {
    let all = s.tracks.iter().filter(|t| !t.lock);
    all.map(|t| t.id.clone()).collect()
}

/// Cuts what goes across `at` in two, on these tracks.
fn cut_across(s: &mut Sequence, b: &Bench, tracks: &[String], at: f64, not: &[String]) {
    let across = |c: &&Clip| {
        tracks.contains(&c.track)
            && !not.contains(&c.id)
            && b.start(c) < at - 0.05
            && b.end(c) > at + 0.05
    };
    let ids: Vec<String> = (s.clips.iter().filter(across))
        .map(|c| c.id.clone())
        .collect();
    let _ = split(s, b, &ids, at); // none across it: nothing to do
}

/// Takes what lies from `from` to `to` off these tracks, and leaves the hole.
fn hole(s: &mut Sequence, b: &Bench, tracks: &[String], (from, to): (f64, f64), not: &[String]) {
    cut_across(s, b, tracks, from, not);
    cut_across(s, b, tracks, to, not);
    // What is left of a clip at either end is less than a split makes: it goes to the edge.
    s.clips.retain_mut(|c| {
        let (x, y) = (b.start(c), b.end(c));
        if !tracks.contains(&c.track) || not.contains(&c.id) || y <= from + 0.01 || x >= to - 0.01 {
            return true;
        }
        if x < from - 0.01 {
            c.end = b.at(from);
            return true;
        }
        if y > to + 0.01 {
            if b.runs(c) {
                c.from = ms(c.from + to - x);
            }
            c.start = b.at(to);
            return true;
        }
        false
    });
}

/// Music that plays again and again under everything goes on.
fn beds(s: &Sequence) -> Vec<String> {
    let all = s.clips.iter().filter(|c| c.repeat);
    all.map(|c| c.id.clone()).collect()
}

fn fits(from: f64, to: f64) -> Result<()> {
    if to - from < 0.05 {
        return Err("Mark a stretch first: where it begins and where it ends".into());
    }
    Ok(())
}

pub(super) fn lift(s: &mut Sequence, b: &Bench, from: f64, to: f64) -> Result<()> {
    fits(from, to)?;
    let (tracks, beds) = (open(s), beds(s));
    hole(s, b, &tracks, (from, to), &beds);
    Ok(())
}

/// The same, and what follows closes up: by itself when the stretch is cut out of the
/// recording too (`cut`), as every clip stands at a moment of it.
pub(super) fn extract(s: &mut Sequence, b: &Bench, from: f64, to: f64, cut: bool) -> Result<()> {
    lift(s, b, from, to)?;
    let end = edit::length(b.plan);
    // What lies after the recording's end stands at no moment of it, and is moved in any case.
    let (gone, after) = match cut {
        true => (to - from.max(end), from.max(end)),
        false => (to - from, from),
    };
    if gone <= 0.0 {
        return Ok(());
    }
    let (tracks, beds) = (open(s), beds(s));
    for c in &mut s.clips {
        let (x, y) = (b.start(c), b.end(c));
        if x > after - 0.01 && tracks.contains(&c.track) && !beds.contains(&c.id) {
            b.lay(c, (x - gone).max(after.min(from)), y - gone);
        }
    }
    if cut {
        s.tail = ms((s.tail - gone).max(0.0));
    }
    Ok(())
}

/// Adds `what` and says what it made, and where that lies.
fn put(s: &mut Sequence, b: &Bench, what: &New, at: f64, track: Option<&str>) -> Result<Vec<Clip>> {
    let old: Vec<String> = s.clips.iter().map(|c| c.id.clone()).collect();
    add(s, b, what, at, track)?;
    let new = s.clips.iter().filter(|c| !old.contains(&c.id));
    Ok(new.cloned().collect())
}

/// Puts it there, and what is under it on its tracks gives way.
pub(super) fn overwrite(
    s: &mut Sequence,
    b: &Bench,
    what: &New,
    at: f64,
    track: Option<&str>,
) -> Result<()> {
    let made = put(s, b, what, at, track)?;
    let ids: Vec<String> = made.iter().map(|c| c.id.clone()).collect();
    for c in &made {
        hole(
            s,
            b,
            std::slice::from_ref(&c.track),
            (b.start(c), b.end(c)),
            &ids,
        );
    }
    Ok(())
}

/// Puts it there, and what follows on its tracks makes room, as much as is missing. A clip it
/// falls into is cut in two.
pub(super) fn insert(
    s: &mut Sequence,
    b: &Bench,
    what: &New,
    at: f64,
    track: Option<&str>,
) -> Result<()> {
    let made = put(s, b, what, at, track)?;
    let ids: Vec<String> = made.iter().map(|c| c.id.clone()).collect();
    let tracks: Vec<String> = made.iter().map(|c| c.track.clone()).collect();
    let (from, to) = (made.iter()).fold((f64::INFINITY, 0.0_f64), |r, c| {
        (r.0.min(b.start(c)), r.1.max(b.end(c)))
    });
    // A picture that is cut in two and pushed takes its own sound along.
    let mut across: Vec<String> = Vec::new();
    for c in s.clips.iter().filter(|c| tracks.contains(&c.track)) {
        if !ids.contains(&c.id) && b.start(c) < from - 0.05 && b.end(c) > from + 0.05 {
            across.push(c.id.clone());
            across.extend(trim::halves(s, b, &c.id)?);
        }
    }
    across.sort();
    across.dedup();
    let _ = split(s, b, &across, from); // none across it: nothing to do
    let mut by = 0.0_f64;
    let after: Vec<String> = (s.clips.iter())
        .filter(|c| tracks.contains(&c.track) && !ids.contains(&c.id) && b.start(c) > from - 0.01)
        .map(|c| {
            by = by.max(to - b.start(c));
            c.id.clone()
        })
        .collect();
    if by > 0.01 {
        let moves: Vec<_> = after.into_iter().map(|id| (id, -by)).collect();
        trim::sooner(s, b, &moves)?;
    }
    let end = s.clips.iter().map(|c| b.end(c)).fold(0.0, f64::max);
    grow(s, b, end);
    Ok(())
}

/// Makes the timeline ready for the voice to wait at `at` of the recording: what goes across
/// it on the picture tracks is cut in two there, with its sound, and what starts there starts
/// when the voice goes on. Sound of its own plays through.
pub fn make_way(s: &Sequence, b: &Bench, at: f64) -> Sequence {
    let was = s.clone();
    let mut s = s.clone();
    let e = b.edit(at);
    let seen: Vec<String> = (s.tracks.iter())
        .filter(|t| t.kind == TrackKind::Video && !t.lock)
        .map(|t| t.id.clone())
        .collect();
    let mut ids: Vec<String> = Vec::new();
    for c in s.clips.iter().filter(|c| seen.contains(&c.track)) {
        if b.start(c) < e - 0.05 && b.end(c) > e + 0.05 {
            ids.push(c.id.clone());
            ids.extend(trim::halves(&s, b, &c.id).unwrap_or_default());
        }
    }
    ids.sort();
    ids.dedup();
    let _ = split(&mut s, b, &ids, e);
    let on = at + edit::WAIT_S;
    for c in &mut s.clips {
        if (c.end - at).abs() < 0.015 {
            c.end = at;
        }
        if c.start > at - 0.015 && c.start < on {
            c.start = on;
        }
    }
    marks::follow(&mut s, b, &was);
    s
}
