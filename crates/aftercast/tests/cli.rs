//! End-to-end tests of the `aftercast` binary.

use std::path::Path;
use std::process::{Command, Output};

fn aftercast(home: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_aftercast"))
        .arg("--home")
        .arg(home)
        .args(args)
        .output()
        .expect("binary runs")
}

fn stdout(out: &Output) -> String {
    String::from_utf8_lossy(&out.stdout).into_owned()
}

#[test]
fn sessions_lists_nothing_then_json() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("Streams");
    assert_eq!(aftercast(&home, &["init"]).status.code(), Some(0));
    let out = aftercast(&home, &["sessions"]);
    assert_eq!(out.status.code(), Some(0));
    assert!(stdout(&out).contains("no sessions yet"));
    let out = aftercast(&home, &["sessions", "--json"]);
    assert_eq!(stdout(&out).trim(), "[]");
}

#[test]
fn init_creates_tree_then_skips_existing() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("Streams");

    let out = aftercast(&home, &["init"]);
    assert_eq!(out.status.code(), Some(0));
    assert!(!stdout(&out).contains("skipped"));
    for path in [
        "aftercast.toml",
        "templates/session-readme.md",
        "templates/partials/commands.md",
        "templates/partials/links.md",
        "templates/partials/support.md",
        "state/state.toml",
    ] {
        assert!(home.join(path).is_file(), "{path}");
    }
    for path in ["overlays", "logs", "library", "sessions"] {
        assert!(home.join(path).is_dir(), "{path}");
    }

    let out = aftercast(&home, &["init"]);
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(stdout(&out).matches("exists, skipped").count(), 6);
}

#[test]
fn doctor_with_invalid_toml_exits_2() {
    let dir = tempfile::tempdir().unwrap();
    let config = dir.path().join("aftercast.toml");
    std::fs::write(
        &config,
        "[channel]
episode_pad = \"3\"
",
    )
    .unwrap();
    let out = aftercast(dir.path(), &["doctor"]);
    assert_eq!(out.status.code(), Some(2));
    assert!(
        stdout(&out).contains("aftercast.toml:2:15: "),
        "{}",
        stdout(&out)
    );
}

#[test]
fn template_vars_without_previous_session_uses_current_series() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("Streams");
    assert_eq!(aftercast(&home, &["init"]).status.code(), Some(0));

    // Fresh home with no sessions: falls back to the auto-selected (default) series.
    let out = aftercast(&home, &["template", "vars"]);
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let text = stdout(&out);
    assert!(text.contains("next session #1 (series idd"), "{text}");
    assert!(text.contains("Insomnia Driven Development"), "{text}");

    let out = aftercast(&home, &["template", "vars", "--json"]);
    assert_eq!(out.status.code(), Some(0));
    let v: serde_json::Value = serde_json::from_str(&stdout(&out)).unwrap();
    assert_eq!(v["channel"]["short"], "IDD");
    assert_eq!(v["stream"]["episode"], 1);
    assert_eq!(v["stream"]["episode_padded"], "001");

    // `check` and `preview` work without a previous session too.
    assert_eq!(
        aftercast(&home, &["template", "check"]).status.code(),
        Some(0)
    );
    let out = aftercast(&home, &["template", "preview", "--no-pager"]);
    assert_eq!(out.status.code(), Some(0));
    assert!(stdout(&out).contains("Insomnia Driven Development #001"));

    // Switching to a new series auto-selects it and picks up its vars.toml.
    assert_eq!(
        aftercast(&home, &["series", "new", "Rust Deep Dives"])
            .status
            .code(),
        Some(0)
    );
    std::fs::create_dir_all(home.join("templates/rust-deep-dives")).unwrap();
    std::fs::write(
        home.join("templates/rust-deep-dives/vars.toml"),
        "tagline = \"Slow, careful Rust.\"\n",
    )
    .unwrap();

    let out = aftercast(&home, &["template", "vars"]);
    assert_eq!(out.status.code(), Some(0));
    let text = stdout(&out);
    assert!(
        text.contains("next session #1 (series rust-deep-dives"),
        "{text}"
    );
    assert!(
        text.contains("\"Slow, careful Rust.\"   (from vars.toml)"),
        "{text}"
    );

    let out = aftercast(&home, &["template", "vars", "--json"]);
    assert_eq!(out.status.code(), Some(0));
    let v: serde_json::Value = serde_json::from_str(&stdout(&out)).unwrap();
    assert_eq!(v["channel"]["series"], "Rust Deep Dives");
    assert_eq!(v["channel"]["short"], "RDD");
    assert_eq!(v["vars"]["tagline"], "Slow, careful Rust.");

    // Explicit missing session still errors.
    let out = aftercast(&home, &["template", "vars", "5"]);
    assert_ne!(out.status.code(), Some(0));
}

#[test]
fn template_vars_uses_series_session_when_present_and_next_when_switched() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("Streams");
    assert_eq!(aftercast(&home, &["init"]).status.code(), Some(0));
    assert_eq!(
        aftercast(&home, &["series", "new", "Rust Deep Dives"])
            .status
            .code(),
        Some(0)
    );

    // Run one mock session in `rust-deep-dives` (`idd` still has no sessions).
    let port = std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let cfg_path = home.join("aftercast.toml");
    let cfg = std::fs::read_to_string(&cfg_path)
        .unwrap()
        .replace("port = 7878", &format!("port = {port}"));
    std::fs::write(&cfg_path, cfg).unwrap();

    let fixture = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/basic");
    let script = dir.path().join("run.txt");
    std::fs::write(&script, "quit\n").unwrap();
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_aftercast"))
        .arg("--home")
        .arg(&home)
        .arg("--mock")
        .arg(&fixture)
        .args(["abcdefghijk", "--no-tui", "--script"])
        .arg(&script)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );

    // Current series `rust-deep-dives` has a previous session, even though `state.last_session` is None.
    let out = aftercast(&home, &["template", "vars"]);
    assert_eq!(out.status.code(), Some(0));
    let text = stdout(&out);
    assert!(
        text.contains("variables for session ") && text.contains("(series rust-deep-dives)"),
        "{text}"
    );
    assert!(text.contains("mock stream"), "{text}");

    // Switching back to `idd` (no sessions yet) shows next session vars for `idd`.
    assert_eq!(
        aftercast(&home, &["series", "use", "idd"]).status.code(),
        Some(0)
    );
    let out = aftercast(&home, &["template", "vars"]);
    assert_eq!(out.status.code(), Some(0));
    let text = stdout(&out);
    assert!(text.contains("next session #1 (series idd"), "{text}");
}
