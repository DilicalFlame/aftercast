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
        // A picture and its sound were a group then, and have a link now.
        c.group = c.group.take().or(c.link.take());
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

fn shot(len: f64) -> Value {
    json!({"file": "n.mp4", "kind": "video", "len": len, "label": "n"})
}

fn on(s: &Sequence, track: &str) -> Vec<(f64, f64, f64)> {
    let mut all: Vec<_> = (s.clips.iter().filter(|c| c.track == track))
        .map(|c| (c.start, c.end, c.from))
        .collect();
    all.sort_by(|a, b| a.0.total_cmp(&b.0));
    all
}

#[test]
fn what_is_put_in_pushes_and_what_is_put_over_takes() {
    let (s, plan) = row();
    let b = Bench {
        plan: &plan,
        recorded: 60.0,
        source: &by_name,
    };
    let run = |v: Value| apply(&s, &b, &serde_json::from_value(v).unwrap()).unwrap();
    // Over the middle of a long clip: two pieces, the second from where it was.
    let over = run(json!({"do": "overwrite", "what": shot(1.0), "at": 1.0, "track": "v1"}));
    assert_eq!(
        on(&over, "v1")[..4],
        [
            (0.0, 1.0, 1.0),
            (1.0, 2.0, 0.0),
            (2.0, 3.0, 3.0),
            (3.0, 6.0, 1.0)
        ]
    );
    // Into the middle: what follows, the second half too, a second later. The rest stays.
    let into = run(json!({"do": "insert", "what": shot(1.0), "at": 1.0, "track": "v1"}));
    assert_eq!(
        on(&into, "v1")[..4],
        [
            (0.0, 1.0, 1.0),
            (1.0, 2.0, 0.0),
            (2.0, 4.0, 2.0),
            (4.0, 7.0, 1.0)
        ]
    );
    assert_eq!(on(&into, "v2"), [(8.0, 9.0, 0.0)]);
    assert_eq!(on(&into, "a1"), on(&s, "a1")); // locked
    // A picture with its own sound is cut and pushed with it.
    let mut pair = s.clone();
    let mut sound = pair.clips[0].clone();
    (sound.id, sound.track, sound.group) = ("s1".into(), "a2".into(), Some("g".into()));
    pair.clips[0].group = sound.group.clone();
    pair.clips.push(sound);
    let what = json!({"do": "insert", "what": shot(1.0), "at": 1.0, "track": "v1"});
    let pushed = apply(&pair, &b, &serde_json::from_value(what).unwrap()).unwrap();
    assert_eq!(on(&pushed, "a2"), [(0.0, 1.0, 1.0), (2.0, 4.0, 2.0)]);
    // Where there is room, nothing is pushed.
    let room = run(json!({"do": "insert", "what": shot(2.0), "at": 3.0, "track": "v2"}));
    assert_eq!(on(&room, "v2")[1], on(&s, "v2")[0]);
}

#[test]
fn a_stretch_is_lifted_out_or_taken_out() {
    let (s, plan) = row();
    let b = Bench {
        plan: &plan,
        recorded: 60.0,
        source: &by_name,
    };
    let run = |v: Value| apply(&s, &b, &serde_json::from_value(v).unwrap()).unwrap();
    let lifted = run(json!({"do": "lift", "from": 1.0, "to": 7.5}));
    assert_eq!(on(&lifted, "v1")[..2], [(0.0, 1.0, 1.0), (7.5, 9.0, 2.5)]);
    assert_eq!(on(&lifted, "v2"), [(7.5, 8.0, 0.0)]);
    // The locked track keeps its own.
    assert_eq!(on(&lifted, "a1"), on(&s, "a1"));
    let out = run(json!({"do": "extract", "from": 1.0, "to": 7.5, "voice": false}));
    assert_eq!(on(&out, "v1")[..2], [(0.0, 1.0, 1.0), (1.0, 2.5, 2.5)]);
    // Cut out of the recording as well, the cut closes it: the clips stand where they do.
    let cut = run(json!({"do": "extract", "from": 1.0, "to": 7.5}));
    assert_eq!(on(&cut, "v1"), on(&lifted, "v1"));
    assert!(
        apply(
            &s,
            &b,
            &Do::Lift {
                from: 2.0,
                to: 2.0,
                voice: true
            }
        )
        .is_err()
    );
}

