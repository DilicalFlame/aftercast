use super::*;
use crate::listen::Fitted;

/// A timeline with its tracks and nothing on them, over a minute and a half.
fn empty() -> (Sequence, Vec<Seg>) {
    let plan = vec![Seg {
        start: 0.0,
        end: 90.0,
        speed: 1.0,
    }];
    (Sequence::default(), plan)
}

fn over(plan: &[Seg]) -> Bench<'_> {
    Bench {
        plan,
        recorded: 90.0,
        source: &|_| None,
    }
}

#[test]
fn a_fitted_song_crosses_at_its_joins_and_can_be_fitted_again() {
    let (mut s, plan) = empty();
    let mut c = Clip::new("s1", "a3", 5.0, 65.0);
    c.file = Some("song.mp3".into());
    (c.repeat, c.fade_out) = (true, 2.0);
    s.clips.push(c);
    let b = over(&plan);
    let way = |parts: &[[f64; 2]], rate| Do::Song {
        id: "s1".into(),
        length: 0.0,
        nth: 0,
        way: Some(Fitted {
            parts: parts.to_vec(),
            rate,
            alike: 1.0,
        }),
    };
    let one = apply(&s, &b, &way(&[[0.0, 20.0], [60.0, 80.0]], 1.0)).unwrap();
    let parts = song(&one, "s1").unwrap();
    let at: Vec<_> = parts
        .iter()
        .map(|c| (c.start, c.end, c.from, c.fade_out))
        .collect();
    assert_eq!(at, [(5.0, 25.04, 0.0, 0.0), (24.96, 45.0, 59.96, 2.0)]);
    assert!(parts.iter().all(|c| c.group.is_some() && !c.repeat));
    // Found again from any part of it, as one song; in one piece it is no group any more.
    let id = parts[1].id.clone();
    assert_eq!(song(&one, &id).unwrap().len(), 2);
    let two = apply(&one, &b, &way(&[[0.0, 50.0]], 1.0)).unwrap();
    assert_eq!((two.clips.len(), two.clips[0].end), (1, 55.0));
    assert!(two.clips[0].group.is_none());
}

#[test]
fn pictures_on_beats_follow_each_other_to_the_beat() {
    let (mut s, plan) = empty();
    for i in 0..3 {
        let at = f64::from(i) * 5.0;
        s.clips.push(Clip::new(format!("c{i}"), "v1", at, at + 4.0));
    }
    s.clips.push(Clip::new("after", "v1", 15.0, 20.0));
    let ids: Vec<String> = (0..3).map(|i| format!("c{i}")).collect();
    let beats: Vec<f64> = (0..40).map(|i| 0.2 + f64::from(i) * 0.5).collect();
    let what = Do::Beats {
        ids,
        every: Every::Beat,
        beats,
    };
    let to = apply(&s, &over(&plan), &what).unwrap();
    let at: Vec<_> = to.clips.iter().map(|c| (c.start, c.end)).collect();
    // What followed them still follows them.
    assert_eq!(at, [(0.2, 0.7), (0.7, 1.2), (1.2, 1.7), (2.7, 7.7)]);
}
