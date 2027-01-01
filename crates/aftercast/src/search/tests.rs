use super::*;
use crate::browse::{Backend, Item as I};

#[test]
fn the_browser_backend_lists_sessions_series_hits_and_actions() {
    let tmp = tempfile::tempdir().unwrap();
    let home = Home::new(tmp.path());
    home.init().unwrap();
    let dir = tmp.path().join("sessions/2026/2026-11-19_ep001");
    std::fs::create_dir_all(dir.join("derived")).unwrap();
    std::fs::write(
            dir.join("session.toml"),
            "schema_version = 1\nid = \"01JD3K8Z9Q4V6M2T7X1B5N0C8R\"\nepisode = 1\nseries = \"idd\"\nplatform = \"youtube\"\nvideo_id = \"abcdefghijk\"\ntitle_at_start = \"Writing a Rust parser\"\ncreated_at = \"2026-11-19T09:30:00Z\"\nstatus = \"posted\"\n\n[anchors]\nvod_offset_ms = 0\n",
        )
        .unwrap();
    std::fs::write(
        dir.join("derived/words.json"),
        r#"{"segments":[{"start":10.0,"end":14.0,"text":"now the borrow checker complains"}]}"#,
    )
    .unwrap();
    std::fs::write(
            dir.join("derived/passages.jsonl"),
            "{\"kind\":\"chat\",\"start\":12.0,\"end\":12.0,\"who\":\"@v\",\"text\":\"borrow checker again\"}\n",
        )
        .unwrap();
    let config = Config::default();
    let mut lib = Library::open(&home).unwrap();
    lib.sync(&home, &config).unwrap();
    let mut app = Browse {
        home: home.clone(),
        config_path: tmp.path().join("aftercast.toml"),
        config,
    };
    let q = |s: &str| crate::browse::Query::parse(s);

    // Everything: the session by name, and both passages by words.
    let r = app.search(&q("borrow"), false, None).unwrap();
    let kinds: Vec<&str> = r
        .items
        .iter()
        .map(|i| match i {
            I::Hit(h) => h.kind.as_str(),
            I::Session(_) => "session",
            _ => "?",
        })
        .collect();
    assert_eq!(
        kinds.iter().filter(|k| **k != "session").count(),
        2,
        "{kinds:?}"
    );
    let r = app.search(&q("borrow kind:chat"), false, None).unwrap();
    assert_eq!(r.items.len(), 1);
    assert!(
        app.search(&q("borrow since:2027-01-01"), false, None)
            .unwrap()
            .items
            .is_empty()
    );

    // Sessions with their own filters.
    assert_eq!(
        app.search(&q("@ status:posted"), false, None)
            .unwrap()
            .items
            .len(),
        1
    );
    assert!(
        app.search(&q("@ status:live"), false, None)
            .unwrap()
            .items
            .is_empty()
    );
    assert_eq!(
        app.search(&q("@ steps:none rust"), false, None)
            .unwrap()
            .items
            .len(),
        1
    );

    // Series, values for completion, totals.
    assert_eq!(app.search(&q("#"), false, None).unwrap().items.len(), 1);
    assert_eq!(app.values("series", "i")[0].value, "idd");
    assert_eq!(app.values("in", "ep001")[0].value, "2026-11-19_ep001");
    assert_eq!(app.totals().episodes, 1);

    // Actions for a session include delete (which asks) and reading.
    let session = app.search(&q("@"), false, None).unwrap().items.remove(0);
    let acts = app.search(&q(">"), false, Some(&session)).unwrap();
    let titles: Vec<String> = acts
        .items
        .iter()
        .filter_map(|i| {
            if let I::Command(c) = i {
                Some(c.title.clone())
            } else {
                None
            }
        })
        .collect();
    assert!(
        titles.iter().any(|t| t == "Run post") && titles.iter().any(|t| t.starts_with("Delete")),
        "{titles:?}"
    );
    let narrowed = app.search(&q("> delete"), false, Some(&session)).unwrap();
    assert!(matches!(&narrowed.items[0], I::Command(c) if c.title.starts_with("Delete")));
}
