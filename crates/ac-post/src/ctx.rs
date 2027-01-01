//! What every stage needs: the session, its events and recordings, the master timeline,
//! paths, tool versions and a progress bar.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use ac_core::Home;
use ac_core::config::{Config, SeriesPost};
use ac_core::event::{Event, EventKind, read_events};
use ac_core::recordings::Recordings;
use ac_core::session::Session;
use ac_core::time::{Recording, Timestamp, rec_t};
use indicatif::{ProgressBar, ProgressStyle};
use serde::{Deserialize, Serialize};

use crate::{Result, Stage};

/// `media/master.json`: the editing master and how the recordings map onto it.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Master {
    /// Absolute path, or relative to the session folder.
    pub path: String,
    pub duration_s: f64,
    pub fps: f64,
    pub width: u32,
    pub height: u32,
    pub files: Vec<MasterFile>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MasterFile {
    pub path: String,
    /// Where this file starts on the master timeline.
    pub offset_s: f64,
    pub duration_s: f64,
    /// `stop - start - pauses` from the recording anchors.
    pub expected_s: Option<f64>,
}

/// Hears the label and the progress of the running stage or task.
pub type Progress = Box<dyn Fn(&str, f64) + Send>;

pub struct Ctx {
    pub home: Home,
    pub config: Config,
    pub session: Session,
    pub dir: PathBuf,
    /// Which timeline is worked on: the folder is the project's own, a file in it that of one
    /// video (`seq::films` of ac-render).
    pub place: PathBuf,
    pub events: Vec<Event>,
    pub recordings: Vec<Recording>,
    /// `--language` for this run.
    pub language_override: Option<String>,
    /// Show progress bars (off in tests).
    pub progress: bool,
    /// Told the label and the 0..1 progress of the running stage or task (the editor's bars).
    pub on_progress: Option<Progress>,
    /// Extra environment for the tools a stage runs (keys of an online transcriber).
    pub env: Vec<(String, String)>,
    /// Set to true from another thread to stop the run: the running tool is ended and no
    /// stage starts. What finished stays finished.
    pub stop: Option<std::sync::Arc<std::sync::atomic::AtomicBool>>,
    label: String,
    /// The part of the job's one progress bar the running task fills.
    share: (f64, f64),
    /// Warnings for the user at the end of the run.
    pub notes: Vec<String>,
    bar: Option<ProgressBar>,
    stage: Option<Stage>,
    /// Log of a task outside the pipeline (see [`Ctx::begin_task`]).
    task_log: Option<PathBuf>,
    tool_versions: BTreeMap<String, String>,
}

impl Ctx {
    pub fn open(home: Home, mut config: Config, dir: &Path) -> Result<Self> {
        let session = Session::open(dir).map_err(|e| e.to_string())?;
        SeriesPost::of(&home, &config, &session.meta.series)
            .map_err(|e| e.to_string())?
            .1
            .apply(&mut config.post);
        let events = read_events(&session.events_file()).map_err(|e| e.to_string())?;
        let mut recordings = Recordings::load(&session.recordings_file())
            .map_err(|e| e.to_string())?
            .files;
        recordings.sort_by_key(|r| r.start);
        Ok(Self {
            home,
            config,
            dir: dir.to_path_buf(),
            place: dir.to_path_buf(),
            session,
            events,
            recordings,
            language_override: None,
            progress: true,
            on_progress: None,
            env: Vec::new(),
            stop: None,
            label: String::new(),
            share: (0.0, 1.0),
            notes: Vec::new(),
            bar: None,
            stage: None,
            task_log: None,
            tool_versions: BTreeMap::new(),
        })
    }

    /// Whether the run was asked to stop (see [`Ctx::stop`]).
    pub fn stopping(&self) -> bool {
        self.stop
            .as_ref()
            .is_some_and(|s| s.load(std::sync::atomic::Ordering::Relaxed))
    }

    pub fn derived(&self, rel: &str) -> PathBuf {
        self.dir.join("derived").join(rel)
    }

