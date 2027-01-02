//! A picture and its sound as two halves of one piece of footage: let go of and joined, one
//! heard before or after it is seen, brought back in step; and two sounds that cross.

use super::*;

pub(super) fn kind(s: &Sequence, c: &Clip) -> Option<TrackKind> {
    s.tracks.iter().find(|t| t.id == c.track).map(|t| t.kind)
}

/// A pair from before there were links gets one, in place of a group that is nothing else: its
/// pieces would all hang together after a split.
pub(super) fn tie(s: &mut Sequence, b: &Bench, id: &str) -> Result<()> {
    let (c, mut both) = (find(s, id)?.clone(), trim::halves(s, b, id)?);
    both.push(id.to_owned());
    let others = |o: &Clip| o.group == c.group && !both.contains(&o.id);
    if c.link.is_some() || both.len() < 2 || s.clips.iter().any(others) {
        return Ok(());
    }
    let l = fresh(s, "l");
    for c in s.clips.iter_mut().filter(|c| both.contains(&c.id)) {
        (c.link, c.group) = (Some(l.clone()), None);
    }
    Ok(())
}

/// Joins what is picked, or lets its halves go.
pub(super) fn link(s: &mut Sequence, b: &Bench, ids: &[String], on: bool) -> Result<()> {
    if on {
        let picked: Vec<&Clip> = ids.iter().map(|id| find(s, id)).collect::<Result<_>>()?;
        let of = |k| picked.iter().filter(|c| kind(s, c) == Some(k)).count();
        if of(TrackKind::Video) != 1 || of(TrackKind::Audio) == 0 {
            return Err("Pick one picture and its sound first (Shift click)".into());
        }
        let l = fresh(s, "l");
        for c in s.clips.iter_mut().filter(|c| ids.contains(&c.id)) {
            c.link = Some(l.clone());
        }
        return Ok(());
    }
    let mut all = ids.to_vec();
    for id in ids {
        all.extend(trim::halves(s, b, id)?);
    }
    if all.len() == ids.len()
        && !all
            .iter()
            .any(|id| find(s, id).is_ok_and(|c| c.link.is_some()))
    {
        return Err("Its picture and its sound are not joined".into());
    }
    for id in &all {
        // The group of a pair from before there were links was its link.
        let group = find(s, id)?.group.clone();
        let only = |c: &Clip| c.group != group || all.contains(&c.id);
        let pair = s.clips.iter().all(only);
        let c = find_mut(s, id)?;
        c.link = None;
        if pair {
            c.group = None;
        }
    }
    Ok(())
}

/// The sound of a clip, by itself or by its picture.
fn sound_of(s: &Sequence, b: &Bench, id: &str) -> Result<String> {
    let heard = |id: &str| find(s, id).is_ok_and(|c| kind(s, c) == Some(TrackKind::Audio));
    if heard(id) {
        return Ok(id.to_owned());
    }
    let found = trim::halves(s, b, id)?.into_iter().find(|h| heard(h));
    found.ok_or_else(|| "This clip has no sound of its own beside it".into())
}

/// The sound comes in `by` seconds before the picture (below 0: after it, and the sound of the
/// clip before goes on for that long).
pub(super) fn lead(s: &mut Sequence, b: &Bench, id: &str, by: f64) -> Result<()> {
    let sound = sound_of(s, b, id)?;
    let seen = match sound == *id {
        false => id.to_owned(),
        true => (trim::halves(s, b, id)?.into_iter().next())
            .ok_or("Only a picture with its sound can come in apart from it")?,
    };
    let at = b.start(find(s, &seen)?);
    let alone = (How::Trim, true);
    trim::trim(s, b, &sound, Side::Start, at - by, alone)?;
    let before = trim::beside(s, b, &seen, Side::Start)?;
    if let Some(before) = before.and_then(|id| sound_of(s, b, &id).ok()) {
        trim::trim(s, b, &before, Side::End, (at - by).max(at), alone)?;
    }
    Ok(())
}

/// How far the sound of a clip is from where its picture is, in seconds: above 0, it is late.
pub fn adrift(s: &Sequence, b: &Bench, id: &str) -> Result<f64> {
    let sound = sound_of(s, b, id)?;
    let heard = find(s, &sound)?;
    let of = |c: &Clip| b.start(c) + heard.shown_at(0.0) - (c.from - heard.from) / heard.rate();
    let halves = trim::halves(s, b, &sound)?;
    let same = |c: &&Clip| {
        kind(s, c) == Some(TrackKind::Video) && (c.asset, &c.file) == (heard.asset, &heard.file)
    };
    let seen = halves.iter().filter_map(|id| find(s, id).ok()).find(same);
    Ok(seen.map_or(0.0, |v| ms(of(heard) - of(v)) + 0.0))
}

/// Brings the sound back in step with its picture: it is moved, or it plays another part.
pub(super) fn step(s: &mut Sequence, b: &Bench, id: &str, slip: bool) -> Result<()> {
    let by = adrift(s, b, id)?;
    if by.abs() < 0.001 {
        return Err("They are in step already".into());
    }
    let c = find_mut(s, &sound_of(s, b, id)?)?;
    if slip {
        let from = c.source_at(by);
        if from < 0.0 {
            return Err("Its sound does not begin early enough: move it into step".into());
        }
        c.from = ms(from);
    } else {
        let (x, y) = (b.start(c) - by, b.end(c) - by);
        if x < 0.0 {
            return Err("It would begin before the video does: slip it into step".into());
        }
        b.lay(c, x, y);
    }
    Ok(())
}

/// Two sounds on one track overlap by `len` seconds, about the middle of where they do now.
pub(super) fn cross(s: &mut Sequence, b: &Bench, id: &str, len: f64) -> Result<()> {
    let c = find(s, id)?;
    let (at, track) = (b.start(c), c.track.clone());
    let before = (s.clips.iter())
        .filter(|o| o.track == track && o.id != id && b.start(o) < at && b.end(o) > at - 0.05)
        .max_by(|p, q| b.end(p).total_cmp(&b.end(q)));
    let before = before.ok_or("No sound ends where this one begins")?;
    let (first, mid) = (before.id.clone(), (at + b.end(before)) / 2.0);
    let alone = (How::Trim, true);
    trim::trim(s, b, &first, Side::End, mid + len / 2.0, alone)?;
    trim::trim(s, b, id, Side::Start, mid - len / 2.0, alone)
}
