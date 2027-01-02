//! Captions as clips: made from what is said, joined, held longer and taken back to their line.

use super::what::Said;
use super::*;

/// One more track for captions, over the sounds. Its id.
pub(super) fn track(s: &mut Sequence) -> String {
    let (kind, mut n) = (TrackKind::Words, count(s, TrackKind::Words) + 1);
    while s.tracks.iter().any(|t| t.id == format!("w{n}")) {
        n += 1;
    }
    let id = format!("w{n}");
    let name = match n {
        1 => "Captions".to_owned(),
        _ => format!("Captions {n}"),
    };
    let at = s.tracks.iter().position(|t| t.kind != TrackKind::Video);
    let at = at.unwrap_or(s.tracks.len());
    // After the ones there are: the first that is on is the one burned in.
    let at = at
        + (s.tracks[at..].iter())
            .take_while(|t| t.kind == kind)
            .count();
    s.tracks.insert(at, Track::new(&id, kind, &name));
    id
}

pub(super) fn on(s: &Sequence, c: &Clip) -> bool {
    pair::kind(s, c) == Some(TrackKind::Words)
}

pub(super) fn make(s: &mut Sequence, lines: &[Said], off: bool, another: bool) -> Result<()> {
    let has = s.tracks.iter().find(|t| t.kind == TrackKind::Words);
    let has = has.map(|t| t.id.clone());
    if off {
        let gone: Vec<Clip> = s.clips.iter().filter(|c| on(s, c)).cloned().collect();
        s.clips.retain(|c| !gone.contains(c));
        s.tracks.retain(|t| t.kind != TrackKind::Words);
        return Ok(());
    }
    if another && has.is_none() {
        make(s, lines, false, false)?;
        return make(s, lines, false, true);
    }
    if another && let Some(first) = has {
        let of: Vec<Clip> = s
            .clips
            .iter()
            .filter(|c| c.track == first)
            .cloned()
            .collect();
        let to = track(s);
        for c in of {
            let said: Vec<&str> = (lines.iter())
                .filter(|l| c.line.is_some_and(|[a, b]| l.line[0] < b && l.line[1] > a))
                .map(|l| l.text.as_str())
                .collect();
            let text = if c.text.is_empty() {
                said.join(" ")
            } else {
                c.text.clone()
            };
            s.clips.push(Clip {
                id: fresh(s, "c"),
                track: to.clone(),
                text,
                ..c
            });
        }
        return Ok(());
    }
    if has.is_some() {
        return Err("The captions are clips already".into());
    }
    if lines.is_empty() {
        return Err("There are no words to make captions from".into());
    }
    let to = track(s);
    for l in lines {
        let c = Clip {
            line: Some(l.line),
            ..Clip::new(fresh(s, "c"), &to, ms(l.start), ms(l.end))
        };
        s.clips.push(c);
    }
    Ok(())
}

/// One more track, whose captions say the words of a language where the first says its own.
/// The captions are clips already.
pub(super) fn other(s: &mut Sequence, words: &[Said], name: &str) -> Result<()> {
    let first = s.tracks.iter().find(|t| t.kind == TrackKind::Words);
    let first = first.map(|t| t.id.clone());
    let first = first.ok_or("Make the captions clips first")?;
    let of = s.clips.iter().filter(|c| c.track == first);
    let of: Vec<Clip> = of.cloned().collect();
    let to = track(s);
    if let Some(t) = s.tracks.iter_mut().find(|t| t.id == to) {
        t.name = name.into();
    }
    for c in of {
        let [a, b] = c.line.unwrap_or([c.start, c.end]);
        let here = words.iter().filter(|w| {
            let middle = f64::midpoint(w.line[0], w.line[1]);
            (a..b).contains(&middle)
        });
        let text: Vec<&str> = here.map(|w| w.text.trim()).collect();
        if !text.is_empty() {
            let (id, text) = (fresh(s, "c"), text.join(" "));
            let track = to.clone();
            s.clips.push(Clip {
                id,
                track,
                text,
                ..c
            });
        }
    }
    Ok(())
}

fn all(s: &Sequence, ids: &[String]) -> Result<Vec<Clip>> {
    let mut all: Vec<Clip> = ids
        .iter()
        .map(|id| find(s, id).cloned())
        .collect::<Result<_>>()?;
    if all.iter().any(|c| !on(s, c)) {
        return Err("That is done to captions".into());
    }
    all.sort_by(|a, b| a.start.total_cmp(&b.start));
    Ok(all)
}