    /// What is made of the timeline worked on: of the project's in `derived`, of one video's in a
    /// folder of its own there.
    pub fn made(&self, rel: &str) -> PathBuf {
        match self.film() {
            Some(id) => self.derived("timelines").join(id).join(rel),
            None => self.derived(rel),
        }
    }

    /// The video whose own timeline is worked on.
    pub fn film(&self) -> Option<&str> {
        (self.place != self.dir).then(|| self.place.file_stem()?.to_str())?
    }

    /// Does `work` on the timeline at `place`.
    pub fn at<T>(&mut self, place: PathBuf, work: impl FnOnce(&mut Self) -> T) -> T {
        let was = std::mem::replace(&mut self.place, place);
        let done = work(self);
        self.place = was;
        done
    }

    /// What `picture.json` says of the picture made of the timeline: the video's own, else the
    /// project's.
    fn laid(&self) -> Option<serde_json::Value> {
        [
            self.made("seq/picture.json"),
            self.derived("seq/picture.json"),
        ]
        .iter()
        .find_map(|p| serde_json::from_str(&fs::read_to_string(p).ok()?).ok())
    }

    pub fn media(&self, rel: &str) -> PathBuf {
        self.dir.join("media").join(rel)
    }

    /// The 16 kHz audio to listen to: the voice alone (stage `clean`) when it is on, else
    /// the recording's mix.
    pub fn speech(&self) -> PathBuf {
        let vocals = self.media("vocals16k.wav");
        if self.config.post.clean && vocals.exists() {
            vocals
        } else {
            self.media("audio16k.wav")
        }
    }

    /// `--language`, else the session's own (a project's), else `post.language`.
    pub fn language(&self) -> &str {
        self.language_override
            .as_deref()
            .or(self.session.meta.language.as_deref())
            .unwrap_or(&self.config.post.language)
    }

    /// The session's own Whisper model (a project's), else `post.whisper_model`.
    pub fn whisper_model(&self) -> &str {
        self.session
            .meta
            .whisper_model
            .as_deref()
            .unwrap_or(&self.config.post.whisper_model)
    }

