//! Undo: the files of an edit as they were, step by step.

use std::collections::BTreeMap;

use super::*;
use ac_render::languages;
use ac_render::seq::films;

/// The files the edit lives in: cuts and pause rules, marks, the lines, the spelling
/// findings. The transcript files are written from the lines, so they follow.
pub(super) const EDIT_FILES: [&str; 10] = [
    ".trash/cuts.json",
    MARKS,
    "derived/chunks.json",
    "derived/spelling.json",
    VIDEOS,
    ac_render::seq::FILE,
    crate::board_cmd::BOARD,
    TIMELINES,
    README,
    LANGUAGES,
];

/// The description, as it is written for YouTube.
const README: &str = "README.md";

/// Not a file but a folder: the timelines videos have of their own, kept as one file that holds
/// them all by name.
const TIMELINES: &str = "ai/timelines";

/// The same of the words in other languages.
const LANGUAGES: &str = "derived/lang";

/// The names of what a folder of [`EDIT_FILES`] holds.
fn held(dir: &Path, folder: &str) -> Vec<String> {
    match folder {
        LANGUAGES => languages::codes(dir),
        _ => films::ids(dir),
    }
}

/// The file one of them is.
fn held_at(dir: &Path, folder: &str, id: &str) -> PathBuf {
    match folder {
        LANGUAGES => languages::place(dir, id),
        _ => films::place(dir, id),
    }
}

/// Steps kept to go back through.
pub(super) const HISTORY_STEPS: usize = 100;

/// [`EDIT_FILES`] as they stand; none: no such file.
pub(super) type Snap = [Option<Arc<Vec<u8>>>; 10];

/// Who made a change.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub(super) enum Who {
    You,
    Claude,
    /// A command in a terminal, or another program: it was not done here.
    Command,
}

/// A change as the list of steps shows it.
#[derive(Debug, Clone, Serialize)]
pub(super) struct About {
    pub(super) name: String,
    pub(super) who: Who,
    /// When, in milliseconds.
    pub(super) at: u64,
}

impl About {
    pub(super) fn new(name: String, who: Who) -> Self {
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
        Self {
            name,
            who,
            at: now.map_or(0, |d| d.as_millis() as u64),
        }
    }
}

/// A change, and the edit on the other side of it: before it in `undo`, after it in `redo`.
pub(super) struct Turned {
    pub(super) snap: Snap,
    pub(super) about: About,
}

/// The open project's edit as it was before each change, for Ctrl Z, and as it was before
/// each step back, for Ctrl Shift Z.
// ponytail: whole files a step, in memory, gone when the editor stops or another project
// opens; a journal in .trash if undo should outlive that.
#[derive(Default)]
pub(super) struct History {
    pub(super) dir: PathBuf,
    pub(super) undo: Vec<Turned>,
    pub(super) redo: Vec<Turned>,
    /// The edit as the last change here left it: what differs from it was done elsewhere.
    pub(super) last: Option<Snap>,
}

impl History {
    /// What a command or another program did since the last change here becomes a step too.
    pub(super) fn notice(&mut self, now: &Snap) {
        if let Some(last) = self.last.replace(now.clone())
            && last != *now
        {
            let about = About::new(told(&last, now), Who::Command);
            self.undo.push(Turned { snap: last, about });
            self.redo.clear();
        }
    }

    /// One step back, or forward again, from the edit as it stands; none when there is none.
    fn step(&mut self, redo: bool, now: Snap) -> Option<Snap> {
        let (from, to) = match redo {
            true => (&mut self.redo, &mut self.undo),
            false => (&mut self.undo, &mut self.redo),
        };
        let Turned { snap, about } = from.pop()?;
        to.push(Turned { snap: now, about });
        Some(snap)
    }
}

/// What changed between two states of the edit, in plain words: for what nobody named.
pub(super) fn told(from: &Snap, to: &Snap) -> String {
    let cuts = |s: &Snap| -> Option<edit::Cuts> {
        s[0].as_ref().and_then(|b| serde_json::from_slice(b).ok())
    };
    // The one of the videos' timelines that changed, its cuts as it was and as it is.
    let films = |s: &Snap| -> BTreeMap<String, ac_render::seq::Sequence> {
        let all = s[7].as_ref().and_then(|b| serde_json::from_slice(b).ok());
        let all: BTreeMap<String, String> = all.unwrap_or_default();
        let read = |(k, t): (String, String)| Some((k, serde_json::from_str(&t).ok()?));
        all.into_iter().filter_map(read).collect()
    };
    let mut parts: Vec<String> = Vec::new();
    for i in (0..from.len()).filter(|&i| from[i] != to[i]) {
        let (a, b) = match i {
            0 => (cuts(from).unwrap_or_default(), cuts(to).unwrap_or_default()),
            7 => {
                let (mut a, b) = (films(from), films(to));
                let other = b.into_iter().find(|(k, s)| a.get(k) != Some(s));
                match other.map(|(k, s)| (a.remove(&k).and_then(|s| s.cut), s.cut)) {
                    Some((Some(a), Some(b))) if a != b => (a, b),
                    _ => {
                        parts.push("Changed a short's timeline".into());
                        continue;
                    }
                }
            }
            _ => {
                parts.push(
                    [
                        "",
                        "Changed the marks",
                        "Changed the words",
                        "Went over the spelling",
                        "Changed the shorts",
                        "Changed the timeline",
                        "Changed the storyboard",
                        "",
                        "Wrote the description",
                        "Changed the other languages",
                    ][i]
                        .into(),
                );
                continue;
            }
        };
        let new: Vec<_> = b
            .ops
            .iter()
            .filter(|o| !a.ops.iter().any(|p| p.id == o.id))
            .collect();
        parts.push(match &new[..] {
            [] if b.ops.len() < a.ops.len() => "Took a cut back".into(),
            [] if a.loudness != b.loudness => "Changed how loud it is".into(),
            [] => "Changed the pauses".into(),
            [one] => {
                let what = match (one.restore, one.mute) {
                    (true, _) => "Put back",
                    (_, true) => "Silenced",
                    _ => "Cut",
                };
                format!("{what} {:.1} s", one.len())
            }
            all => format!("Made {} cuts", all.len()),
        });
    }
    parts.join(", ")
}

