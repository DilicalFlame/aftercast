//! Undo: the files of an edit as they were, step by step.

use super::*;

/// The files the edit lives in: cuts and pause rules, marks, the lines, the spelling
/// findings. The transcript files are written from the lines, so they follow.
pub(super) const EDIT_FILES: [&str; 7] = [
    ".trash/cuts.json",
    MARKS,
    "derived/chunks.json",
    "derived/spelling.json",
    VIDEOS,
    ac_render::seq::FILE,
    crate::board_cmd::BOARD,
];

/// Steps kept to go back through.
pub(super) const HISTORY_STEPS: usize = 100;

/// [`EDIT_FILES`] as they stand; none: no such file.
pub(super) type Snap = [Option<Arc<Vec<u8>>>; 7];

/// The open project's edit as it was before each change, for Ctrl Z, and as it was before
/// each step back, for Ctrl Shift Z.
// ponytail: whole files a step, in memory, gone when the editor stops or another project
// opens; a journal in .trash if undo should outlive that.
#[derive(Default)]
pub(super) struct History {
    pub(super) dir: PathBuf,
    pub(super) undo: Vec<Snap>,
    pub(super) redo: Vec<Snap>,
}

pub(super) fn snap(dir: &Path) -> Snap {
    EDIT_FILES.map(|f| fs::read(dir.join(f)).ok().map(Arc::new))
}

pub(super) fn restore(dir: &Path, snap: &Snap) -> std::io::Result<()> {
    for (file, bytes) in EDIT_FILES.iter().zip(snap) {
        let path = dir.join(file);
        match bytes {
            Some(bytes) => fs::write(&path, bytes.as_slice())?,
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
    app.lines_free()?;
    let dir = app.edit_dir()?;
    let step = {
        let mut h = app.history(&dir);
        let History { undo, redo, .. } = &mut *h;
        let (from, to) = if req.redo { (redo, undo) } else { (undo, redo) };
        let Some(step) = from.pop() else {
            let what = if req.redo { "redo" } else { "undo" };
            return Err(refuse(format!("Nothing to {what}")));
        };
        to.push(snap(&dir));
        step
    };
    restore(&dir, &step).map_err(refuse)?;
    edit::transcript(&mut app.ctx().map_err(refuse)?).map_err(refuse)?;
    project(State(app)).await
}