    /// The ingested master; fails before `ingest` ran.
    pub fn master(&self) -> Result<Master> {
        let path = self.media("master.json");
        let text = fs::read_to_string(&path)
            .map_err(|e| format!("{}: {e} (run the ingest stage first)", path.display()))?;
        serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))
    }

    /// The master video file.
    pub fn master_video(&self) -> Result<PathBuf> {
        let m = self.master()?;
        Ok(self.dir.join(m.path))
    }

    /// The picture the videos are cut from: the recording's own, or for a recording of
    /// sound alone the one its timeline made, laid back on the recording's time
    /// (`derived/seq/picture.json`, written by the timeline's full export).
    pub fn shown(&self) -> Result<Master> {
        let mut m = self.master()?;
        if m.width == 0
            && let Some(p) = self.laid()
            && let Some(path) = p["path"].as_str()
            && self.dir.join(path).is_file()
        {
            m.path = path.to_owned();
            m.width = p["width"].as_u64().unwrap_or(0) as u32;
            m.height = p["height"].as_u64().unwrap_or(0) as u32;
            m.fps = p["fps"].as_f64().unwrap_or(m.fps);
        }
        Ok(m)
    }

    /// Whether [`Ctx::shown`] is the small picture made from a preview, to watch and plan
    /// with only: videos are exported from the full one.
    pub fn shown_draft(&self) -> bool {
        self.laid().is_some_and(|p| p["draft"] == true)
    }

    /// The file of [`Ctx::shown`].
    pub fn shown_video(&self) -> Result<PathBuf> {
        Ok(self.dir.join(self.shown()?.path))
    }

    /// Wall time to master seconds; `None` outside every recording.
    pub fn rec(&self, t: Timestamp) -> Option<f64> {
        rec_t(&self.recordings, t)
    }

    /// Like [`Ctx::rec`], but times before the first recording map to 0 and after the last
    /// to the end, so ranges that start or end off the recording are clamped.
    pub fn rec_clamped(&self, t: Timestamp, duration: f64) -> f64 {
        if let Some(s) = self.rec(t) {
            return s.min(duration);
        }
        match self.recordings.first() {
            Some(first) if t < first.start => 0.0,
            _ => {
                // Between two files: the end of the earlier one.
                let mut best = 0.0;
                for r in &self.recordings {
                    if let Some(stop) = r.stop
                        && stop <= t
                        && let Some(s) = self.rec(stop)
                    {
                        best = s;
                    }
                }
                if self
                    .recordings
                    .last()
                    .is_some_and(|r| r.stop.is_some_and(|s| t > s))
                {
                    duration
                } else {
                    best
                }
            }
        }
    }

    /// Master ranges between start and end events, e.g. privacy or BRB. An open range at the
    /// end runs to the end of the master.
    pub fn ranges(
        &self,
        duration: f64,
        is_start: impl Fn(&EventKind) -> bool,
        is_end: impl Fn(&EventKind) -> bool,
    ) -> Vec<(f64, f64)> {
        let mut out = Vec::new();
        let mut open: Option<f64> = None;
        for e in &self.events {
            if is_start(&e.kind) && open.is_none() {
                open = Some(self.rec_clamped(e.t, duration));
            } else if is_end(&e.kind)
                && let Some(start) = open.take()
            {
                let end = self.rec_clamped(e.t, duration);
                if end > start {
                    out.push((start, end));
                }
            }
        }
        if let Some(start) = open
            && duration > start
        {
            out.push((start, duration));
        }
        out
    }

    /// Privacy ranges on the master: nothing from them may appear in outputs.
    pub fn privacy(&self, duration: f64) -> Vec<(f64, f64)> {
        self.ranges(
            duration,
            |k| matches!(k, EventKind::PrivacyStart { .. }),
            |k| matches!(k, EventKind::PrivacyEnd {}),
        )
    }

    pub fn brb(&self, duration: f64) -> Vec<(f64, f64)> {
        self.ranges(
            duration,
            |k| matches!(k, EventKind::BrbStart { .. }),
            |k| matches!(k, EventKind::BrbEnd {}),
        )
    }

    pub(crate) fn begin(&mut self, stage: Stage) {
        self.stage = Some(stage);
        self.start_bar(stage.name());
    }

    /// Progress bar and tool log for work outside the pipeline, such as rendering one item.
    pub fn begin_task(&mut self, label: &str, log: PathBuf) {
        self.task_log = Some(log);
        self.start_bar(label);
    }

    /// Does `work` as the part `from` to `to` of what is under way: the progress of its tasks
    /// fills only that much of what `on_progress` is told, so a job of several tasks moves
    /// through one bar. A part may have parts.
    pub fn part<T>(&mut self, from: f64, to: f64, work: impl FnOnce(&mut Self) -> T) -> T {
        let whole = self.share;
        let at = |f: f64| whole.0 + (whole.1 - whole.0) * f;
        self.share = (at(from), at(to));
        let done = work(self);
        self.share = whole;
        done
    }

    fn tell(&self, label: &str, fraction: f64) {
        if let Some(tell) = &self.on_progress {
            let (a, b) = self.share;
            tell(label, a + (b - a) * fraction.clamp(0.0, 1.0));
        }
    }

    fn start_bar(&mut self, label: &str) {
        self.label = label.to_owned();
        self.tell(label, 0.0);
        if self.progress {
            let bar = ProgressBar::new(1000);
            bar.set_style(
                ProgressStyle::with_template("{prefix:>10} [{bar:30}] {percent:>3}% {msg}")
                    .expect("valid template")
                    .progress_chars("=> "),
            );
            bar.set_prefix(label.to_owned());
            bar.enable_steady_tick(Duration::from_millis(200));
            self.bar = Some(bar);
        }
    }

    /// Ends a pipeline stage or a task.
    pub fn end(&mut self) {
        if let Some(bar) = self.bar.take() {
            bar.finish();
        }
        self.stage = None;
        self.task_log = None;
    }

    /// Progress of the running stage, 0.0 to 1.0.
    pub fn set_progress(&self, fraction: f64) {
        self.tell(&self.label, fraction);
        if let Some(bar) = &self.bar {
            bar.set_position((fraction.clamp(0.0, 1.0) * 1000.0) as u64);
        }
    }

    pub fn set_message(&self, msg: impl Into<String>) {
        if let Some(bar) = &self.bar {
            bar.set_message(msg.into());
        }
    }

    /// Log file of the running stage.
    pub fn log_file(&self) -> PathBuf {
        if let Some(log) = &self.task_log {
            return log.clone();
        }
        let name = self.stage.map_or("post", |s| s.name());
        self.derived(&format!("logs/{name}.log"))
    }

    pub fn has_tool(&self, tool: &str) -> bool {
        self.tool_versions.contains_key(tool)
    }

    pub fn note_tool(&mut self, tool: &str, version: String) {
        self.tool_versions.insert(tool.into(), version);
    }

    pub(crate) fn take_tool_versions(&mut self) -> BTreeMap<String, String> {
        std::mem::take(&mut self.tool_versions)
    }
}

