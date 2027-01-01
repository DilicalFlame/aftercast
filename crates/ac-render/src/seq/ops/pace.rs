//! How a clip plays: faster or slower, standing still, and cuts through which one file goes on
//! as if it were not cut.

use super::*;

/// The slowest and the fastest a clip plays.
pub const PACE: (f64, f64) = (0.1, 10.0);

fn stands() -> String {
    "A picture stands still: it has no speed".into()
}

/// The points of a movement where they are in the picture, when that plays `by` times as long.
fn stretch(c: &mut Clip, by: f64) {
    for k in &mut c.keys {
        k.at = ms(k.at * by);
    }
}

/// Gives clips and their halves a speed. They get shorter or longer and what follows comes
/// along, or with `keep` they stay as long as they are and play more or less of their source.
pub(super) fn speed(
    s: &mut Sequence,
    b: &Bench,
    ids: &[String],
    speed: f64,
    keep: bool,
    tape: Option<bool>,
) -> Result<()> {
    if !(PACE.0..=PACE.1).contains(&speed) {
        return Err("A clip plays at 10 to 1000 per cent of its speed".into());
    }
    let mut left = ids.to_vec();
    // The last first, so that what is before it still stands where it did.
    left.sort_by(|p, q| {
        let at = |id: &str| find(s, id).map_or(0.0, |c| b.start(c));
        at(q).total_cmp(&at(p))
    });
    let mut done: Vec<String> = Vec::new();
    for id in left {
        if done.contains(&id) {
            continue;
        }
        if !b.runs(find(s, &id)?) {
            return Err(stands());
        }
        let both = [vec![id.clone()], trim::halves(s, b, &id)?].concat();
        let first = find(s, &id)?.clone();
        let (start, end) = (b.start(&first), b.end(&first));
        let longer = if keep { 1.0 } else { first.rate() / speed };
        let mut lay = Vec::new();
        for id in &both {
            let c = find(s, id)?;
            // A sound that leads its picture still does, with the same words.
            let (lead, off) = (
                b.start(c) - start,
                c.from - first.source_at(b.start(c) - start),
            );
            let from = match keep && id != &first.id {
                true => ms((first.from + lead * speed + off).max(0.0)),
                false => c.from,
            };
            let mut len = (b.end(c) - b.start(c)) * longer;
            if keep
                && !c.repeat
                && let Some(all) = (b.source)(c).and_then(|s| s.len)
            {
                len = len.min((all - from) / speed);
            }
            if len < trim::least(s) {
                return Err("It would be too short to see".into());
            }
            let x = (start + lead * longer).max(0.0);
            lay.push((id.clone(), from, x, x + len));
        }
        if !keep {
            let by = (end - start) * (longer - 1.0);
            trim::shift(s, b, end, by, start, &both);
        }
        for (id, from, x, y) in lay {
            let c = find_mut(s, &id)?;
            b.lay(c, x, y);
            (c.from, c.speed) = (from, fine(speed));
            c.tape = tape.unwrap_or(c.tape);
            stretch(c, longer);
        }
        done.extend(both);
    }
    let end = s.clips.iter().map(|c| b.end(c)).fold(0.0, f64::max);
    grow(s, b, end);
    Ok(())
}

/// An edge pulled, and the same part of the source played in the time there is now.
pub(super) fn pull(s: &mut Sequence, b: &Bench, id: &str, side: Side, to: f64) -> Result<()> {
    let c = find(s, id)?;
    if !b.runs(c) {
        return Err(stands());
    }
    let (x, y) = (b.start(c), b.end(c));
    let plays = (y - x) * c.rate();
    let (short, long) = (plays / PACE.1, plays / PACE.0);
    let want = match side {
        Side::Start => y - to.max(0.0),
        Side::End => to - x,
    };
    let len = want.max(trim::least(s)).max(short).min(long);
    let (x, y) = match side {
        Side::Start => ((y - len).max(0.0), y),
        Side::End => (x, x + len),
    };
    let was = b.end(c) - b.start(c);
    let c = find_mut(s, id)?;
    b.lay(c, x, y);
    c.speed = fine(plays / (y - x));
    stretch(c, (y - x) / was);
    Ok(())
}