#[test]
fn a_clip_in_a_wait_lies_where_it_is_put() {
    let (s, _) = row();
    let seg = |start, end, speed| Seg { start, end, speed };
    let one = [seg(0.0, 60.0, 1.0)];
    let b = Bench {
        plan: &one,
        recorded: 60.0,
        source: &by_name,
    };
    let ready = make_way(&s, &b, 4.0);
    // 5 s of waiting at 4 s: the clip across it is cut, and its second half comes after.
    let plan = [
        seg(0.0, 4.0, 1.0),
        seg(4.0, 4.02, 0.004),
        seg(4.02, 60.0, 1.0),
    ];
    let b = Bench { plan: &plan, ..b };
    let what = serde_json::from_value(shot(5.0)).unwrap();
    let put = Do::Insert {
        what,
        at: 4.0,
        track: Some("v1".into()),
        voice: true,
    };
    let after = apply(&ready, &b, &put).unwrap();
    let mut all: Vec<_> = (after.clips.iter().filter(|c| c.track == "v1"))
        .map(|c| (ms(b.start(c)), ms(b.end(c))))
        .collect();
    all.sort_by(|a, b| a.0.total_cmp(&b.0));
    assert_eq!(
        all[..5],
        [
            (0.0, 3.0),
            (3.0, 4.0),
            (4.0, 9.0),
            (9.0, 10.98),
            (10.98, 13.98)
        ]
    );
    // Any moment of the wait is kept to less than a millisecond.
    for e in [4.1, 5.5, 8.999] {
        assert!((b.edit(b.at(e)) - e).abs() < 0.001, "{e}");
    }
}

#[test]
fn a_marker_on_a_clip_goes_where_it_goes() {
    let (s, plan) = row();
    let b = Bench {
        plan: &plan,
        recorded: 60.0,
        source: &by_name,
    };
    let run = |s: &Sequence, v: Value| apply(s, &b, &serde_json::from_value(v).unwrap());
    let s = run(
        &s,
        json!({"do": "marker", "at": 5.0, "clip": "c2", "words": "here"}),
    )
    .unwrap();
    let at = |s: &Sequence| {
        let m = &s.markers[0];
        let c = find(s, m.clip.as_ref().unwrap()).unwrap();
        b.start(c) + m.at - c.from
    };
    assert_eq!(at(&s), 5.0);
    let on = s.clips.iter().find(|c| c.id == "c2").unwrap();
    let moved = json!({"do": "lay", "clips": [{"id": on.id, "on": 20.0, "off": 23.0}]});
    assert_eq!(at(&run(&s, moved).unwrap()), 22.0);
    // Split before it, it is on the second piece; removed with its clip.
    let split = run(&s, json!({"do": "split", "ids": ["c2"], "at": 4.0})).unwrap();
    assert_ne!(split.markers[0].clip.as_deref(), Some("c2"));
    assert_eq!(at(&split), 5.0);
    let gone = run(&s, json!({"do": "remove", "ids": ["c2"]})).unwrap();
    assert!(gone.markers.is_empty());
    assert!(run(&s, json!({"do": "marker", "at": 9.0, "clip": "c2"})).is_err());
    assert!(run(&s, json!({"do": "marker", "id": "m1", "colour": "plaid"})).is_err());
    // A note is no part of the video.
    assert_eq!(s.plain(), row().0);
}

/// Two videos of 4 s with their sound, side by side at 0 and 4, each from 1 s of a file of 10.
fn pairs() -> (Sequence, Vec<Seg>) {
    let (mut s, plan) = row();
    s.clips.clear();
    let b = Bench {
        plan: &plan,
        recorded: 60.0,
        source: &by_name,
    };
    for (at, file) in [(0.0, "x.mp4"), (4.0, "y.mp4")] {
        let what = json!({"file": file, "kind": "video", "len": 4.0, "sound": true});
        let add = json!({"do": "add", "what": what, "at": at, "track": "v1"});
        s = apply(&s, &b, &serde_json::from_value(add).unwrap()).unwrap();
    }
    s.clips.iter_mut().for_each(|c| c.from = 1.0);
    (s, plan)
}

/// A file of 10 s, its sound beside it.
fn ten(c: &Clip) -> Option<Source> {
    Some(Source {
        kind: by_name(c)?.kind,
        len: Some(10.0),
    })
}

