//! The trims: an edge that moves, alone or with what follows, and gaps that close. Every one
//! stops where its source ends and where a clip would be shorter than two frames.

use super::*;

/// What goes on around an edge that is moved.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum How {
    /// Only the edge: what is beside it stays.
    #[default]
    Trim,
    /// What comes later comes along, on every track that is not locked.
    Ripple,
    /// The clip beside it gives what this one takes.
    Roll,
    /// Another part of the source plays, in the same place.
    Slip,
    /// The clip moves between its neighbours, which give and take.
    Slide,
    /// The same part of the source plays, faster or slower, in the time there is.
    Stretch,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Side {
    Start,
    #[default]
    End,
}

/// A clip at the edit's times, with how far its source would let it go.
struct Span {
    a: f64,
    b: f64,
    /// How much more its source has before its start and after its end.
    before: f64,
    after: f64,
}

/// Two clips this near stand side by side.
const BESIDE: f64 = 0.05;

fn span(s: &Sequence, b: &Bench, id: &str) -> Result<Span> {
    let c = find(s, id)?;
    let (from, to) = (b.start(c), b.end(c));
    let (mut before, mut after) = (f64::INFINITY, f64::INFINITY);
    if let Some(src) = (b.source)(c)
        && matches!(src.kind, MediaKind::Video | MediaKind::Audio)
        && !c.repeat
    {
        before = c.from / c.rate();
        after = (c.shown_at(src.len.unwrap_or(f64::INFINITY)) - (to - from)).max(0.0);
    }
    Ok(Span {
        a: from,
        b: to,
        before,
        after,
    })
}

/// The shortest a clip gets: two frames.
pub(super) fn least(s: &Sequence) -> f64 {
    2.0 / s.fps
}

/// Puts an edge where it is asked to go; the start takes the source along.
fn edge(s: &mut Sequence, b: &Bench, id: &str, side: Side, to: f64) -> Result<()> {
    let p = span(s, b, id)?;
    let c = find_mut(s, id)?;
    match side {
        Side::End => c.end = b.at(to),
        Side::Start => {
            if b.runs(c) {
                c.from = ms(c.source_at(to - p.a).max(0.0));
            }
            c.keys.moved(SOUND, |t| ms(t - (to - p.a)));
            c.start = b.at(to);
        }
    }
    Ok(())
}

/// Moves what begins at `at` or later by `by`, on tracks that are not locked or free. Nothing lands
/// before `least`, the place the gap closes to.
pub(super) fn shift(s: &mut Sequence, b: &Bench, at: f64, by: f64, least: f64, not: &[String]) {
    let locked: Vec<String> = s
        .tracks
        .iter()
        .filter(|t| t.lock || t.free || t.kind == TrackKind::Words)
        .map(|t| t.id.clone())
        .collect();
    for c in &mut s.clips {
        let (x, y) = (b.start(c), b.end(c));
        if x < at - 0.01 || not.contains(&c.id) || locked.contains(&c.track) {
            continue;
        }
        let to = (x + by).max(least);
        b.lay(c, to, to + y - x);
    }
}

/// The clip right beside one, on its track: the one after it, or the one before.
pub(super) fn beside(s: &Sequence, b: &Bench, id: &str, side: Side) -> Result<Option<String>> {
    let c = find(s, id)?;
    let (x, y) = (b.start(c), b.end(c));
    let mut all = s
        .clips
        .iter()
        .filter(|o| o.track == c.track && o.id != c.id);
    let found = all.find(|o| match side {
        Side::End => (b.start(o) - y).abs() < BESIDE,
        Side::Start => (b.end(o) - x).abs() < BESIDE,
    });
    Ok(found.map(|o| o.id.clone()))
}

/// The other half of a piece of footage, its sound or its picture: one with the same link, or
/// in a timeline from before there were links, one of the same group and source beside it.
/// What is done to the one is done to both, or they would not be in time.
pub(super) fn halves(s: &Sequence, b: &Bench, id: &str) -> Result<Vec<String>> {
    let c = find(s, id)?;
    let near = |x: f64, y: f64| (x - y).abs() < BESIDE;
    let same = |o: &&Clip| {
        o.id != c.id
            && match (&c.link, &o.link) {
                (Some(l), Some(m)) => l == m,
                (None, None) => {
                    c.group.is_some()
                        && o.group == c.group
                        && o.track != c.track
                        && (o.asset, &o.file) == (c.asset, &c.file)
                        && near(b.start(o), b.start(c))
                        && near(b.end(o), b.end(c))
                        && near(o.from, c.from)
                }
                _ => false,
            }
    };
    Ok(s.clips.iter().filter(same).map(|o| o.id.clone()).collect())
}

