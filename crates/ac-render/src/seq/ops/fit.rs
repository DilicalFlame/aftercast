//! A part of a file put where it belongs by three marks, or by four: in and out of the file,
//! and of the video.

use super::*;

/// The change that `what` comes to, its marks worked out: `from` and `to` are where it goes in
/// the video. With all four, `speed` plays the part in the time there is; else its end is left
/// out.
pub fn fit(
    what: &New,
    (from, to): (Option<f64>, Option<f64>),
    speed: bool,
    track: Option<&str>,
    (push, voice): (bool, bool),
) -> Result<Do> {
    let mut what = what.clone();
    let end = what.len.unwrap_or(f64::INFINITY);
    let (x, y) = (what.from, what.to);
    if let (Some(a), Some(b)) = (from, to)
        && b - a < 0.02
    {
        return Err("The end of the stretch is before its start".into());
    }
    if let (Some(x), Some(y)) = (x, y)
        && y - x < 0.02
    {
        return Err("The part of the file ends before it begins".into());
    }
    let at = match (x, y, from, to) {
        (Some(x), Some(y), Some(a), Some(b)) => {
            if speed {
                what.speed = Some((y - x) / (b - a));
            } else {
                what.to = Some(y.min(x + b - a));
            }
            a
        }
        (None, Some(y), Some(a), Some(b)) => {
            let x = y - (b - a);
            if x < -0.001 {
                return Err("The file does not begin early enough to fill that".into());
            }
            what.from = Some(x.max(0.0));
            a
        }
        (x, None, Some(a), Some(b)) => {
            let x = x.unwrap_or(0.0);
            let y = x + b - a;
            if y > end + 0.001 {
                return Err("The file ends before that is filled".into());
            }
            (what.from, what.to) = (Some(x), Some(y.min(end)));
            a
        }
        (x, y, Some(a), None) => {
            (what.from, what.to) = (Some(x.unwrap_or(0.0)), y.or(what.len));
            a
        }
        (x, y, None, Some(b)) => {
            let x = x.unwrap_or(0.0);
            let y = y
                .or(what.len)
                .ok_or("Say where the part of the file ends")?;
            (what.from, what.to) = (Some(x), Some(y));
            if b < y - x {
                return Err("It is longer than the video up to there".into());
            }
            b - (y - x)
        }
        (.., None, None) => return Err("Say where in the video it goes".into()),
    };
    if what
        .speed
        .is_some_and(|v| !(pace::PACE.0..=pace::PACE.1).contains(&v))
    {
        return Err("It would have to play slower than 10 or faster than 1000 per cent".into());
    }
    let track = track.map(str::to_owned);
    Ok(match push {
        true => Do::Insert {
            what,
            at,
            track,
            voice,
        },
        false => Do::Overwrite { what, at, track },
    })
}

/// The cuts found in a clip, at these seconds of its source: made cuts of the timeline, or
/// markers on it.
pub(super) fn scenes(s: &mut Sequence, b: &Bench, id: &str, at: &[f64], cut: bool) -> Result<()> {
    let c = find(s, id)?.clone();
    let (start, end) = (b.start(&c), b.end(&c));
    let mut seen: Vec<f64> = (at.iter())
        .map(|t| start + c.shown_at(*t))
        .filter(|e| *e > start + 0.05 && *e < end - 0.05)
        .collect();
    seen.sort_by(f64::total_cmp);
    if seen.is_empty() {
        return Err("There is no cut in this clip".into());
    }
    if !cut {
        for e in seen {
            let note = Note {
                at: Some(e),
                words: Some("A cut in it".into()),
                ..Note::default()
            };
            marks::marker(s, b, None, Some(id), &note)?;
        }
        return Ok(());
    }
    // The last first: what is before it keeps its id.
    for e in seen.into_iter().rev() {
        let _ = split(s, b, &[id.to_owned()], e); // two nearer than a clip is long: one cut
    }
    Ok(())
}