#[test]
fn a_pair_keeps_step_until_it_is_let_go() {
    let (s, plan) = pairs();
    let b = Bench {
        plan: &plan,
        recorded: 60.0,
        source: &ten,
    };
    let run = |s: &Sequence, v: Value| apply(s, &b, &serde_json::from_value(v).unwrap()).unwrap();
    let id = |s: &Sequence, i: usize| s.clips[i].id.clone(); // picture, sound, picture, sound
    let (seen, heard) = (id(&s, 0), id(&s, 1));
    assert!(s.clips[0].link.is_some() && s.clips[0].link == s.clips[1].link);
    for how in ["trim", "ripple", "roll", "slip"] {
        for which in [&seen, &heard] {
            let v = json!({"do": "edge", "id": which, "to": 3.0, "how": how});
            let after = run(&s, v);
            assert_eq!(on(&after, "v1"), on(&after, "a4"), "{how} {which}");
            assert_ne!(on(&after, "v1"), on(&s, "v1"), "{how} {which}");
            assert_eq!(adrift(&after, &b, which), Ok(0.0));
        }
    }
    // One half alone, and both again from there: each keeps what it has over the other.
    let alone = json!({"do": "edge", "id": heard, "to": 3.0, "how": "trim", "alone": true});
    let after = run(&s, alone);
    assert_eq!((on(&after, "v1")[0].1, on(&after, "a4")[0].1), (4.0, 3.0));
    let split = run(&s, json!({"do": "split", "ids": [seen, heard], "at": 2.0}));
    let links: std::collections::HashSet<_> = split.clips.iter().map(|c| &c.link).collect();
    assert_eq!(links.len(), 3);
    // By one half, and a pair of before there were links: the same.
    let mut old = s.clone();
    for c in &mut old.clips[..2] {
        (c.link, c.group) = (None, Some("g1".into()));
    }
    let by_one = run(&old, json!({"do": "split", "ids": [heard], "at": 2.0}));
    assert_eq!(on(&by_one, "v1"), on(&split, "v1"));
    assert_eq!(on(&by_one, "a4"), on(&split, "a4"));
    assert!(by_one.clips.iter().all(|c| c.group.is_none()));
    let free = run(&s, json!({"do": "link", "ids": [heard], "on": false}));
    let moved = run(
        &free,
        json!({"do": "edge", "id": seen, "to": 3.0, "how": "trim"}),
    );
    assert_eq!((on(&moved, "v1")[0].1, on(&moved, "a4")[0].1), (3.0, 4.0));
    let joined = run(
        &moved,
        json!({"do": "link", "ids": [seen, heard], "on": true}),
    );
    assert!(joined.clips[0].link.is_some() && joined.clips[0].link == joined.clips[1].link);
}

#[test]
fn a_sound_leads_and_comes_back_in_step() {
    let (s, plan) = pairs();
    let b = Bench {
        plan: &plan,
        recorded: 60.0,
        source: &ten,
    };
    let run = |s: &Sequence, v: Value| apply(s, &b, &serde_json::from_value(v).unwrap()).unwrap();
    let (seen, heard) = (s.clips[2].id.clone(), s.clips[3].id.clone());
    // The next voice before its picture: both are heard for half a second.
    let first = run(&s, json!({"do": "lead", "id": seen, "sound": 0.5}));
    assert_eq!(on(&first, "a4"), [(0.0, 4.0, 1.0), (3.5, 8.0, 0.5)]);
    assert_eq!(on(&first, "v1"), on(&s, "v1"));
    // The last voice goes on over the next picture.
    let late = run(&s, json!({"do": "lead", "id": seen, "sound": -0.5}));
    assert_eq!(on(&late, "a4"), [(0.0, 4.5, 1.0), (4.5, 8.0, 1.5)]);
    assert_eq!(adrift(&late, &b, &seen), Ok(0.0));
    // Moved by three frames on its own it is late, and is moved or slipped back.
    let lay = json!({"do": "lay", "clips": [{"id": heard, "on": 4.1, "off": 8.1}]});
    let off = run(&s, lay);
    assert!((adrift(&off, &b, &seen).unwrap() - 0.1).abs() < 1e-9);
    let moved = run(&off, json!({"do": "step", "id": seen}));
    assert_eq!(on(&moved, "a4"), on(&s, "a4"));
    let slipped = run(&off, json!({"do": "step", "id": heard, "slip": true}));
    assert_eq!(on(&slipped, "a4")[1], (4.1, 8.1, 1.1));
    assert_eq!(adrift(&slipped, &b, &seen), Ok(0.0));
    // Two sounds crossed for a second about their cut.
    let crossed = run(&s, json!({"do": "cross", "id": heard, "len": 1.0}));
    assert_eq!(on(&crossed, "a4"), [(0.0, 4.5, 1.0), (3.5, 8.0, 0.5)]);
}