/// The last picture before `at` stands still there for `len` seconds: `file` is that picture.
pub(super) fn freeze(
    s: &mut Sequence,
    b: &Bench,
    id: &str,
    (at, len): (f64, f64),
    file: &str,
) -> Result<()> {
    let c = find(s, id)?.clone();
    let what = New {
        file: Some(file.to_owned()),
        label: c.label.clone(),
        kind: Some("image".into()),
        len: Some(len),
        ..New::default()
    };
    // A rest shorter than a clip may be is no piece of its own.
    let end = b.end(&c);
    let at = if end - at < 0.05 { end } else { at };
    let was: Vec<String> = s.clips.iter().map(|c| c.id.clone()).collect();
    range::insert(s, b, &what, at, Some(&c.track))?;
    let still = s
        .clips
        .iter_mut()
        .find(|n| n.file.as_deref() == Some(file) && !was.contains(&n.id));
    let still = still.ok_or("The still was not put in")?;
    *still = Clip {
        place: c.place,
        fit: c.fit,
        crop: c.crop,
        grade: c.grade,
        rotate: c.rotate,
        tilt: c.tilt,
        opacity: c.opacity,
        flip_x: c.flip_x,
        flip_y: c.flip_y,
        ..still.clone()
    };
    Ok(())
}

/// Whether `r` goes on right where `l` ends, in the same file, at the same speed, looking the
/// same: the cut between them is not seen or heard.
fn goes_on(b: &Bench, l: &Clip, r: &Clip) -> bool {
    let near = |x: f64, y: f64| (x - y).abs() < 0.004;
    let len = b.end(l) - b.start(l);
    let keys = l.keys.iter().zip(&r.keys);
    l.track == r.track
        && (l.asset, &l.file) == (r.asset, &r.file)
        && b.runs(l)
        && near(b.end(l), b.start(r))
        && near(l.source_at(len), r.from)
        && r.into.is_none()
        && l.keys.len() == r.keys.len()
        && { keys }
            .all(|(p, q)| near(p.at - len, q.at) && (p.x, p.y, p.opacity) == (q.x, q.y, q.opacity))
        && like(l) == like(r)
}

/// A clip without where it lies and how it begins and ends, to compare its look.
fn like(c: &Clip) -> Clip {
    Clip {
        id: String::new(),
        label: String::new(),
        start: 0.0,
        end: 0.0,
        from: 0.0,
        into: None,
        out: None,
        group: None,
        link: None,
        scene: None,
        anim_in: None,
        anim_out: None,
        cross: Cross::default(),
        fade_in: 0.0,
        fade_out: 0.0,
        keys: Vec::new(),
        ..c.clone()
    }
}

/// The cuts one file goes on through: the clips that come after them.
pub fn through(s: &Sequence, b: &Bench) -> Vec<String> {
    let after = |r: &&Clip| s.clips.iter().any(|l| l.id != r.id && goes_on(b, l, r));
    s.clips.iter().filter(after).map(|c| c.id.clone()).collect()
}

/// Joins such cuts again, and those of the other halves with them; with none named, all.
pub(super) fn rejoin(s: &mut Sequence, b: &Bench, ids: &[String]) -> Result<()> {
    let all = through(s, b);
    let mut these = if ids.is_empty() {
        all.clone()
    } else {
        ids.to_vec()
    };
    for id in ids {
        these.extend(trim::halves(s, b, id)?);
    }
    these.retain(|id| all.contains(id));
    if these.is_empty() {
        return Err("No cut here goes on in the same file".into());
    }
    these.sort_by(|p, q| {
        let at = |id: &str| find(s, id).map_or(0.0, |c| c.start);
        at(p).total_cmp(&at(q))
    });
    these.dedup();
    for id in these {
        let r = find(s, &id)?.clone();
        let left = s
            .clips
            .iter_mut()
            .find(|l| l.id != r.id && goes_on(b, l, &r));
        if let Some(l) = left {
            l.end = r.end;
            (l.out, l.fade_out, l.anim_out) = (r.out, r.fade_out, r.anim_out);
            for m in s
                .markers
                .iter_mut()
                .filter(|m| m.clip.as_ref() == Some(&id))
            {
                m.clip = Some(l.id.clone());
            }
            s.clips.retain(|c| c.id != id);
        }
    }
    Ok(())
}
