//! The version history of the edit: a folder of [`EDIT_FILES`] per change, under the
//! project's `.history`, to be seen and gone back to. A file no change touched is a hard
//! link to the one before, so it is held once.

use super::{Api, App, EDIT_FILES, Snap, refuse, restore, snap};
use ac_render::edit;
use axum::extract::State;
use axum::routing::get;
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

const FOLDER: &str = ".history";
/// The file of a version that says what the change was to.
const WHAT: &str = "what";
/// What each of [`EDIT_FILES`] is called in a list.
const NAMES: [&str; 7] = [
    "Cuts",
    "Marks",
    "Words",
    "Spelling",
    "Videos",
    "Timeline",
    "Storyboard",
];
/// Changes to the same thing within this are one version: a drag saves many times.
const TOGETHER_MS: u64 = 60_000;
const MOST: usize = 200;

pub(super) fn routes() -> Router<Arc<App>> {
    Router::new().route("/api/versions", get(list).post(back))
}

/// The versions, oldest first: when each was kept, in milliseconds, and its folder.
fn kept(dir: &Path) -> Vec<(u64, PathBuf)> {
    let mut all: Vec<_> = fs::read_dir(dir.join(FOLDER))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| Some((e.file_name().to_str()?.parse().ok()?, e.path())))
        .collect();
    all.sort();
    all
}

fn name(file: &str) -> &str {
    file.rsplit('/').next().unwrap_or(file)
}

fn read(version: &Path) -> Snap {
    EDIT_FILES.map(|f| fs::read(version.join(name(f))).ok().map(Arc::new))
}

fn what(from: &Snap, to: &Snap) -> String {
    let changed: Vec<_> = (0..NAMES.len())
        .filter(|&i| from[i] != to[i])
        .map(|i| NAMES[i])
        .collect();
    changed.join(", ")
}

fn add(dir: &Path, at: u64, label: &str, files: &Snap) -> std::io::Result<()> {
    let last = kept(dir).pop();
    let version = dir.join(FOLDER).join(at.to_string());
    fs::create_dir_all(&version)?;
    for (file, bytes) in EDIT_FILES.iter().zip(files) {
        let Some(bytes) = bytes else { continue };
        let to = version.join(name(file));
        let held = last.as_ref().map(|(_, l)| l.join(name(file)));
        let linked = held.is_some_and(|h| {
            fs::read(&h).is_ok_and(|b| b == **bytes) && fs::hard_link(&h, &to).is_ok()
        });
        if !linked {
            fs::write(&to, bytes.as_slice())?;
        }
    }
    fs::write(version.join(WHAT), label)
}

/// Keeps the edit as a change left it. What the history does not have yet, from before the
/// first change or made outside the editor, is kept first.
pub(super) fn keep(dir: &Path, before: &Snap, now: &Snap) -> std::io::Result<()> {
    let at = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64);
    let label = what(before, now);
    let mut all = kept(dir);
    match all.last() {
        None => add(dir, at.saturating_sub(1), "As it was", before)?,
        Some((t, last)) => {
            let told = fs::read_to_string(last.join(WHAT)).unwrap_or_default();
            if read(last) != *before {
                add(
                    dir,
                    at.saturating_sub(1),
                    "Changed outside the editor",
                    before,
                )?;
            } else if told == label
                && at.saturating_sub(*t) < TOGETHER_MS
                // Going back to a state the history has is not one more step of a drag.
                && !all.iter().any(|(_, v)| read(v) == *now)
            {
                fs::remove_dir_all(last)?;
            }
        }
    }
    add(dir, at, &label, now)?;
    all = kept(dir);
    for (_, old) in all.iter().take(all.len().saturating_sub(MOST)) {
        fs::remove_dir_all(old)?;
    }
    Ok(())
}

async fn list(State(app): State<Arc<App>>) -> Api {
    let dir = app.dir().map_err(refuse)?;
    let now = snap(&dir);
    let versions: Vec<Value> = kept(&dir)
        .into_iter()
        .rev()
        .map(|(at, v)| {
            json!({
                "at": at,
                "what": fs::read_to_string(v.join(WHAT)).unwrap_or_default(),
                "now": read(&v) == now,
            })
        })
        .collect();
    Ok(Json(json!({ "versions": versions })))
}

#[derive(Deserialize)]
struct Back {
    at: u64,
}

/// The edit as a version had it. A change like any other: undone, and in the history.
async fn back(State(app): State<Arc<App>>, Json(req): Json<Back>) -> Api {
    app.lines_free()?;
    let dir = app.edit_dir()?;
    let (_, version) = kept(&dir)
        .into_iter()
        .find(|(at, _)| *at == req.at)
        .ok_or_else(|| refuse("That version is no longer kept"))?;
    restore(&dir, &read(&version)).map_err(refuse)?;
    edit::transcript(&mut app.ctx().map_err(refuse)?).map_err(refuse)?;
    super::project(State(app)).await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with(timeline: &str) -> Snap {
        let mut s: Snap = Default::default();
        s[5] = Some(Arc::new(timeline.into()));
        s
    }

    #[test]
    fn changes_close_together_are_one_version() {
        let dir = std::env::temp_dir().join(format!("aftercast-versions-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        keep(&dir, &with("a"), &with("b")).unwrap();
        keep(&dir, &with("b"), &with("c")).unwrap();
        let all = kept(&dir);
        assert_eq!(all.len(), 2); // as it was, and the two changes as one
        assert_eq!(read(&all[0].1), with("a"));
        assert_eq!(read(&all[1].1), with("c"));
        // Gone back: what was left stays in the history.
        keep(&dir, &with("c"), &with("a")).unwrap();
        assert_eq!(kept(&dir).len(), 3);
        // Something else wrote the file meanwhile: that state is not lost.
        keep(&dir, &with("x"), &with("y")).unwrap();
        assert!(kept(&dir).iter().any(|(_, v)| read(v) == with("x")));
        fs::remove_dir_all(&dir).unwrap();
    }
}