#[test]
fn lights_say_where_and_a_free_track_stays() {
    let (mut s, plan) = row();
    let b = Bench {
        plan: &plan,
        recorded: 60.0,
        source: &by_name,
    };
    let run = |s: &Sequence, v: Value| apply(s, &b, &serde_json::from_value(v).unwrap());
    let set = |s: &mut Sequence, id: &str, f: &dyn Fn(&mut Track)| {
        f(s.tracks.iter_mut().find(|t| t.id == id).unwrap());
    };
    // Only the pictures: the title over them stays.
    set(&mut s, "v2", &|t| t.aim = Some(false));
    let out = run(&s, json!({"do": "lift", "from": 1.0, "to": 9.0})).unwrap();
    assert_eq!(on(&out, "v2"), on(&s, "v2"));
    assert_eq!(on(&out, "v1").len(), 3);
    // Free, it stays while the others close up; else it comes along.
    let close = json!({"do": "extract", "from": 1.0, "to": 2.0, "voice": false});
    assert_eq!(
        on(&run(&s, close.clone()).unwrap(), "v2"),
        [(6.0, 7.0, 0.0)]
    );
    set(&mut s, "v2", &|t| t.free = true);
    assert_eq!(on(&run(&s, close).unwrap(), "v2"), on(&s, "v2"));
    // No light on: it says so.
    s.tracks.iter_mut().for_each(|t| t.aim = Some(false));
    let none = json!({"do": "overwrite", "what": shot(1.0), "at": 1.0});
    assert!(run(&s, none).unwrap_err().contains("light"));
    assert!(
        run(
            &s,
            json!({"do": "lift", "from": 1.0, "to": 2.0, "voice": false})
        )
        .is_err()
    );
}

#[test]
fn a_clip_gets_slower_and_what_follows_comes_along() {
    let (s, plan) = pairs();
    let b = Bench {
        plan: &plan,
        recorded: 60.0,
        source: &ten,
    };
    let run = |s: &Sequence, v: Value| apply(s, &b, &serde_json::from_value(v).unwrap()).unwrap();
    let (seen, heard) = (s.clips[0].id.clone(), s.clips[1].id.clone());
    let slow = run(&s, json!({"do": "speed", "ids": [seen], "speed": 0.5}));
    assert_eq!(on(&slow, "v1"), [(0.0, 8.0, 1.0), (8.0, 12.0, 1.0)]);
    assert_eq!(on(&slow, "a4"), on(&slow, "v1"));
    assert_eq!(slow.clips[1].speed, 0.5);
    // Split at any speed: the two halves play what the one played.
    let split = run(&slow, json!({"do": "split", "ids": [heard], "at": 5.0}));
    assert_eq!(on(&split, "v1")[..2], [(0.0, 5.0, 1.0), (5.0, 8.0, 3.5)]);
    assert_eq!(on(&split, "a4"), on(&split, "v1"));
    // As long as it was, and more of its source: no more than there is.
    let fast = json!({"do": "speed", "ids": [seen], "speed": 3.0, "keep": true});
    assert_eq!(on(&run(&s, fast), "v1"), [(0.0, 3.0, 1.0), (4.0, 8.0, 1.0)]);
    // Back at its speed it is what it was.
    let back = run(&slow, json!({"do": "speed", "ids": [seen], "speed": 1.0}));
    assert_eq!(back, s);
    // Trimmed and slipped by what is seen: three seconds are one and a half of its file.
    let trim = json!({"do": "edge", "id": seen, "side": "start", "to": 3.0, "how": "trim"});
    assert_eq!(on(&run(&slow, trim), "v1")[0], (3.0, 8.0, 2.5));
    let on_to = json!({"do": "edge", "id": seen, "to": 99.0, "how": "ripple"});
    assert_eq!(on(&run(&slow, on_to), "v1")[0], (0.0, 18.0, 1.0));
    // An edge pulled stretches it, and it stays in step with a sound that leads.
    let pull = json!({"do": "edge", "id": seen, "to": 2.0, "how": "stretch"});
    let pulled = run(&s, pull);
    assert_eq!(
        (on(&pulled, "a4")[0], pulled.clips[0].speed),
        ((0.0, 2.0, 1.0), 2.0)
    );
    let second = s.clips[2].id.clone();
    let led = run(&s, json!({"do": "lead", "id": second, "sound": 0.5}));
    for keep in [false, true] {
        let v = json!({"do": "speed", "ids": [second], "speed": 0.5, "keep": keep});
        let now = run(&led, v);
        assert!(adrift(&now, &b, &second).unwrap().abs() < 0.002, "{keep}");
    }
}