/// Those of its halves whose edge is where its own is: an edge pulled over the other's is
/// moved alone from then on.
fn level(s: &Sequence, b: &Bench, id: &str, side: Side) -> Result<Vec<String>> {
    let at = |c: &Clip| match side {
        Side::Start => b.start(c),
        Side::End => b.end(c),
    };
    let own = at(find(s, id)?);
    let mut all = halves(s, b, id)?;
    all.retain(|h| find(s, h).is_ok_and(|h| (at(h) - own).abs() < BESIDE));
    Ok(all)
}

pub(super) fn trim(
    s: &mut Sequence,
    b: &Bench,
    id: &str,
    side: Side,
    to: f64,
    (how, alone): (How, bool),
) -> Result<()> {
    // A caption stays with what is said: nothing is pushed, and nothing comes along.
    let (how, alone) = match how {
        How::Ripple if captions::on(s, find(s, id)?) => (How::Trim, true),
        _ => (how, alone),
    };
    let others = match how {
        _ if alone => Vec::new(),
        How::Slip | How::Slide => halves(s, b, id)?,
        _ => level(s, b, id, side)?,
    };
    // Where it is, and after it came to lie, its limits and its neighbours' counted.
    let place = |s: &Sequence, id: &str| -> Result<f64> {
        let c = find(s, id)?;
        Ok(match (how, side) {
            (How::Slip, _) => c.from,
            (How::Slide, _) | (_, Side::Start) => b.start(c),
            _ => b.end(c),
        })
    };
    let was = place(s, id)?;
    if how == How::Ripple {
        ripple(s, b, id, side, to, others)?;
    } else {
        one(s, b, id, side, to, how)?;
        let by = place(s, id)? - was;
        for h in others {
            let alone = how == How::Roll && beside(s, b, &h, side)?.is_none();
            let to = place(s, &h)? + by;
            one(s, b, &h, side, to, if alone { How::Trim } else { how })?;
            if how == How::Stretch {
                find_mut(s, &h)?.speed = find(s, id)?.speed;
            }
        }
    }
    let end = s.clips.iter().map(|c| b.end(c)).fold(0.0, f64::max);
    grow(s, b, end);
    Ok(())
}

/// The edge of a clip, and of its `other` half, at `t`, and what comes later along with it.
fn ripple(
    s: &mut Sequence,
    b: &Bench,
    id: &str,
    side: Side,
    t: f64,
    mut both: Vec<String>,
) -> Result<()> {
    let p = span(s, b, id)?;
    let t = fits(&p, least(s), side, t);
    both.push(id.to_owned());
    match side {
        Side::End => {
            shift(s, b, p.b, t - p.b, t.min(p.b), &both);
            for id in &both {
                edge(s, b, id, side, t)?;
            }
        }
        // It begins where it did, and ends sooner or later.
        Side::Start => {
            let by = p.a - t;
            shift(s, b, p.a, by, p.a, &both);
            for id in &both {
                let c = find_mut(s, id)?;
                if b.runs(c) {
                    c.from = ms(c.source_at(-by).max(0.0));
                }
                let end = b.end(c) + by;
                b.lay(c, p.a, end);
            }
        }
    }
    Ok(())
}

/// Where an edge may go at all, by its clip's own source.
fn fits(p: &Span, least: f64, side: Side, t: f64) -> f64 {
    match side {
        Side::Start => t.min(p.b - least).max(p.a - p.before),
        Side::End => t.max(p.a + least).min(p.b + p.after),
    }
}

