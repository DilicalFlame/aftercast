use super::*;
use serde_json::json;
use std::collections::HashMap;

#[derive(Deserialize)]
struct Fixture {
    recorded: f64,
    plan: Vec<Seg>,
    seq: Sequence,
    cases: Vec<Case>,
}

#[derive(Deserialize)]
struct Case {
    change: Do,
    after: Sequence,
}

fn fixture(name: &str) -> Fixture {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/timelines")
        .join(format!("{name}.json"));
    serde_json::from_str(&fs::read_to_string(path).unwrap()).unwrap()
}

/// What a file is by its name: enough for the tests.
pub(super) fn by_name(c: &Clip) -> Option<Source> {
    let f = c.file.as_deref().unwrap_or("x.jpg");
    let kind = match f.rsplit('.').next().unwrap() {
        "mp4" => MediaKind::Video,
        "mp3" | "wav" => MediaKind::Audio,
        _ => MediaKind::Image,
    };
    Some(Source { kind, len: None })
}

/// A timeline with what was made named by the order it is met in.
fn same_ids(seq: &Sequence, before: &Sequence) -> Value {
    let mut s = seq.clone();
    let old: Vec<String> = before
        .clips
        .iter()
        .flat_map(|c| [Some(c.id.clone()), c.group.clone()])
        .flatten()
        .collect();
    let mut names: HashMap<String, String> = HashMap::new();
    let mut name = |id: &str| {
        if old.iter().any(|o| o == id) {
            return id.to_owned();
        }
        let n = names.len();
        let new = names.entry(id.to_owned());
        new.or_insert_with(|| format!("new{n}")).clone()
    };
    for c in &mut s.clips {
        c.id = name(&c.id);
        c.group = c.group.as_deref().map(&mut name);
    }
    serde_json::to_value(s).unwrap()
}

/// `fixtures/timelines` holds what the page's own code made of each change before the core
/// did them.
#[test]
fn the_changes_of_1_8_give_the_same_file() {
    let mut n = 0;
    for name in ["diary", "film", "bare"] {
        let f = fixture(name);
        let bench = Bench {
            plan: &f.plan,
            recorded: f.recorded,
            source: &by_name,
        };
        for c in &f.cases {
            let got_seq = apply(&f.seq, &bench, &c.change).unwrap();
            let (got, want) = (same_ids(&got_seq, &f.seq), same_ids(&c.after, &f.seq));
            assert_eq!(got, want, "{name}: {:?}", c.change);
            assert!(!named(&c.change, &f.seq, &got_seq).is_empty());
            n += 1;
        }
    }
    assert!(n >= 30, "{n}");
}

#[test]
fn what_a_newer_one_wrote_is_kept() {
    let text = json!({
        "size": [1920, 1080], "fps": 30.0, "weather": {"rain": true},
        "tracks": [{"id": "v1", "kind": "video", "name": "Scenes", "mood": 3}],
        "clips": [{"id": "c1", "track": "v1", "start": 0.0, "end": 4.0, "glow": [1, 2]}],
    });
    let seq: Sequence = serde_json::from_value(text.clone()).unwrap();
    assert_eq!(serde_json::to_value(&seq).unwrap(), text);
    let bench = Bench {
        plan: &[Seg {
            start: 0.0,
            end: 10.0,
            speed: 1.0,
        }],
        recorded: 10.0,
        source: &by_name,
    };
    let split = Do::Split {
        ids: vec!["c1".into()],
        at: 2.0,
    };
    let after = apply(&seq, &bench, &split).unwrap();
    assert!(after.clips.iter().all(|c| c.extra["glow"] == json!([1, 2])));
    assert_eq!(after.extra["weather"]["rain"], true);
}

#[test]
fn a_field_is_set_and_taken_away_by_its_name() {
    let f = fixture("diary");
    let bench = Bench {
        plan: &f.plan,
        recorded: f.recorded,
        source: &by_name,
    };
    let set = |v: Value| Do::Set {
        id: "c2".into(),
        set: v.as_object().unwrap().clone(),
    };
    let s = apply(&f.seq, &bench, &set(json!({"opacity": 0.5, "into": null}))).unwrap();
    assert_eq!((s.clips[1].opacity, &s.clips[1].into), (0.5, &None));
    assert!(apply(&f.seq, &bench, &set(json!({"id": "c9"}))).is_err());
    assert!(apply(&f.seq, &bench, &set(json!({"opacity": "much"}))).is_err());
}