#[test]
fn a_cut_through_which_a_file_goes_on_is_joined_again() {
    let (mut s, plan) = pairs();
    s.clips.iter_mut().for_each(|c| c.speed = 0.8);
    let b = Bench {
        plan: &plan,
        recorded: 60.0,
        source: &by_name,
    };
    let run = |s: &Sequence, v: Value| apply(s, &b, &serde_json::from_value(v).unwrap());
    let seen = s.clips[0].id.clone();
    s.clips[0].fade_out = 0.5;
    s.clips[0].keys = key();
    let mut cut = s.clone();
    for at in [0.9, 1.7, 3.1] {
        let id = cut
            .clips
            .iter()
            .filter(|c| c.track == "v1")
            .map(|c| (b.start(c), c.id.clone()));
        let id = id
            .filter(|c| c.0 < at)
            .max_by(|p, q| p.0.total_cmp(&q.0))
            .unwrap()
            .1;
        cut = run(&cut, json!({"do": "split", "ids": [id], "at": at})).unwrap();
    }
    assert_eq!((cut.clips.len(), through(&cut, &b).len()), (10, 6));
    let mut joined = run(&cut, json!({"do": "rejoin"})).unwrap();
    joined
        .clips
        .sort_by_key(|c| s.clips.iter().position(|o| o.id == c.id));
    assert_eq!(joined, s);
    // One in other colours is another look: that cut is meant.
    let id = cut
        .clips
        .iter()
        .find(|c| c.track == "v1" && c.id != seen && c.start < 3.0);
    let id = id.unwrap().id.clone();
    let grey = json!({"do": "set", "id": id, "set": {"grade": {"saturation": 0.0}}});
    assert_eq!(through(&run(&cut, grey).unwrap(), &b).len(), 4);
}

#[test]
fn only_what_is_named_is_pasted() {
    let (s, plan) = pairs();
    let b = Bench {
        plan: &plan,
        recorded: 60.0,
        source: &ten,
    };
    let run = |s: &Sequence, v: Value| apply(s, &b, &serde_json::from_value(v).unwrap());
    let mut like = s.clips[0].clone();
    (like.gain, like.rotate, like.opacity) = (0.3, 20.0, 0.4);
    like.grade.contrast = 1.4;
    let id = s.clips[2].id.clone();
    let paste = json!({"do": "paste-some", "ids": [id], "like": like, "what": ["colours"]});
    let after = run(&s, paste).unwrap();
    let mut want = s.clone();
    (want.clips[2].grade.contrast, want.clips[2].opacity) = (1.4, 0.4);
    assert_eq!(after, want);
    let wrong = json!({"do": "paste-some", "ids": [id], "like": like, "what": ["smell"]});
    assert!(run(&s, wrong).unwrap_err().contains("place"));
    // Every field it names is one a clip has.
    let full = serde_json::to_value(Clip {
        fade_in: 1.0,
        fade_out: 1.0,
        speed: 2.0,
        tape: true,
        pitch: 1.0,
        pan: 1.0,
        gain: 0.5,
        duck: true,
        ducking: serde_json::from_value(json!({"by": 9.0})).unwrap(),
        chain: vec![tone("cut=80").unwrap()],
        rotate: 1.0,
        tilt: [1.0; 2],
        flip_x: true,
        flip_y: true,
        opacity: 0.5,
        motion: Move::In,
        fit: Fit::Contain,
        place: Some([0.0; 4]),
        crop: Some([0.0; 4]),
        anim_in: Some("pop".into()),
        anim_out: Some("pop".into()),
        into: Some("dip".into()),
        out: Some("dip".into()),
        keys: key(),
        grade: Grade {
            blur: 1.0,
            ..Grade::default()
        },
        ..s.clips[0].clone()
    })
    .unwrap();
    for f in SOME.iter().flat_map(|x| x.1) {
        assert!(full.get(f).is_some(), "{f}");
    }
}

