//! Sound tracks in groups: each goes through its group's chain and level on its way out.

use super::*;

pub(super) fn new(s: &mut Sequence) -> String {
    let mut n = count(s, TrackKind::Bus) + 1;
    while s.tracks.iter().any(|t| t.id == format!("b{n}")) {
        n += 1;
    }
    let id = format!("b{n}");
    s.tracks
        .push(Track::new(&id, TrackKind::Bus, &format!("Group {n}")));
    id
}

pub(super) fn bus(s: &mut Sequence, ids: &[String], to: Option<&str>, off: bool) -> Result<()> {
    let of = |s: &Sequence, id: &str| s.tracks.iter().find(|t| t.id == id).cloned();
    for id in ids.iter().map(String::as_str).chain(to) {
        let t = of(s, id).ok_or_else(|| format!("There is no track {id}"))?;
        if t.kind == TrackKind::Video {
            return Err("Only sound tracks go in a group".into());
        }
    }
    let to = match to.filter(|_| !off).and_then(|id| of(s, id)) {
        _ if off => None,
        Some(t) if t.kind == TrackKind::Bus => Some(t.id),
        // Put on a track by itself, the two make one.
        Some(t) => Some(match t.to {
            Some(g) => g,
            None => {
                let g = new(s);
                let with = s.tracks.iter_mut().find(|o| o.id == t.id);
                with.expect("found above").to = Some(g.clone());
                g
            }
        }),
        None => Some(new(s)),
    };
    for id in ids {
        if to.as_deref().is_some_and(|g| s.inside(g, id)) {
            return Err("A group cannot go in itself".into());
        }
        let t = s.tracks.iter_mut().find(|t| t.id == *id);
        t.expect("found above").to = to.clone();
    }
    // A group nothing goes through any more is gone; one in another may be the next.
    loop {
        let used: Vec<String> = s.tracks.iter().filter_map(|t| t.to.clone()).collect();
        let was = s.tracks.len();
        s.tracks
            .retain(|t| t.kind != TrackKind::Bus || used.contains(&t.id));
        if s.tracks.len() == was {
            return Ok(());
        }
    }
}

impl Sequence {
    /// The group a track goes through, if there is one it can.
    pub fn group_of(&self, t: &Track) -> Option<&Track> {
        let to = t.to.as_deref()?;
        let bus = self.tracks.iter().find(|b| b.id == to)?;
        (bus.kind == TrackKind::Bus && !self.inside(to, &t.id)).then_some(bus)
    }

    /// Whether the group `id` is `of`, or goes through it.
    fn inside(&self, id: &str, of: &str) -> bool {
        let next = |id: &&str| {
            let t = self.tracks.iter().find(|t| t.id == **id)?;
            t.to.as_deref()
        };
        std::iter::successors(Some(id), next)
            .take(self.tracks.len() + 1)
            .any(|id| id == of)
    }
}

#[test]
fn a_group_holds_tracks_and_never_itself() {
    let plan = [];
    let b = Bench {
        plan: &plan,
        recorded: 0.0,
        source: &|_| None,
    };
    let put = |s: &Sequence, id: &str, to: Option<&str>, off| {
        let what = Do::Bus {
            ids: vec![id.into()],
            to: to.map(Into::into),
            off,
        };
        apply(s, &b, &what)
    };
    let group = |s: &Sequence, id: &str| {
        let t = s.tracks.iter().find(|t| t.id == id).unwrap();
        s.group_of(t).map(|g| g.id.clone())
    };
    let s = put(&Sequence::default(), "a3", Some("a2"), false).unwrap();
    assert_eq!(
        (group(&s, "a2"), group(&s, "a3")),
        (Some("b1".into()), Some("b1".into()))
    );
    let s = put(&s, "b1", None, false).unwrap();
    assert_eq!(group(&s, "b1").as_deref(), Some("b2"));
    assert!(put(&s, "b2", Some("b1"), false).is_err());
    assert!(put(&s, "v1", Some("b1"), false).is_err());
    // Written by hand in a circle, it is as if it went nowhere.
    let mut round = s.clone();
    round.tracks.iter_mut().find(|t| t.id == "b2").unwrap().to = Some("b1".into());
    assert_eq!(group(&round, "b1"), None);
    let s = put(&put(&s, "a2", None, true).unwrap(), "a3", None, true).unwrap();
    assert!(s.tracks.iter().all(|t| t.kind != TrackKind::Bus));
}
