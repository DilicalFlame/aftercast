//! The rules of AGENTS.md that a program can check.

use std::fs;
use std::path::{Path, PathBuf};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn read(path: &str) -> String {
    fs::read_to_string(root().join(path)).unwrap_or_else(|e| panic!("{path}: {e}"))
}

/// The files we write under `dir`, by their path from the root.
fn files(dir: &str, kinds: &[&str]) -> Vec<String> {
    let mut found = Vec::new();
    for e in fs::read_dir(root().join(dir)).unwrap().flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        let path = format!("{dir}/{name}");
        if e.file_type().unwrap().is_dir() {
            if !["node_modules", "target", "gen"].contains(&name.as_str())
                && !name.starts_with("dist")
            {
                found.extend(files(&path, kinds));
            }
        } else if kinds.iter().any(|k| name.ends_with(k)) {
            found.push(path);
        }
    }
    found
}

#[test]
fn a_file_is_one_topic_and_not_too_long() {
    let mut long = Vec::new();
    for f in files("crates", &[".rs"]) {
        // The list of every command and its options is one thing, however long.
        if f.ends_with("tests.rs") || f.contains("/tests/") || f == "crates/aftercast/src/cli.rs" {
            continue;
        }
        let lines = read(&f).lines().count();
        if lines > 1000 {
            long.push(format!("{f}: {lines} lines"));
        }
    }
    for f in files("app/src", &[".svelte", ".js"]) {
        let size = read(&f).len();
        if size > 30_000 {
            long.push(format!("{f}: {} KB", size / 1000));
        }
    }
    assert!(
        long.is_empty(),
        "divide by topic (AGENTS.md, Files and parts): {long:#?}"
    );
}

#[test]
fn no_long_dashes() {
    let kinds = [
        ".rs", ".js", ".mjs", ".svelte", ".css", ".html", ".md", ".toml",
    ];
    let mut all = files("crates", &kinds);
    all.extend(files("app/src", &kinds));
    all.extend(files("docs", &kinds));
    all.extend(["README.md", "AGENTS.md", "CONTRIBUTING.md"].map(String::from));
    all.retain(|f| read(f).contains(['\u{2013}', '\u{2014}']));
    assert!(all.is_empty(), "an en or em dash in {all:#?}");
}

#[test]
fn crates_depend_one_way() {
    for dir in fs::read_dir(root().join("crates")).unwrap().flatten() {
        let name = dir.file_name().to_string_lossy().into_owned();
        let toml = read(&format!("crates/{name}/Cargo.toml"));
        for line in toml.lines() {
            let dep = line.split(['.', ' ', '=']).next().unwrap_or_default();
            if !dep.starts_with("ac-") && dep != "aftercast" {
                continue;
            }
            let fine = match dep {
                "ac-tui" | "ac-app" | "ac-setup" => false,
                "aftercast" => ["ac-tui", "ac-app"].contains(&name.as_str()),
                _ => name != "ac-core",
            };
            assert!(fine, "{name} must not use {dep}");
        }
    }
}

#[test]
fn one_version_and_its_notes() {
    let version = env!("CARGO_PKG_VERSION");
    let line = format!("\"version\": \"{version}\"");
    assert!(read("app/package.json").contains(&line), "app/package.json");
    assert_eq!(
        read("app/package-lock.json").matches(&line).count().min(2),
        2,
        "app/package-lock.json"
    );
    read(&format!("docs/releases/v{version}.md"));
}

/// A path in backticks that begins at the root, or at a crate, leads somewhere.
#[test]
fn the_pages_name_files_that_are_there() {
    let mut lost = Vec::new();
    for page in ["AGENTS.md", "docs/architecture.md", "CONTRIBUTING.md"] {
        for path in read(page).split('`').skip(1).step_by(2) {
            let from = match path.split('/').next() {
                _ if path.contains([' ', '<', '*', '\n', '{']) || !path.contains('/') => continue,
                Some("crates" | "app" | "docs" | "schemas" | "fixtures") => root(),
                Some(c) if c == "aftercast" || c.starts_with("ac-") => root().join("crates"),
                _ => continue,
            };
            if !from.join(path).exists() {
                lost.push(format!("{page}: {path}"));
            }
        }
    }
    assert!(lost.is_empty(), "{lost:#?}");
}