#[test]
fn another_file_keeps_all_but_the_file() {
    let (mut s, plan) = pairs();
    s.clips[0].fade_in = 0.4;
    let len = |c: &Clip| {
        let len = if c.file.as_deref() == Some("short.mp4") {
            3.0
        } else {
            10.0
        };
        Some(Source {
            kind: by_name(c)?.kind,
            len: Some(len),
        })
    };
    let b = Bench {
        plan: &plan,
        recorded: 60.0,
        source: &len,
    };
    let run = |v: Value| apply(&s, &b, &serde_json::from_value(v).unwrap()).unwrap();
    let id = s.clips[0].id.clone();
    let put = json!({"do": "replace", "id": id, "file": "short.mp4", "from": 1.0, "sound": true});
    let gap = run(put.clone());
    assert_eq!(on(&gap, "v1")[0], (0.0, 2.0, 1.0));
    assert_eq!(on(&gap, "a4")[0], (0.0, 2.0, 1.0));
    assert_eq!(
        (gap.clips[0].fade_in, &gap.clips[0].link),
        (0.4, &s.clips[0].link)
    );
    let mut slow = put;
    slow["slow"] = json!(true);
    let slow = run(slow);
    assert_eq!(
        (on(&slow, "v1")[0], slow.clips[0].speed),
        ((0.0, 4.0, 1.0), 0.5)
    );
}

fn key() -> Points {
    serde_json::from_value(json!([{"at": 1.0, "x": 0.2, "y": 0.5}])).unwrap()
}

/// A file of 10 s, 2 to 5 of it marked, and a hole in the video from 20 to 24: each pair of
/// three marks says the fourth.
#[test]
fn three_marks_say_the_fourth() {
    let (s, plan) = pairs();
    let b = Bench {
        plan: &plan,
        recorded: 60.0,
        source: &ten,
    };
    let put = |file: [Option<f64>; 2], video: [Option<f64>; 2], speed: bool| {
        let what = json!({"file": "z.mp4", "kind": "video", "len": 10.0, "sound": true,
            "from": file[0], "to": file[1]});
        let v = json!({"do": "fit", "what": what, "from": video[0], "to": video[1],
            "track": "v1", "speed": speed});
        let after = apply(&s, &b, &serde_json::from_value(v).unwrap())?;
        assert_eq!(on(&after, "v1"), on(&after, "a4"));
        let c = after
            .clips
            .iter()
            .find(|c| c.file.as_deref() == Some("z.mp4"))
            .unwrap();
        Ok::<_, String>((b.start(c), b.end(c), c.from, c.speed))
    };
    let (x, y, a, z) = (Some(2.0), Some(5.0), Some(20.0), Some(24.0));
    assert_eq!(put([x, y], [a, None], false), Ok((20.0, 23.0, 2.0, 1.0)));
    assert_eq!(put([x, y], [None, z], false), Ok((21.0, 24.0, 2.0, 1.0)));
    assert_eq!(put([x, None], [a, z], false), Ok((20.0, 24.0, 2.0, 1.0)));
    assert_eq!(put([None, y], [a, z], false), Ok((20.0, 24.0, 1.0, 1.0)));
    // All four: three seconds in the time of four, or as long as they are.
    assert_eq!(put([x, y], [a, z], true), Ok((20.0, 24.0, 2.0, 0.75)));
    assert_eq!(
        put([x, y], [a, Some(22.0)], false),
        Ok((20.0, 22.0, 2.0, 1.0))
    );
    // With none in the file it is all of it.
    assert_eq!(
        put([None, None], [a, None], false),
        Ok((20.0, 30.0, 0.0, 1.0))
    );
    assert!(put([None, Some(1.0)], [a, z], false).is_err());
    assert!(put([Some(9.0), None], [a, z], false).is_err());
}

