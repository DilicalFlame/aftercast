//! A clip taken out of its row and put in at another cut of it: nothing is left open.

use super::*;

/// What lies over a clip goes along with it, and what it passes makes room. `before`: the clip
/// it is to stand in front of; none: it goes to the end of its row.
pub(super) fn carry(s: &mut Sequence, b: &Bench, id: &str, before: Option<&str>) -> Result<()> {
    let c = find(s, id)?;
    if s.tracks
        .iter()
        .any(|t| t.id == c.track && (t.lock || t.free))
    {
        return Err("Its track is locked, or goes its own way".into());
    }
    let (from, to) = (b.start(c), b.end(c));
    let track = c.track.clone();
    let at = match before {
        Some(o) => {
            let o = find(s, o)?;
            if o.track != track {
                return Err("They are not on the same track".into());
            }
            b.start(o)
        }
        None => (s.clips.iter().filter(|o| o.track == track)).fold(0.0, |m, o| b.end(o).max(m)),
    };
    let len = to - from;
    if at > from - 0.01 && at < to + 0.01 {
        return Ok(()); // it stands there
    }
    // Each half goes with the clip it belongs to, wherever it begins.
    let mut own: HashMap<String, f64> = HashMap::new();
    for c in s.clips.iter().filter(|c| c.track == track) {
        for h in trim::halves(s, b, &c.id)? {
            own.insert(h, b.start(c));
        }
    }
    let still: Vec<String> = (s.tracks.iter().filter(|t| t.lock || t.free))
        .map(|t| t.id.clone())
        .chain(s.clips.iter().filter(|c| c.repeat).map(|c| c.id.clone()))
        .collect();
    for c in &mut s.clips {
        if still.contains(&c.track) || still.contains(&c.id) {
            continue;
        }
        let (x, y) = (b.start(c), b.end(c));
        let by = own.get(&c.id).copied().unwrap_or(x) + 0.01;
        let to = if by >= from && by < to {
            x + if at < from { at - from } else { at - to }
        } else if at < from && by >= at && by < from {
            x + len
        } else if at > from && by >= to && by < at {
            x - len
        } else {
            continue;
        };
        b.lay(c, to.max(0.0), to.max(0.0) + y - x);
    }
    Ok(())
}