pub(super) fn snap(dir: &Path) -> Snap {
    EDIT_FILES.map(|f| match f {
        TIMELINES | LANGUAGES => {
            let text = |id: &String| fs::read_to_string(held_at(dir, f, id)).ok();
            let all = held(dir, f).into_iter();
            let all: BTreeMap<String, String> = all
                .filter_map(|id| Some((id.clone(), text(&id)?)))
                .collect();
            let held = serde_json::to_vec(&all).ok();
            held.filter(|_| !all.is_empty()).map(Arc::new)
        }
        _ => fs::read(dir.join(f)).ok().map(Arc::new),
    })
}

pub(super) fn restore(dir: &Path, snap: &Snap) -> std::io::Result<()> {
    for (file, bytes) in EDIT_FILES.iter().zip(snap) {
        if [TIMELINES, LANGUAGES].contains(file) {
            let all: BTreeMap<String, String> = match bytes {
                Some(b) => serde_json::from_slice(b)?,
                None => BTreeMap::new(),
            };
            for id in held(dir, file).iter().filter(|id| !all.contains_key(*id)) {
                fs::remove_file(held_at(dir, file, id))?;
            }
            for (id, text) in &all {
                let to = held_at(dir, file, id);
                if fs::read_to_string(&to).ok().as_ref() != Some(text) {
                    fs::create_dir_all(to.parent().expect("has a parent"))?;
                    fs::write(to, text)?;
                }
            }
            continue;
        }
        let path = dir.join(file);
        match bytes {
            Some(bytes) => fs::write(&path, bytes.as_slice())?,
            // A version from before descriptions were kept says nothing of one.
            None if *file == README => {}
            None if path.exists() => fs::remove_file(&path)?,
            None => {}
        }
    }
    Ok(())
}

#[derive(Deserialize)]
pub(super) struct HistoryReq {
    /// Forward again, to before the last step back.
    #[serde(default)]
    pub(super) redo: bool,
}

/// One step back through the edit (Ctrl Z), or forward again (Ctrl Shift Z): cuts, pause
/// rules, loudness, marks, lines split or heard again, words corrected, put back or
/// skipped, a turn of the assistant. The transcript files follow the lines.
pub(super) async fn history(State(app): State<Arc<App>>, Json(req): Json<HistoryReq>) -> Api {
    let what = if req.redo { "redo" } else { "undo" };
    walk(&app, |h| {
        let n = h.undo.len();
        let to = if req.redo {
            Some(n + 1)
        } else {
            n.checked_sub(1)
        };
        to.filter(|t| *t <= n + h.redo.len())
            .ok_or_else(|| format!("Nothing to {what}"))
    })?;
    project(State(app)).await
}

/// The steps in the order they were done, and how many of them stand.
pub(super) async fn steps(State(app): State<Arc<App>>) -> Api {
    let dir = app.dir().map_err(refuse)?;
    let quiet = app.idle().is_ok();
    let mut h = app.history(&dir);
    if quiet {
        h.notice(&snap(&dir));
    }
    let all: Vec<&About> = (h.undo.iter().chain(h.redo.iter().rev()))
        .map(|t| &t.about)
        .collect();
    Ok(Json(json!({ "steps": all, "at": h.undo.len() })))
}

#[derive(Deserialize)]
pub(super) struct ToReq {
    /// How many of the steps stand after it.
    pub(super) at: usize,
}

/// To right after one of the steps, or to before them all.
pub(super) async fn history_to(State(app): State<Arc<App>>, Json(req): Json<ToReq>) -> Api {
    walk(&app, |h| match req.at <= h.undo.len() + h.redo.len() {
        true => Ok(req.at),
        false => Err("That step is no longer there".into()),
    })?;
    project(State(app)).await
}

/// Goes step by step to the state after the `to`th step.
fn walk(
    app: &App,
    to: impl Fn(&History) -> std::result::Result<usize, String>,
) -> std::result::Result<(), (StatusCode, String)> {
    app.lines_free()?;
    let dir = app.edit_dir()?;
    let last = {
        let mut h = app.history(&dir);
        let mut at = snap(&dir);
        h.notice(&at);
        let to = to(&h).map_err(refuse)?;
        let start = h.undo.len();
        while h.undo.len() != to {
            let redo = h.undo.len() < to;
            at = h.step(redo, at).expect("as many steps as were counted");
        }
        (to != start).then_some(at)
    };
    if let Some(last) = last {
        restore(&dir, &last).map_err(refuse)?;
        app.settle();
        edit::transcript(&mut app.ctx().map_err(refuse)?).map_err(refuse)?;
    }
    Ok(())
}