/// Writes JSON with a trailing newline.
/// Written beside it and moved over it: another program reading it (the editor, the
/// assistant's commands, an export) never finds half a file.
/// As [`write_json`] writes it.
pub fn json_text(value: &impl Serialize) -> Result<String> {
    let text = serde_json::to_string_pretty(value).map_err(|e| e.to_string())?;
    Ok(text + "\n")
}

pub fn write_json(path: &Path, value: &impl Serialize) -> Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    let text = json_text(value)?;
    let part = path.with_added_extension(format!("{}.part", std::process::id()));
    if fs::write(&part, &text).is_ok() && fs::rename(&part, path).is_ok() {
        return Ok(());
    }
    // Something holds the file open and will not have it replaced: written in its place.
    let _ = fs::remove_file(&part);
    fs::write(path, text).map_err(|e| format!("{}: {e}", path.display()))
}

pub fn read_json<T: for<'de> Deserialize<'de>>(path: &Path) -> Result<T> {
    let text = fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))
}

/// Whether `t` lies inside any of `ranges`.
pub fn inside(ranges: &[(f64, f64)], t: f64) -> bool {
    ranges.iter().any(|(a, b)| t >= *a && t < *b)
}

/// Overlap length of `[a, b)` with `ranges`.
pub fn overlap(ranges: &[(f64, f64)], a: f64, b: f64) -> f64 {
    ranges
        .iter()
        .map(|(s, e)| (e.min(b) - s.max(a)).max(0.0))
        .sum()
}

#[cfg(test)]
mod tests {
    use super::*;
    use ac_core::session::NewSession;
    use std::sync::{Arc, Mutex};

    #[test]
    fn the_parts_of_a_job_fill_one_bar_in_turn() {
        let tmp = tempfile::tempdir().unwrap();
        let (home, config) = (Home::new(tmp.path()), Config::default());
        let now = "2026-12-27T10:00:00Z".parse().unwrap();
        std::fs::create_dir_all(tmp.path().join("templates")).unwrap();
        std::fs::create_dir_all(tmp.path().join("state")).unwrap();
        std::fs::write(tmp.path().join("templates/session-readme.md"), "").unwrap();
        let session = Session::create(&home, &config, NewSession::default(), now).unwrap();
        let mut ctx = Ctx::open(home, config, &session.dir).unwrap();
        ctx.progress = false;
        let told = Arc::new(Mutex::new(Vec::new()));
        let hears = Arc::clone(&told);
        ctx.on_progress = Some(Box::new(move |_, f| {
            hears.lock().unwrap().push((f * 1000.0).round() as u32);
        }));
        let task = |ctx: &mut Ctx| {
            ctx.begin_task("t", tmp.path().join("t.log"));
            ctx.set_progress(1.0);
            ctx.end();
        };
        ctx.part(0.0, 0.5, |ctx| {
            ctx.part(0.0, 0.2, task);
            ctx.part(0.2, 1.0, task);
        });
        ctx.part(0.5, 1.0, task);
        task(&mut ctx);
        assert_eq!(
            *told.lock().unwrap(),
            [0, 100, 100, 500, 500, 1000, 0, 1000]
        );
    }
}