/// Five clips of three seconds on the pictures, a title over the third, music under all of
/// it, and a locked track with one more: nothing of the recording is cut.
fn row() -> (Sequence, Vec<Seg>) {
    let mut s = Sequence::default();
    s.tracks[2].lock = true; // the added voice
    let mut put = |id: &str, track: &str, a: f64, b: f64, file: &str| {
        let mut c = Clip::new(id, track, a, b);
        c.file = Some(file.into());
        s.clips.push(c);
    };
    for i in 0..5 {
        let a = f64::from(i) * 3.0;
        put(&format!("c{}", i + 1), "v1", a, a + 3.0, "x.mp4");
    }
    put("t1", "v2", 7.0, 8.0, "t.jpg");
    put("m1", "a3", 0.0, 15.0, "m.mp3");
    put("l1", "a1", 12.0, 13.0, "l.wav");
    for c in &mut s.clips {
        c.from = if c.file.as_deref() == Some("x.mp4") {
            1.0
        } else {
            0.0
        };
    }
    let plan = vec![Seg {
        start: 0.0,
        end: 60.0,
        speed: 1.0,
    }];
    (s, plan)
}

/// What is left of `row` after a change: start, end and from of each clip, by its id.
fn after(change: Value) -> Result<HashMap<String, [f64; 3]>> {
    let (s, plan) = row();
    // Every video is five seconds long: one before what plays and one after it.
    let source = |c: &Clip| {
        by_name(c).map(|s| Source {
            len: Some(5.0),
            ..s
        })
    };
    let b = Bench {
        plan: &plan,
        recorded: 60.0,
        source: &source,
    };
    let now = apply(&s, &b, &serde_json::from_value(change).unwrap())?;
    let of = |c: &Clip| (c.id.clone(), [c.start, c.end, c.from]);
    Ok(now.clips.iter().map(of).collect())
}

#[test]
fn a_ripple_brings_what_follows_along() {
    let got = after(json!({"do": "edge", "id": "c2", "to": 5.0, "how": "ripple"})).unwrap();
    assert_eq!(got["c2"], [3.0, 5.0, 1.0]);
    for (id, a) in [("c3", 5.0), ("c4", 8.0), ("c5", 11.0), ("t1", 6.0)] {
        assert_eq!(got[id][0], a, "{id}");
    }
    assert_eq!(got["l1"], [12.0, 13.0, 0.0]); // locked
    assert_eq!(got["m1"][0], 0.0); // began before
    // Its start: it stays where it begins, and ends sooner.
    let got = after(json!({"do": "edge", "id": "c2", "side": "start", "to": 4.0, "how": "ripple"}));
    let got = got.unwrap();
    assert_eq!(got["c2"], [3.0, 5.0, 2.0]);
    assert_eq!(got["c3"][0], 5.0);
    // No further than its source goes.
    let got = after(json!({"do": "edge", "id": "c2", "to": 20.0, "how": "ripple"})).unwrap();
    assert_eq!(got["c2"], [3.0, 7.0, 1.0]);
}

/// Footage is a picture and a sound: whatever is done to the one, they stay in time.
#[test]
fn the_sound_of_footage_goes_where_its_picture_goes() {
    let (mut s, plan) = row();
    let mut sound = s.clips[1].clone();
    (sound.id, sound.track) = ("s2".into(), "a2".into());
    s.clips.push(sound);
    for c in s
        .clips
        .iter_mut()
        .filter(|c| ["c2", "s2"].contains(&c.id.as_str()))
    {
        c.group = Some("g1".into());
    }
    let b = Bench {
        plan: &plan,
        recorded: 60.0,
        source: &by_name,
    };
    for change in [
        json!({"do": "edge", "id": "c2", "to": 5.0, "how": "ripple"}),
        json!({"do": "edge", "id": "c2", "side": "start", "to": 4.0, "how": "ripple"}),
        json!({"do": "edge", "id": "c2", "to": 5.0, "how": "trim"}),
        json!({"do": "edge", "id": "s2", "side": "start", "to": 4.0, "how": "trim"}),
        json!({"do": "edge", "id": "c2", "to": 5.5, "how": "roll"}),
        json!({"do": "edge", "id": "c2", "to": 0.5, "how": "slip"}),
        json!({"do": "edge", "id": "c2", "to": 3.5, "how": "slide"}),
        json!({"do": "to-playhead", "ids": ["c2"], "side": "start", "at": 4.0}),
    ] {
        let now = apply(&s, &b, &serde_json::from_value(change.clone()).unwrap()).unwrap();
        let of = |id: &str| find(&now, id).map(|c| (c.start, c.end, c.from)).unwrap();
        assert_eq!(of("c2"), of("s2"), "{change}");
        assert_ne!(now, s, "{change}");
    }
}