/// The captions of `ids` as one, or one caption with the one after it.
pub(super) fn join(s: &mut Sequence, b: &Bench, ids: &[String]) -> Result<()> {
    let mut of = all(s, ids)?;
    if let [one] = &of[..] {
        let after = s
            .clips
            .iter()
            .filter(|c| c.track == one.track && c.start > one.start);
        let next = after.min_by(|a, b| a.start.total_cmp(&b.start)).cloned();
        of.push(next.ok_or("There is no caption after it")?);
    }
    let first = of[0].clone();
    if of.iter().any(|c| c.track != first.track) {
        return Err("Captions of one track are joined".into());
    }
    let last = of.last().map_or(first.end, |c| c.end);
    let between = |c: &Clip| {
        c.track == first.track
            && (b.start(c) > b.start(&first) && c.end < last)
            && !of.iter().any(|o| o.id == c.id)
    };
    if s.clips.iter().any(between) {
        return Err("Pick captions that stand beside each other".into());
    }
    let own = of.iter().any(|c| !c.text.is_empty());
    if own && of.iter().any(|c| c.text.is_empty()) {
        return Err(
            "One of them says what is said, the other your words: write them alike first".into(),
        );
    }
    let text: Vec<&str> = of.iter().map(|c| c.text.trim()).collect();
    let text = text.join(" ").trim().to_owned();
    let lines = of.iter().filter_map(|c| c.line);
    let line = lines.reduce(|a, b| [a[0].min(b[0]), a[1].max(b[1])]);
    s.clips
        .retain(|c| c.id == first.id || !of.iter().any(|o| o.id == c.id));
    let c = find_mut(s, &first.id)?;
    (c.end, c.text, c.line) = (last, text, line);
    Ok(())
}

pub(super) fn to_line(s: &mut Sequence, ids: &[String]) -> Result<()> {
    for c in all(s, ids)? {
        let Some([from, to]) = c.line else {
            return Err("It was written by hand: there is no line it came from".into());
        };
        let c = find_mut(s, &c.id)?;
        // A short one stays a second, as when it was made.
        (c.start, c.end, c.text) = (ms(from), ms(to.max(from + 1.0)), String::new());
    }
    Ok(())
}

pub(super) fn hold(s: &mut Sequence, b: &Bench, ids: &[String], len: f64) -> Result<()> {
    for c in all(s, ids)? {
        let (x, y) = (b.start(&c), b.end(&c));
        let beside = s
            .clips
            .iter()
            .filter(|o| o.track == c.track && o.id != c.id);
        let next = beside.map(|o| b.start(o)).filter(|o| *o > x + 0.01);
        let to = (x + len).min(next.fold(f64::INFINITY, f64::min));
        if to <= y + 0.01 {
            return Err("The next caption comes right after it: split it or shorten it".into());
        }
        b.lay(find_mut(s, &c.id)?, x, to);
    }
    Ok(())
}

/// Of a caption divided: the line it follows, and what it says.
type Half = (Option<[f64; 2]>, String);

