//! `aftercast skills`: the Claude Code skills that come with aftercast, built into the
//! program, installed in one go into the user's Claude Code skills folder so they work in
//! every folder, not only in this repository. Each skill stays its own, so Claude Code loads
//! only the one a request needs. A folder aftercast wrote carries a `.aftercast` mark; one
//! without it is someone else's and is left alone unless forced.

use std::path::PathBuf;

use crate::cli::SkillsAction;
use crate::error::{AppError, Result};

pub const EDIT: &str = include_str!("../../../.claude/skills/aftercast-edit/SKILL.md");
pub const CLIPS: &str = include_str!("../../../.claude/skills/aftercast-clips/SKILL.md");
pub const MOTION: &str = include_str!("../../../.claude/skills/aftercast-motion/SKILL.md");
pub const BOARD: &str = include_str!("../../../.claude/skills/aftercast-board/SKILL.md");
pub const MOTION_REFERENCES: [(&str, &str); 4] = [
    (
        "style.md",
        include_str!("../../../.claude/skills/aftercast-motion/references/style.md"),
    ),
    (
        "sound.md",
        include_str!("../../../.claude/skills/aftercast-motion/references/sound.md"),
    ),
    (
        "pitfalls.md",
        include_str!("../../../.claude/skills/aftercast-motion/references/pitfalls.md"),
    ),
    (
        "footage.md",
        include_str!("../../../.claude/skills/aftercast-motion/references/footage.md"),
    ),
];

/// Every skill: its folder name and its files.
fn all() -> Vec<(&'static str, Vec<(String, &'static str)>)> {
    let mut motion = vec![("SKILL.md".to_owned(), MOTION)];
    motion.extend(
        MOTION_REFERENCES
            .iter()
            .map(|(n, t)| (format!("references/{n}"), *t)),
    );
    vec![
        ("aftercast-edit", vec![("SKILL.md".into(), EDIT)]),
        ("aftercast-clips", vec![("SKILL.md".into(), CLIPS)]),
        ("aftercast-motion", motion),
        ("aftercast-board", vec![("SKILL.md".into(), BOARD)]),
    ]
}

const MARK: &str = ".aftercast";

/// Claude Code's skills folder for this user: `$CLAUDE_CONFIG_DIR/skills`, or `~/.claude/skills`.
fn folder() -> Result<PathBuf> {
    if let Some(dir) = std::env::var_os("CLAUDE_CONFIG_DIR") {
        return Ok(PathBuf::from(dir).join("skills"));
    }
    std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(|h| PathBuf::from(h).join(".claude/skills"))
        .ok_or_else(|| AppError::Usage("no home folder: set CLAUDE_CONFIG_DIR".into()))
}

pub fn run(action: SkillsAction) -> Result<u8> {
    match action {
        SkillsAction::Install { force } => install(force)?,
        SkillsAction::List => {
            let dir = folder()?;
            for (name, files) in all() {
                let at = dir.join(name);
                let state = if !at.join(MARK).exists() {
                    if at.exists() {
                        "someone else's"
                    } else {
                        "not installed"
                    }
                } else if same(&at, &files) {
                    "installed"
                } else {
                    "out of date: aftercast skills install"
                };
                println!("{name:18} {state}");
            }
        }
    }
    Ok(0)
}

fn same(at: &std::path::Path, files: &[(String, &str)]) -> bool {
    files
        .iter()
        .all(|(rel, text)| std::fs::read_to_string(at.join(rel)).is_ok_and(|t| t == *text))
}

pub fn install(force: bool) -> Result<()> {
    let dir = folder()?;
    for (name, files) in all() {
        let at = dir.join(name);
        if at.exists() && !at.join(MARK).exists() && !force {
            println!(
                "{name:18} left alone: {} is not aftercast's (--force replaces it)",
                at.display()
            );
            continue;
        }
        write(&at, &files)?;
        println!("{name:18} {}", at.display());
    }
    println!("Claude Code finds them in every folder from its next start.");
    Ok(())
}

fn write(at: &std::path::Path, files: &[(String, &str)]) -> Result<()> {
    for (rel, text) in files {
        let path = at.join(rel);
        std::fs::create_dir_all(path.parent().expect("has a parent"))?;
        std::fs::write(path, text)?;
    }
    std::fs::write(
        at.join(MARK),
        concat!("written by aftercast ", env!("CARGO_PKG_VERSION"), "\n"),
    )?;
    Ok(())
}

/// After aftercast is updated: installed skills are brought up to date, quietly. Only
/// aftercast's own, and only those already installed.
pub fn refresh() {
    let Ok(dir) = folder() else { return };
    for (name, files) in all() {
        let at = dir.join(name);
        if at.join(MARK).exists() && !same(&at, &files) {
            let _ = write(&at, &files);
        }
    }
}
