use super::*;
use ac_render::edit::Chunk;

fn chunk(start: f64) -> Chunk {
    serde_json::from_value(serde_json::json!({
        "start": start, "end": start + 1.0, "text": "x", "p": 0.9
    }))
    .expect("a chunk")
}

#[test]
fn scenes_run_from_their_line_to_the_next_scene() {
    let chunks = Chunks {
        language: "hi".into(),
        model: "m".into(),
        terms: String::new(),
        chunks: vec![chunk(1.0), chunk(4.0), chunk(9.0)],
        ..Default::default()
    };
    let board: Board = serde_json::from_str(
            r#"{"scenes":[{"line":1,"find":"a"},{"line":3,"find":"b","move":"left","into":"whip-left"}]}"#,
        )
        .expect("a board");
    assert_eq!(board.scenes[1].motion, Move::Left);
    assert_eq!(spans(&board, &chunks, 20.0), [(0.0, 9.0), (9.0, 20.0)]);
    let mut cut = board.clone();
    cut.scenes[0].until = Some(2);
    assert_eq!(spans(&cut, &chunks, 20.0), [(0.0, 5.0), (9.0, 20.0)]);
}

#[test]
fn a_swapped_clip_keeps_its_times_and_place() {
    let mut s: seq::Sequence = serde_json::from_value(serde_json::json!({ "clips": [
            { "id": "t1", "track": "v2", "start": 4.0, "end": 9.0, "from": 2.0,
              "file": "imports/a.mp4", "place": [0.1, 0.1, 0.4, 0.0], "label": "old" }
        ] }))
    .unwrap();
    swap(&mut s, "t1", 42, "a red door").unwrap();
    let c = &s.clips[0];
    assert_eq!((c.start, c.end, c.from), (4.0, 9.0, 0.0));
    assert_eq!((c.asset, c.file.as_deref()), (Some(42), None));
    assert!(c.place.is_some() && c.label == "a red door");
    assert!(swap(&mut s, "t9", 42, "").is_err());
}

#[test]
fn kit_words_name_its_sounds() {
    let w = |q: &str| {
        KIT.iter()
            .find(|(w, _)| q.split_whitespace().any(|x| x.starts_with(w)))
            .map(|k| k.1)
    };
    assert_eq!(w("whooshing"), Some("whoosh 2"));
    assert_eq!(w("camera shutter"), Some("shutter"));
    assert_eq!(w("violin"), None);
}