/// Four pieces of footage in a row, a picture and a sound each: the first goes, and the rest
/// close up together.
#[test]
fn a_closed_gap_keeps_pictures_and_sounds_in_time() {
    let (mut s, plan) = row();
    s.clips.truncate(5);
    for i in 0..5 {
        let mut sound = s.clips[i].clone();
        (sound.id, sound.track) = (format!("s{i}"), "a2".into());
        sound.group = Some(format!("g{i}"));
        s.clips[i].group = sound.group.clone();
        s.clips.push(sound);
    }
    let b = Bench {
        plan: &plan,
        recorded: 60.0,
        source: &by_name,
    };
    let run = |s: &Sequence, v: Value| apply(s, &b, &serde_json::from_value(v).unwrap()).unwrap();
    let starts = |s: &Sequence, track: &str| -> Vec<f64> {
        let on = s.clips.iter().filter(|c| c.track == track);
        on.map(|c| c.start).collect()
    };
    let both = run(
        &s,
        json!({"do": "remove", "ids": ["c1", "s0"], "close": true}),
    );
    assert_eq!(starts(&both, "v1"), [0.0, 3.0, 6.0, 9.0]);
    assert_eq!(starts(&both, "a2"), [0.0, 3.0, 6.0, 9.0]);
    let holes = run(&s, json!({"do": "remove", "ids": ["c1", "s0", "c3", "s2"]}));
    let closed = run(&holes, json!({"do": "close-gaps", "track": "v1"}));
    assert_eq!(starts(&closed, "v1"), [0.0, 3.0, 6.0]);
    assert_eq!(starts(&closed, "a2"), [0.0, 3.0, 6.0]);
}

#[test]
fn a_roll_moves_one_cut_and_nothing_else() {
    let got = after(json!({"do": "edge", "id": "c2", "to": 6.4, "how": "roll"})).unwrap();
    assert_eq!((got["c2"], got["c3"]), ([3.0, 6.4, 1.0], [6.4, 9.0, 1.4]));
    assert_eq!(got["c5"], [12.0, 15.0, 1.0]);
    // Both sources hold it: one second more of c2, one second before c3.
    let got = after(json!({"do": "edge", "id": "c2", "to": 9.0, "how": "roll"})).unwrap();
    assert_eq!(got["c2"][1], 7.0);
    let got = after(json!({"do": "edge", "id": "c2", "to": 3.0, "how": "roll"})).unwrap();
    assert_eq!((got["c2"][1], got["c3"][2]), (5.0, 0.0));
    assert!(after(json!({"do": "edge", "id": "c5", "to": 14.0, "how": "roll"})).is_err());
}

#[test]
fn a_slip_and_a_slide_stop_where_the_source_does() {
    let got = after(json!({"do": "edge", "id": "c2", "to": 9.0, "how": "slip"})).unwrap();
    assert_eq!(got["c2"], [3.0, 6.0, 2.0]);
    let got = after(json!({"do": "edge", "id": "c2", "to": -4.0, "how": "slip"})).unwrap();
    assert_eq!(got["c2"], [3.0, 6.0, 0.0]);
    assert!(after(json!({"do": "edge", "id": "t1", "to": 1.0, "how": "slip"})).is_err());
    let got = after(json!({"do": "edge", "id": "c2", "to": 3.5, "how": "slide"})).unwrap();
    assert_eq!(
        (got["c1"], got["c2"], got["c3"]),
        ([0.0, 3.5, 1.0], [3.5, 6.5, 1.0], [6.5, 9.0, 1.5])
    );
    let got = after(json!({"do": "edge", "id": "c2", "to": 8.0, "how": "slide"})).unwrap();
    assert_eq!(got["c2"], [4.0, 7.0, 1.0]);
}

#[test]
fn a_trim_to_the_playhead_closes_the_gap() {
    let got = after(json!({"do": "to-playhead", "ids": ["c2"], "side": "start", "at": 4.0}));
    let got = got.unwrap();
    assert_eq!(
        (got["c2"], got["c3"][0], got["t1"][0]),
        ([3.0, 5.0, 2.0], 5.0, 6.0)
    );
    let got = after(json!({"do": "to-playhead", "ids": ["c2"], "side": "end", "at": 4.0}));
    let got = got.unwrap();
    assert_eq!(
        (got["c2"], got["c3"][0], got["l1"][0]),
        ([3.0, 4.0, 1.0], 4.0, 12.0)
    );
    assert!(after(json!({"do": "to-playhead", "ids": ["c2"], "side": "end", "at": 8.0})).is_err());
}

#[test]
fn closing_gaps_leaves_the_music() {
    let (mut s, plan) = row();
    s.clips.retain(|c| c.id != "c2" && c.id != "c4");
    let b = Bench {
        plan: &plan,
        recorded: 60.0,
        source: &by_name,
    };
    let run = |change: Value| apply(&s, &b, &serde_json::from_value(change).unwrap());
    let starts = |s: &Sequence| -> Vec<f64> { s.clips.iter().map(|c| c.start).collect() };
    let all = run(json!({"do": "close-gaps", "track": "v1"})).unwrap();
    assert_eq!(starts(&all), [0.0, 3.0, 6.0, 7.0, 0.0, 12.0]);
    let one = run(json!({"do": "close-gaps", "track": "v1", "from": 9.5, "to": 10.0})).unwrap();
    assert_eq!(starts(&one), [0.0, 6.0, 9.0, 7.0, 0.0, 12.0]);
    assert!(run(json!({"do": "close-gaps", "track": "v1", "from": 1.0, "to": 2.0})).is_err());
}