/// The two halves of a caption cut at `t`, a second of the recording: each says its own words.
pub(super) fn halves(c: &Clip, t: f64, part: f64) -> (Half, Half) {
    let words: Vec<&str> = c.text.split_whitespace().collect();
    let n = ((words.len() as f64 * part).round() as usize)
        .clamp(words.len().min(1), words.len().max(1) - 1);
    let line = |a: f64, b: f64| c.line.map(|_| [a, b]);
    let [from, to] = c.line.unwrap_or([c.start, c.end]);
    let at = if t > from && t < to {
        t
    } else {
        from + (to - from) * part
    };
    (
        (line(from, at), words[..n].join(" ")),
        (line(at, to), words[n..].join(" ")),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn said(start: f64, end: f64, text: &str) -> Said {
        Said {
            start,
            end,
            line: [start, end],
            text: text.into(),
        }
    }

    #[test]
    fn captions_are_made_split_joined_held_and_taken_back() {
        let plan = [Seg {
            start: 0.0,
            end: 20.0,
            speed: 1.0,
        }];
        let b = Bench {
            plan: &plan,
            recorded: 20.0,
            source: &|_| None,
        };
        let lines = vec![
            said(1.0, 3.0, "one two"),
            said(3.0, 4.0, "three"),
            said(9.0, 10.0, "four"),
        ];
        let make = |another| Do::Captions {
            lines: lines.clone(),
            off: false,
            another,
            lang: None,
        };
        let s = apply(&Sequence::default(), &b, &make(false)).unwrap();
        let ids: Vec<String> = s.clips.iter().map(|c| c.id.clone()).collect();
        assert_eq!(s.captions().map(|c| c.len()), Some(3));
        assert!(apply(&s, &b, &make(false)).is_err(), "they are there");

        // In another language each says what the words of its line are there.
        let hindi = Do::Captions {
            lines: vec![
                said(1.0, 1.9, "ek"),
                said(2.0, 2.9, "do"),
                said(9.0, 9.9, "char"),
            ],
            off: false,
            another: true,
            lang: Some("hi".into()),
        };
        let more = apply(&s, &b, &hindi).unwrap();
        let mut on = more.tracks.iter().filter(|t| t.kind == TrackKind::Words);
        let on = on.next_back().unwrap();
        let texts = more.clips.iter().filter(|c| c.track == on.id);
        assert_eq!(
            texts.map(|c| &*c.text).collect::<Vec<_>>(),
            ["ek do", "char"]
        );
        assert_eq!(on.name, "हिन्दी");

        // Each half says its own words, and the two are one again.
        let split = Do::Split {
            ids: vec![ids[0].clone()],
            at: 2.0,
        };
        let two = apply(&s, &b, &split).unwrap();
        assert_eq!(two.captions().unwrap()[1].line, Some([2.0, 3.0]));
        let join = Do::Join {
            ids: vec![ids[0].clone()],
        };
        let one = apply(&two, &b, &join).unwrap();
        assert_eq!(one.captions(), s.captions());
        let far = Do::Join {
            ids: vec![ids[0].clone(), ids[2].clone()],
        };
        assert!(apply(&s, &b, &far).is_err());

        // It stays until the next one comes, and not longer.
        let hold = |id: &str| Do::Hold {
            ids: vec![id.into()],
            len: 9.0,
        };
        let held = apply(&s, &b, &hold(&ids[1])).unwrap();
        assert_eq!(held.captions().unwrap()[1].end, 9.0);
        assert!(apply(&s, &b, &hold(&ids[0])).is_err());
        let back = Do::ToLine {
            ids: vec![ids[1].clone()],
        };
        assert_eq!(apply(&held, &b, &back).unwrap().captions(), s.captions());

        // Another language has the words written out; off, nothing is left of them.
        let more = apply(&s, &b, &make(true)).unwrap();
        assert_eq!(more.clips[3].text, "one two");
        assert_eq!(more.captions(), s.captions(), "the first one is burned in");
        let off = Do::Captions {
            lines: Vec::new(),
            off: true,
            another: false,
            lang: None,
        };
        assert_eq!(apply(&more, &b, &off).unwrap(), Sequence::default());
    }

    #[test]
    fn what_is_cut_and_closed_beside_them_leaves_captions_where_they_are() {
        let plan = [Seg {
            start: 0.0,
            end: 20.0,
            speed: 1.0,
        }];
        let b = Bench {
            plan: &plan,
            recorded: 20.0,
            source: &|_| None,
        };
        let mut s = Sequence::default();
        make(&mut s, &[said(6.0, 8.0, "one")], false, false).unwrap();
        s.clips.push(Clip::new("p", "v1", 1.0, 3.0));
        s.clips.push(Clip::new("q", "v1", 3.0, 5.0));
        let lift = Do::Lift {
            from: 1.0,
            to: 7.0,
            voice: false,
        };
        let after = apply(&s, &b, &lift).unwrap();
        assert_eq!(after.captions(), s.captions());

        // Made longer, it pushes nothing; taken off, the next one does not come sooner.
        make(&mut s, &[], true, false).unwrap();
        let two = [said(0.5, 2.0, "one"), said(6.0, 8.0, "two")];
        make(&mut s, &two, false, false).unwrap();
        let first = s.captions().unwrap()[0].id.clone();
        let longer = Do::Edge {
            id: first.clone(),
            side: Side::End,
            to: 2.6,
            how: How::Ripple,
            alone: false,
        };
        let after = apply(&s, &b, &longer).unwrap();
        let starts = |s: &Sequence| s.clips.iter().map(|c| c.start).collect::<Vec<_>>();
        assert_eq!(starts(&after), starts(&s));
        let gone = Do::Remove {
            ids: vec![first],
            close: true,
        };
        assert_eq!(
            apply(&s, &b, &gone).unwrap().captions().unwrap()[0].start,
            6.0
        );
    }
}
