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