fn one(s: &mut Sequence, b: &Bench, id: &str, side: Side, to: f64, how: How) -> Result<()> {
    let p = span(s, b, id)?;
    let least = least(s);
    match how {
        How::Trim | How::Ripple => edge(s, b, id, side, fits(&p, least, side, to).max(0.0))?,
        How::Stretch => pace::pull(s, b, id, side, to)?,
        How::Roll => {
            let other = beside(s, b, id, side)?
                .ok_or("There is no clip right beside this edge to give or take")?;
            let (left, right) = match side {
                Side::End => (id.to_owned(), other),
                Side::Start => (other, id.to_owned()),
            };
            let (l, r) = (span(s, b, &left)?, span(s, b, &right)?);
            let t = to
                .min(r.b - least)
                .min(l.b + l.after)
                .max(l.a + least)
                .max(r.a - r.before);
            edge(s, b, &left, Side::End, t)?;
            edge(s, b, &right, Side::Start, t)?;
        }
        How::Slip => {
            if !b.runs(find(s, id)?) {
                return Err("A picture stands still: it has no other part to show".into());
            }
            let c = find_mut(s, id)?;
            c.from = ms(to.min(c.source_at(p.after)).max(0.0));
        }
        How::Slide => {
            let (l, r) = (beside(s, b, id, Side::Start)?, beside(s, b, id, Side::End)?);
            let (mut low, mut high) = (-p.a, f64::INFINITY);
            // A neighbour gives and takes; with a gap there, the clip moves within the gap.
            let c = find(s, id)?;
            let free = s
                .clips
                .iter()
                .filter(|o| o.track == c.track && o.id != c.id);
            for o in free {
                let (x, y) = (b.start(o), b.end(o));
                if Some(&o.id) == l.as_ref() {
                    let n = span(s, b, &o.id)?;
                    low = low.max(x + least - y);
                    high = high.min(n.after);
                } else if Some(&o.id) == r.as_ref() {
                    let n = span(s, b, &o.id)?;
                    low = low.max(-n.before);
                    high = high.min(y - least - x);
                } else if y <= p.a + 0.01 {
                    low = low.max(y - p.a);
                } else if x >= p.b - 0.01 {
                    high = high.min(x - p.b);
                }
            }
            let by = (to - p.a).min(high).max(low);
            if let Some(l) = l {
                edge(s, b, &l, Side::End, p.a + by)?;
            }
            if let Some(r) = r {
                edge(s, b, &r, Side::Start, p.b + by)?;
            }
            b.lay(find_mut(s, id)?, p.a + by, p.b + by);
        }
    }
    Ok(())
}

/// Takes away what a clip has on one side of `at`, and closes the gap.
pub(super) fn to_playhead(
    s: &mut Sequence,
    b: &Bench,
    ids: &[String],
    side: Side,
    at: f64,
) -> Result<()> {
    let mut all = ids.to_vec();
    for id in ids {
        all.extend(halves(s, b, id)?);
    }
    all.sort();
    all.dedup();
    let mut here = Vec::new();
    for id in &all {
        let p = span(s, b, id)?;
        if at > p.a + 0.01 && at < p.b - 0.01 {
            here.push((id.clone(), p));
        }
    }
    let Some((_, first)) = here.first() else {
        return Err("Put the playhead inside the clip".into());
    };
    let (a, z) = match side {
        Side::Start => (first.a, at),
        Side::End => (at, first.b),
    };
    for (id, _) in &here {
        edge(s, b, id, side, at)?;
    }
    if here
        .iter()
        .all(|(id, _)| find(s, id).is_ok_and(|c| captions::on(s, c)))
    {
        return Ok(());
    }
    // Those trimmed at their start come along too; what began in the piece that is gone
    // begins where the cut is now.
    let later = if side == Side::Start { a } else { z };
    shift(s, b, later, a - z, a, &[]);
    Ok(())
}

/// Each of these clips so much sooner, and its other half with it: all that moved.
pub(super) fn sooner(s: &mut Sequence, b: &Bench, moves: &[(String, f64)]) -> Result<Vec<String>> {
    let mut all = moves.to_vec();
    all.retain(|m| !find(s, &m.0).is_ok_and(|c| captions::on(s, c)));
    for (id, by) in moves {
        for h in halves(s, b, id)? {
            if !all.iter().any(|m| m.0 == h) {
                all.push((h, *by));
            }
        }
    }
    for (id, by) in &all {
        let c = find_mut(s, id)?;
        let (x, y) = (b.start(c) - by, b.end(c) - by);
        b.lay(c, x, y);
    }
    Ok(all.into_iter().map(|m| m.0).collect())
}

/// Closes the gaps of a track between two moments; what follows comes along, and the other
/// tracks stay.
pub(super) fn close_gaps(
    s: &mut Sequence,
    b: &Bench,
    track: &str,
    from: f64,
    to: f64,
) -> Result<()> {
    let t = s.tracks.iter().find(|t| t.id == track);
    if t.ok_or_else(|| format!("There is no track {track}"))?.lock {
        return Err("The track is locked".into());
    }
    let mut all: Vec<Clip> = (s.clips.iter().filter(|c| c.track == track))
        .cloned()
        .collect();
    all.sort_by(|p, q| p.start.total_cmp(&q.start));
    let (mut end, mut by) = (0.0_f64, 0.0);
    let mut moves = Vec::new();
    for c in all {
        let (x, y) = (b.start(&c), b.end(&c));
        // The gap before this clip counts when any of it is between the two.
        if x - end > 0.01 && x > from + 0.01 && end < to - 0.01 {
            by += x - end;
        }
        end = end.max(y);
        if by > 0.0 {
            moves.push((c.id, by));
        }
    }
    sooner(s, b, &moves)?;
    match by {
        0.0 => Err("There is no gap there".into()),
        _ => Ok(()),
    }
}
