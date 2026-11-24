//! `aftercast find`: words over every kind of passage, filters inside the query, sessions
//! by name (no model needed: `--mode words` and `--mode names`).

use std::fs;
use std::process::Command;

fn run(bin: &str, home: &std::path::Path, args: &[&str]) -> (String, String, bool) {
    let out = Command::new(bin)
        .env("AFTERCAST_NO_TOAST", "1")
        .arg("--home")
        .arg(home)
        .args(args)
        .output()
        .unwrap();
    (
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
        out.status.success(),
    )
}

#[test]
fn find_searches_every_kind_with_filters() {
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path().join("Streams");
    let bin = env!("CARGO_BIN_EXE_aftercast");
    assert!(run(bin, &home, &["init"]).2);

    let dir = home.join("sessions/2026/2026-11-19_ep001");
    fs::create_dir_all(dir.join("derived")).unwrap();
    fs::write(
        dir.join("session.toml"),
        r#"schema_version = 1
id = "01JD3K8Z9Q4V6M2T7X1B5N0C8R"
episode = 1
series = "idd"
platform = "youtube"
video_id = "abcdefghijk"
title_at_start = "Writing a Rust parser"
created_at = "2026-11-19T09:30:00Z"
status = "posted"

[anchors]
vod_offset_ms = 0
"#,
    )
    .unwrap();
    fs::write(
        dir.join("derived/words.json"),
        r#"{"segments":[{"start":10.0,"end":14.0,"text":"now the borrow checker complains"},
                        {"start":300.0,"end":304.0,"text":"lunch break soon"}]}"#,
    )
    .unwrap();
    fs::write(
        dir.join("derived/passages.jsonl"),
        concat!(
            r#"{"kind":"chat","start":12.0,"end":12.0,"who":"@viewer","text":"why does the borrow checker hate this"}"#,
            "\n",
            r#"{"kind":"shell","start":20.0,"end":20.0,"who":"C:/code","text":"cargo build --release"}"#,
            "\n",
        ),
    )
    .unwrap();

    let kinds = |args: &[&str]| -> Vec<String> {
        let (out, err, ok) = run(bin, &home, args);
        assert!(ok, "{err}");
        let v: serde_json::Value = serde_json::from_str(&out).unwrap();
        v["passages"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| p["kind"].as_str().unwrap().to_owned())
            .collect()
    };
    let mut all = kinds(&["find", "borrow checker", "--mode", "words", "--json"]);
    all.sort();
    assert_eq!(all, ["chat", "spoken"]);
    assert_eq!(
        kinds(&["find", "borrow", "kind:chat", "--mode", "words", "--json"]),
        ["chat"]
    );
    assert_eq!(
        kinds(&[
            "find",
            "cargo",
            "--kind",
            "shell,chat",
            "--mode",
            "words",
            "--json"
        ]),
        ["shell"]
    );
    assert!(
        kinds(&[
            "find",
            "borrow",
            "since:2027-01-01",
            "--mode",
            "words",
            "--json"
        ])
        .is_empty()
    );
    let (_, err, ok) = run(bin, &home, &["find", "borrow", "series:nope"]);
    assert!(!ok && err.contains("no series"), "{err}");

    let (out, _, _) = run(bin, &home, &["find", "rstprs", "--mode", "names"]);
    assert!(out.contains("2026-11-19_ep001"), "{out}");
    let (_, err, ok) = run(bin, &home, &["find", "x", "--kind", "bogus"]);
    assert!(!ok && err.contains("unknown kind"), "{err}");

    // `sessions` shows the same session with its series and filters.
    let (out, _, ok) = run(bin, &home, &["sessions", "--json", "--series", "idd"]);
    assert!(ok);
    let v: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert_eq!(v[0]["series"], "idd");
    assert_eq!(v[0]["status"], "posted");
    let (out, _, _) = run(bin, &home, &["sessions", "--status", "live"]);
    assert!(out.contains("no sessions yet"), "{out}");
    let (out, _, _) = run(bin, &home, &["sessions", "--since", "2027-01-01"]);
    assert!(out.contains("no sessions yet"), "{out}");
}