#[test]
fn cuts_found_in_a_clip_are_cuts_or_markers() {
    let (mut s, plan) = pairs();
    let b = Bench {
        plan: &plan,
        recorded: 60.0,
        source: &ten,
    };
    let run = |s: &Sequence, v: Value| apply(s, &b, &serde_json::from_value(v).unwrap());
    s.clips[0].speed = 0.5;
    s.clips[1].speed = 0.5; // 4 s of it play 1 to 3 of the file
    let id = s.clips[0].id.clone();
    let found = json!({"do": "scenes", "id": id, "at": [0.5, 1.5, 2.25, 7.0], "cut": true});
    let cut = run(&s, found.clone()).unwrap();
    let want = [
        (0.0, 1.0, 1.0),
        (1.0, 2.5, 1.5),
        (2.5, 4.0, 2.25),
        (4.0, 8.0, 1.0),
    ];
    assert_eq!(
        (on(&cut, "v1"), on(&cut, "a4")),
        (want.to_vec(), want.to_vec())
    );
    let mut marked = found;
    marked["cut"] = json!(false);
    let marked = run(&s, marked).unwrap();
    let at: Vec<f64> = marked.markers.iter().map(|m| m.at).collect();
    assert_eq!((at, marked.clips.len()), (vec![1.5, 2.25], s.clips.len()));
    let none = json!({"do": "scenes", "id": id, "at": [9.0]});
    assert!(run(&s, none).is_err());
}

#[test]
fn a_clip_carried_to_the_front_leaves_nothing_open() {
    let (mut s, plan) = pairs();
    let b = Bench {
        plan: &plan,
        recorded: 60.0,
        source: &ten,
    };
    let run = |s: &Sequence, v: Value| apply(s, &b, &serde_json::from_value(v).unwrap()).unwrap();
    s.clips.clear();
    let mut at = 0.0;
    for (i, len) in [2.0, 3.0, 4.0, 1.0, 5.0].into_iter().enumerate() {
        let what = json!({"file": format!("{i}.mp4"), "kind": "video", "len": len, "sound": true});
        s = run(
            &s,
            json!({"do": "add", "what": what, "at": at, "track": "v1"}),
        );
        at += len;
    }
    let mut title = Clip::new("t", "v2", 6.0, 7.0); // over the third
    title.text = "words".into();
    s.clips.push(title);
    let order = |s: &Sequence, track: &str| -> Vec<(String, f64, f64)> {
        let mut l: Vec<_> = (s.clips.iter().filter(|c| c.track == track))
            .map(|c| (c.file.clone().unwrap_or_default(), c.start, c.end))
            .collect();
        l.sort_by(|a, b| a.1.total_cmp(&b.1));
        l
    };
    let id = |s: &Sequence, file: &str| {
        let c = s
            .clips
            .iter()
            .find(|c| c.track == "v1" && c.file.as_deref() == Some(file));
        c.unwrap().id.clone()
    };
    let want = |l: &[(&str, f64, f64)]| -> Vec<(String, f64, f64)> {
        l.iter().map(|x| (x.0.to_owned(), x.1, x.2)).collect()
    };
    let front = run(
        &s,
        json!({"do": "move", "id": id(&s, "2.mp4"), "before": id(&s, "0.mp4")}),
    );
    let now = want(&[
        ("2.mp4", 0.0, 4.0),
        ("0.mp4", 4.0, 6.0),
        ("1.mp4", 6.0, 9.0),
        ("3.mp4", 9.0, 10.0),
        ("4.mp4", 10.0, 15.0),
    ]);
    assert_eq!(
        (order(&front, "v1"), order(&front, "a4")),
        (now.clone(), now)
    );
    assert_eq!(order(&front, "v2"), want(&[("", 1.0, 2.0)]));
    let last = run(&s, json!({"do": "move", "id": id(&s, "0.mp4")}));
    assert_eq!(
        order(&last, "v1").last(),
        want(&[("0.mp4", 13.0, 15.0)]).first()
    );
    assert_eq!(order(&last, "v1")[0], want(&[("1.mp4", 0.0, 3.0)])[0]);
}

#[test]
fn many_cuts_get_their_way_in_at_once() {
    let (s, plan) = pairs();
    let b = Bench {
        plan: &plan,
        recorded: 60.0,
        source: &ten,
    };
    let run = |v: Value| apply(&s, &b, &serde_json::from_value(v).unwrap());
    let ids: Vec<String> = s.clips.iter().take(3).map(|c| c.id.clone()).collect();
    let after =
        run(json!({"do": "ways", "ids": ids, "into": ["push-left", "push-up 0.4"]})).unwrap();
    let got: Vec<_> = after.clips.iter().map(|c| c.into.as_deref()).collect();
    assert_eq!(
        got[..3],
        [Some("push-left"), Some("push-up 0.4"), Some("push-left")]
    );
    assert!(run(json!({"do": "ways", "ids": ids, "into": ["sideways"]})).is_err());
}
