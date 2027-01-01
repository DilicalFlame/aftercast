//! The stretch between in and out, and the markers: notes at a moment of the video, or on a
//! clip, where they go wherever it goes.

use super::*;

/// What a marker is given; what is left out stays as it is.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Note {
    pub at: Option<f64>,
    pub len: Option<f64>,
    pub words: Option<String>,
    pub colour: Option<String>,
}

pub(super) fn marks(s: &mut Sequence, b: &Bench, from: Option<f64>, to: Option<f64>) -> Result<()> {
    if let (Some(x), Some(y)) = (from, to)
        && y <= x
    {
        return Err("The end of the stretch is before its start".into());
    }
    let at = |e: f64| b.at(e.max(0.0));
    (s.marks.from, s.marks.to) = (from.map(at), to.map(at));
    Ok(())
}

/// Sets one: a new one without `id`, and on `clip` when one is named.
pub(super) fn marker(
    s: &mut Sequence,
    b: &Bench,
    id: Option<&str>,
    clip: Option<&str>,
    note: &Note,
) -> Result<()> {
    let mut m = match id {
        Some(id) => {
            let i = s.markers.iter().position(|m| m.id == id);
            s.markers
                .remove(i.ok_or_else(|| format!("There is no marker {id}"))?)
        }
        None => Marker {
            id: (s.markers.len() + 1..)
                .map(|n| format!("m{n}"))
                .find(|id| !s.markers.iter().any(|m| m.id == *id))
                .expect("numbers do not end"),
            ..Marker::default()
        },
    };
    if let Some(c) = clip {
        m.clip = Some(c.to_owned());
    }
    if let Some(e) = note.at.or(id.is_none().then_some(0.0)) {
        m.at = match &m.clip {
            Some(c) => {
                let c = find(s, c)?;
                if e < b.start(c) - 0.01 || e > b.end(c) + 0.01 {
                    return Err("The marker would not be on its clip".into());
                }
                ms(c.source_at(e - b.start(c)))
            }
            None => b.at(e.max(0.0)),
        };
    }
    if let Some(len) = note.len {
        m.len = ms(len.max(0.0));
    }
    if let Some(words) = &note.words {
        m.words = words.trim().chars().take(400).collect();
    }
    if let Some(colour) = &note.colour {
        if !COLOURS.contains(&colour.as_str()) {
            return Err(format!("A marker is one of {}", COLOURS.join(", ")));
        }
        m.colour = colour.clone();
    }
    s.markers.push(m);
    s.markers.sort_by(|p, q| p.at.total_cmp(&q.at));
    Ok(())
}

pub(super) fn unmark(s: &mut Sequence, ids: &[String]) -> Result<()> {
    let n = s.markers.len();
    s.markers.retain(|m| !ids.contains(&m.id));
    match s.markers.len() {
        now if now == n => Err("There is no such marker".into()),
        _ => Ok(()),
    }
}

/// After any change: the markers of a clip that was cut in two are on the piece that plays
/// them, and those of one that is gone are gone.
pub(super) fn follow(s: &mut Sequence, b: &Bench, was: &Sequence) {
    if s.markers.iter().all(|m| m.clip.is_none()) {
        return;
    }
    let made: Vec<&Clip> = (s.clips.iter())
        .filter(|c| !was.clips.iter().any(|w| w.id == c.id))
        .collect();
    let plays = |c: &Clip, at: f64| at >= c.from - 0.001 && at < c.source_at(b.end(c) - b.start(c));
    let clips = &s.clips;
    s.markers.retain_mut(|m| {
        let Some(id) = m.clip.clone() else {
            return true;
        };
        let now = clips.iter().find(|c| c.id == id);
        if now.is_some_and(|c| plays(c, m.at)) {
            return true;
        }
        // A piece split off it; not a copy of it, which starts where it did.
        let old = was.clips.iter().find(|c| c.id == id);
        let piece = made.iter().find(|c| {
            old.is_some_and(|o| {
                (o.asset, &o.file, &o.text) == (c.asset, &c.file, &c.text)
                    && o.track == c.track
                    && c.from > o.from
            }) && plays(c, m.at)
        });
        if let Some(c) = piece {
            m.clip = Some(c.id.clone());
        }
        // Trimmed off, it is kept: the trim may be taken back.
        piece.is_some() || now.is_some()
    });
}
