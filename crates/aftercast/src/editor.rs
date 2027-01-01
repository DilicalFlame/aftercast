//! What the desktop app's page asks of a project and of the shelf they stand on.
//!
//! The page is in `app/`; the app answers its requests from here (`Desk`), with no port open
//! for it. Nothing here keeps
//! state of its own: every answer is read from the project folder (`.trash/cuts.json`,
//! `derived/chunks.json`), so the page, `aftercast edit` and a model working through the
//! skill can take turns on the same edit. Cuts made here are not rendered until export:
//! the page plays the source and skips what the plan leaves out.
//!
//! Long work (the pipeline, the lines, a render, a turn of the assistant) is one job at a
//! time on its own thread; the page asks `/api/job` for its progress.
//!
//! The assistant is the owner's own Claude Code (`claude -p`), run in the project folder
//! with the aftercast-edit skill as its instructions and nothing but `aftercast` commands
//! and reading allowed. What it cuts are ordinary edits: shown at once, each one undoable.
//! Without Claude Code, a model at Groq can take its place (`agent`), with the same
//! instructions and limits.

use std::collections::{HashMap, VecDeque};
use std::fs;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use ac_core::config::{self, Config, SeriesPost, Transcriber};
use ac_core::home::Home;
use ac_core::recordings::Recordings;
use ac_core::session::{Session, Status};
use ac_post::{Ctx, tool};
use ac_render::{edit, spell};
use axum::body::Body;
use axum::extract::{DefaultBodyLimit, Query, Request, State};
use axum::http::{HeaderMap, Method, StatusCode, header};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use base64::Engine as _;
use http_body_util::BodyExt;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::io::AsyncWriteExt;
use tower::ServiceExt;

mod chat;
mod cuts;
mod files;
mod options;
mod prepare;
mod projects;
mod publish;
mod videos;

use chat::*;
use cuts::*;
use files::*;
use options::*;
use prepare::*;
use projects::*;
pub use publish::*;
pub(crate) use videos::*;

use crate::error::{AppError, Result};
use crate::{agent, project_cmd, secret, sessions_view};

mod assets;
mod elements;
mod motion;
mod prefs;
mod seq;
mod shelf;
mod start;
mod versions;

/// The Hindi typefaces the page offers, each under the SIL Open Font License (`fonts/*-OFL.txt`).
const FONTS: [(&str, &[u8]); 7] = [
    (
        "Mukta-Regular.woff2",
        include_bytes!("../fonts/Mukta-Regular.woff2"),
    ),
    (
        "Mukta-SemiBold.woff2",
        include_bytes!("../fonts/Mukta-SemiBold.woff2"),
    ),
    (
        "Hind-Regular.woff2",
        include_bytes!("../fonts/Hind-Regular.woff2"),
    ),
    (
        "Hind-SemiBold.woff2",
        include_bytes!("../fonts/Hind-SemiBold.woff2"),
    ),
    (
        "NotoSansDevanagari.woff2",
        include_bytes!("../fonts/NotoSansDevanagari.woff2"),
    ),
    (
        "AnekDevanagari.woff2",
        include_bytes!("../fonts/AnekDevanagari.woff2"),
    ),
    (
        "TiroDevanagariHindi-Regular.woff2",
        include_bytes!("../fonts/TiroDevanagariHindi-Regular.woff2"),
    ),
];
/// Waveform points a second.
const PEAKS_HZ: usize = 100;
/// Whisper models offered; Groq hosts the first two.
const MODELS: [&str; 5] = [
    "large-v3",
    "large-v3-turbo",
    "distil-large-v3",
    "medium",
    "small",
];
const GROQ_MODELS: usize = 2;
/// Chat models Groq hosts, offered for the steps that read the transcript, the largest first.
const TEXT_MODELS: [&str; 3] = [
    "openai/gpt-oss-120b",
    "qwen/qwen3.8-27b",
    "openai/gpt-oss-20b",
];
/// The models at Groq that can stand in for Claude Code (see `agent`). Tried 2026-12-09:
/// qwen3.8-27b could not form a tool call with these instructions.
const AGENT_MODELS: [&str; 2] = ["openai/gpt-oss-120b", "openai/gpt-oss-20b"];
/// Most bytes of a media file sent in answer to one range request.
const PART: u64 = 4 << 20;

struct App {
    home: Home,
    config_path: PathBuf,
    /// The open project's folder; none on the page that lists the projects.
    dir: Mutex<Option<PathBuf>>,
    job: Mutex<Job>,
    /// Asks the running job to stop.
    stop: Arc<AtomicBool>,
    /// The assistant's work, beside the job: it need not wait for an export, nor the other
    /// way round (see [`LINE_JOBS`]).
    asked: Mutex<Job>,
    /// Asks the assistant to stop.
    asked_stop: Arc<AtomicBool>,
    claude: Claude,
    /// The assistant's turn in progress.
    turn: Mutex<Option<Turn>>,
    history: Mutex<History>,
    /// The edit as it was before the assistant's turn in progress, or before the part of it
    /// since the owner's last change.
    turn_before: Mutex<Option<(PathBuf, Snap)>>,
    /// The video open in the page, by id: the edit shown and changed is that video's. None,
    /// or the full video: the edit of the whole recording.
    scope: Mutex<Option<String>>,
    /// The projects open in the desktop app, each with a state of its own (see [`Desk`]).
    open: Open,
}

/// Every open project's state, by the project's name.
type Open = Arc<Mutex<HashMap<String, Arc<App>>>>;

/// The files the edit lives in: cuts and pause rules, marks, the lines, the spelling
/// findings. The transcript files are written from the lines, so they follow.
const EDIT_FILES: [&str; 7] = [
    ".trash/cuts.json",
    MARKS,
    "derived/chunks.json",
    "derived/spelling.json",
    VIDEOS,
    ac_render::seq::FILE,
    crate::board_cmd::BOARD,
];
/// The videos cut from the recording (shorts, clips, topics): what `aftercast render` reads.
pub(crate) const VIDEOS: &str = "ai/suggestions.json";
/// Steps kept to go back through.
const HISTORY_STEPS: usize = 100;
/// Requests that change the edit at once: what stood before is a step to go back to.
const EDITS: [&str; 12] = [
    "/api/line",
    "/api/videos",
    "/api/cut",
    "/api/undo",
    "/api/mark",
    "/api/loudness",
    "/api/pauses",
    "/api/pause",
    "/api/spell",
    "/api/spell/check",
    "/api/lines/undo",
    "/api/versions",
];
/// Jobs that change it when they end.
const EDIT_JOBS: [&str; 2] = ["split", "hear"];
/// Jobs that write the lines or the timeline as they go: neither the assistant nor a step
/// back goes on beside them. Any other only reads the edit, as it was when it began.
const LINE_JOBS: [&str; 4] = ["prepare", "split", "hear", "fill"];

/// [`EDIT_FILES`] as they stand; none: no such file.
type Snap = [Option<Arc<Vec<u8>>>; 7];

/// The open project's edit as it was before each change, for Ctrl Z, and as it was before
/// each step back, for Ctrl Shift Z.
// ponytail: whole files a step, in memory, gone when the editor stops or another project
// opens; a journal in .trash if undo should outlive that.
#[derive(Default)]
struct History {
    dir: PathBuf,
    undo: Vec<Snap>,
    redo: Vec<Snap>,
}

fn snap(dir: &Path) -> Snap {
    EDIT_FILES.map(|f| fs::read(dir.join(f)).ok().map(Arc::new))
}

fn restore(dir: &Path, snap: &Snap) -> std::io::Result<()> {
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

/// The running job, or the last one.
#[derive(Debug, Clone, Default, Serialize)]
struct Job {
    id: u64,
    kind: String,
    running: bool,
    /// The stage or task at work, and how far it is (0 to 1).
    label: String,
    fraction: f64,
    /// Stages and tasks this job finished, in order.
    done: Vec<String>,
    error: Option<String>,
    /// It was stopped: what it had finished is kept.
    stopped: bool,
    /// The videos of an export, in the order they were asked for.
    batch: Vec<Entry>,
    /// The export has taken its last video: another one asked for now is a new job.
    #[serde(skip)]
    closed: bool,
}

#[derive(Debug, Clone, Serialize)]
struct Entry {
    id: String,
    /// `waiting`, `preparing`, `making`, `done`, `failed` or `stopped`.
    state: &'static str,
    fraction: f64,
    error: Option<String>,
}

impl Entry {
    fn new(id: &str) -> Self {
        Self {
            id: id.to_owned(),
            state: "waiting",
            fraction: 0.0,
            error: None,
        }
    }

    fn open(&self) -> bool {
        matches!(self.state, "waiting" | "preparing" | "making")
    }
}

type Api = std::result::Result<Json<Value>, (StatusCode, String)>;

/// Why the one job's place is taken, in words the page can show.
fn busy(kind: &str) -> &'static str {
    match kind {
        "prepare" => "Prepare is still running",
        "export" | "videos" => "An export is still running",
        "video" | "preview" => "The video is still being made",
        "fill" => "Pictures and sounds are still being found",
        "motion" => "An animation is still being made",
        "assets" => "The library is still being updated",
        "assistant" => "Claude is still working",
        "setup" => "The listening tools are still being downloaded",
        _ => "Another task is still running",
    }
}

fn refuse(e: impl ToString) -> (StatusCode, String) {
    (StatusCode::BAD_REQUEST, e.to_string())
}

impl App {
    fn new(
        home: &Home,
        config_path: &Path,
        dir: Option<PathBuf>,
        claude: Claude,
        open: Open,
    ) -> Arc<Self> {
        Arc::new(Self {
            home: home.clone(),
            config_path: config_path.to_path_buf(),
            dir: Mutex::new(dir),
            job: Mutex::new(Job::default()),
            stop: Arc::new(AtomicBool::new(false)),
            asked: Mutex::new(Job::default()),
            asked_stop: Arc::new(AtomicBool::new(false)),
            claude,
            turn: Mutex::new(None),
            history: Mutex::new(History::default()),
            turn_before: Mutex::new(None),
            scope: Mutex::new(None),
            open,
        })
    }

    fn claude(&self) -> Option<&str> {
        self.claude.get_or_init(claude_version).as_deref()
    }

    /// The states of the projects open in the desktop app.
    fn others(&self) -> std::sync::MutexGuard<'_, HashMap<String, Arc<App>>> {
        self.open.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Before the folder of project `name` goes or moves. Open in another tab: not while
    /// something works on it, and its state goes with it.
    fn let_go(&self, name: &str, dir: &Path) -> std::result::Result<(), (StatusCode, String)> {
        let mut open = self.others();
        if let Some(other) = open.get(name) {
            other.idle()?;
        }
        open.remove(name);
        drop(open);
        if self.dir().ok().as_deref() == Some(dir) {
            self.set_dir(None);
        }
        Ok(())
    }

    fn dir(&self) -> std::result::Result<PathBuf, String> {
        let dir = self.dir.lock().unwrap_or_else(PoisonError::into_inner);
        dir.clone().ok_or_else(|| "no project is open".to_owned())
    }

    fn set_dir(&self, dir: Option<PathBuf>) {
        *self.dir.lock().unwrap_or_else(PoisonError::into_inner) = dir;
    }

    fn turn(&self) -> std::sync::MutexGuard<'_, Option<Turn>> {
        self.turn.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The history of the project in `dir`: another project's is dropped.
    fn history(&self, dir: &Path) -> std::sync::MutexGuard<'_, History> {
        let mut h = self.history.lock().unwrap_or_else(PoisonError::into_inner);
        if h.dir != dir {
            *h = History {
                dir: dir.to_owned(),
                ..History::default()
            };
        }
        h
    }

    /// The edit as it stands, before a change to it.
    fn before(&self) -> Option<(PathBuf, Snap)> {
        let dir = self.dir().ok()?;
        let snap = snap(&dir);
        Some((dir, snap))
    }

    fn turn_before(&self) -> std::sync::MutexGuard<'_, Option<(PathBuf, Snap)>> {
        self.turn_before
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    /// Keeps `before` as a step to go back to, when the edit is no longer what it was. In
    /// the middle of the assistant's turn, what it did until then is a step of its own: the
    /// steps stay in the order things were done.
    fn changed(&self, before: (PathBuf, Snap)) {
        if let Some(turn) = self.turn_before().as_mut()
            && turn.0 == before.0
        {
            let now = snap(&before.0);
            if now == before.1 {
                return;
            }
            let so_far = std::mem::replace(&mut turn.1, now);
            if so_far != before.1 {
                self.keep_step(&before.0, so_far, &before.1);
            }
        }
        let now = snap(&before.0);
        self.keep_step(&before.0, before.1, &now);
    }

    fn keep_step(&self, dir: &Path, before: Snap, now: &Snap) {
        if before == *now {
            return;
        }
        let mut h = self.history(dir);
        if let Err(e) = versions::keep(dir, &before, now) {
            println!("could not keep a version of the edit: {e}");
        }
        if h.undo.last() == Some(&before) {
            return;
        }
        // A file the step before holds too is held once.
        let last = h.undo.last();
        let step: Snap = std::array::from_fn(|i| match (&before[i], last.map(|l| &l[i])) {
            (Some(b), Some(Some(l))) if b == l => Some(Arc::clone(l)),
            _ => before[i].clone(),
        });
        h.undo.push(step);
        h.redo.clear();
        if h.undo.len() > HISTORY_STEPS {
            h.undo.remove(0);
        }
    }

    /// Refuses while a job runs: for what would pull the project from under it.
    fn idle(&self) -> std::result::Result<(), (StatusCode, String)> {
        for job in [self.job(), self.asked()] {
            if job.running {
                return Err((
                    StatusCode::CONFLICT,
                    format!("{}: wait for it, or stop it", busy(&job.kind)),
                ));
            }
        }
        Ok(())
    }

    /// Refuses while a job writes the lines: for a change to them. An export keeps the words
    /// it started with and shows as changed after, so nothing waits for one.
    fn lines_free(&self) -> std::result::Result<(), (StatusCode, String)> {
        let job = self.job();
        if job.running && LINE_JOBS.contains(&job.kind.as_str()) {
            return Err((
                StatusCode::CONFLICT,
                format!("{}: wait for it, or stop it", busy(&job.kind)),
            ));
        }
        Ok(())
    }

    /// The open project's folder, for a change to its edit: refused while the assistant is
    /// at work on the same file.
    fn edit_dir(&self) -> std::result::Result<PathBuf, (StatusCode, String)> {
        if self.asked().running {
            return Err((
                StatusCode::CONFLICT,
                "Claude is editing: wait for it, or stop it".into(),
            ));
        }
        self.dir().map_err(refuse)
    }

    /// The video the edit is narrowed to: the open one, unless that is the full video.
    fn scoped(&self, ctx: &Ctx) -> Option<ac_render::Item> {
        let id = self
            .scope
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()?;
        load_videos(ctx)
            .items
            .into_iter()
            .find(|i| i.id == id && i.kind != ac_render::Kind::Full)
    }

    fn ctx(&self) -> std::result::Result<Ctx, String> {
        let config = Config::load(&self.config_path).map_err(|e| e.to_string())?;
        let mut ctx = Ctx::open(self.home.clone(), config, &self.dir()?)?;
        ctx.progress = false;
        ctx.env = secret::tool_env(&ctx.config)?;
        Ok(ctx)
    }

    fn job(&self) -> std::sync::MutexGuard<'_, Job> {
        self.job.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn asked(&self) -> std::sync::MutexGuard<'_, Job> {
        self.asked.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Where work of this kind is kept, and what asks it to stop.
    fn place(&self, kind: &str) -> (std::sync::MutexGuard<'_, Job>, &Arc<AtomicBool>) {
        if kind == "assistant" {
            (self.asked(), &self.asked_stop)
        } else {
            (self.job(), &self.stop)
        }
    }

    /// Takes the place for work of this kind; refused while another holds it, or while the
    /// assistant and a job that writes the lines would get in each other's way.
    fn take(&self, kind: &str) -> std::result::Result<Job, (StatusCode, String)> {
        let (mut job, mut asked) = (self.job(), self.asked()); // always in this order
        let no = |kind: &str| Err((StatusCode::CONFLICT, busy(kind).to_owned()));
        let lines = |kind: &str| LINE_JOBS.contains(&kind);
        let (mine, clash) = if kind == "assistant" {
            let clash = job.running && lines(&job.kind);
            (&mut *asked, clash.then(|| job.kind.clone()))
        } else {
            let clash = asked.running && lines(kind);
            (&mut *job, clash.then(|| asked.kind.clone()))
        };
        if mine.running {
            return no(&mine.kind);
        }
        if let Some(other) = clash {
            return no(&other);
        }
        *mine = Job {
            id: mine.id + 1,
            kind: kind.to_owned(),
            running: true,
            ..Job::default()
        };
        let stop = if kind == "assistant" {
            &self.asked_stop
        } else {
            &self.stop
        };
        stop.store(false, Ordering::Relaxed);
        Ok(mine.clone())
    }

    /// Runs `work` in its place (see [`App::take`]).
    fn start(
        self: &Arc<Self>,
        kind: &str,
        work: impl FnOnce(&mut Ctx) -> std::result::Result<(), String> + Send + 'static,
    ) -> Api {
        let started = self.take(kind)?;
        let app = Arc::clone(self);
        let before = (EDIT_JOBS.contains(&kind)).then(|| self.before()).flatten();
        if kind == "assistant" {
            *self.turn_before() = self.before();
        }
        let kind = kind.to_owned();
        std::thread::spawn(move || {
            let (tell, what) = (Arc::clone(&app), kind.clone());
            let stop = Arc::clone(app.place(&kind).1);
            let run = std::panic::AssertUnwindSafe(|| {
                let mut ctx = app.ctx()?;
                ctx.stop = Some(Arc::clone(&stop));
                ctx.on_progress = Some(Box::new(move |label, fraction| {
                    let (mut job, _) = tell.place(&what);
                    if job.label != label {
                        let last = std::mem::replace(&mut job.label, label.to_owned());
                        if !last.is_empty() {
                            job.done.push(last);
                        }
                    }
                    // An export is one piece of work to whoever waits for it: its bar only
                    // goes on. The steps of the others each have their own.
                    job.fraction = match what.as_str() {
                        "export" | "video" | "preview" => job.fraction.max(fraction),
                        _ => fraction,
                    };
                }));
                work(&mut ctx)
            });
            let result = std::panic::catch_unwind(run).unwrap_or_else(|_| {
                Err("it crashed: see the log in the project's derived/logs".into())
            });
            let turn = (kind == "assistant")
                .then(|| app.turn_before().take())
                .flatten();
            if let Some(before) = before.or(turn) {
                app.changed(before);
            }
            let (mut job, stop) = app.place(&kind);
            job.running = false;
            job.stopped = result.is_err() && stop.load(Ordering::Relaxed);
            if !job.stopped {
                job.fraction = 1.0;
                job.error = result.err();
            }
        });
        Ok(Json(json!(started)))
    }
}

/// What `claude --version` says, when Claude Code is installed. Asked beside the start of the
/// app, which does not wait for it: who wants to know does.
type Claude = Arc<OnceLock<Option<String>>>;

/// What `claude --version` says; none without Claude Code.
fn claude_version() -> Option<String> {
    std::process::Command::new("claude")
        .arg("--version")
        .stdin(std::process::Stdio::null())
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned())
}

fn router(app: Arc<App>) -> Router {
    Router::new()
        .route("/api/projects", get(projects).post(new_project))
        .route("/api/projects/delete", post(delete_project))
        .route("/api/open", post(open_project))
        .route(
            "/api/clips",
            post(add_clip).layer(DefaultBodyLimit::disable()),
        )
        .route("/api/clips/remove", post(remove_clip))
        .route("/api/hear", post(hear_again))
        .route(
            "/api/assistant",
            get(chat).post(ask).layer(DefaultBodyLimit::max(64 << 20)),
        )
        .route("/media/chat/{name}", get(chat_picture))
        .route("/api/chats", get(chats).post(set_chats))
        .route("/api/project", get(project))
        .route("/api/project/whole", get(whole))
        .route("/api/peaks", get(peaks))
        .route("/api/job", get(job))
        .route("/api/stop", post(stop))
        .route("/api/lines/undo", post(lines_undo))
        .route("/api/settings", get(settings).post(set_settings))
        .route("/api/keys", post(set_keys))
        .route("/api/cut", post(cut))
        .route("/api/scope", post(set_scope))
        .route("/api/undo", post(undo))
        .route("/api/history", post(history))
        .route("/api/mark", post(mark))
        .route("/api/loudness", post(loudness))
        .route("/api/pauses", post(pauses))
        .route("/api/pause", post(pause))
        .route("/api/split", post(split))
        .route("/api/spell", post(spell_word))
        .route("/api/spell/check", post(spell_check))
        .route("/api/prepare", post(prepare))
        .route("/api/steps/keep", post(keep_steps))
        .route("/api/export", post(export))
        .route("/api/videos", get(videos).post(set_video))
        .route("/api/line", post(set_line))
        .route("/api/prompts", get(prompts).post(set_prompts))
        .route("/api/publish", get(publish))
        .route("/api/publish/chapter", post(set_chapter))
        .route("/api/publish/offset", post(set_offset))
        .route("/api/publish/calibrate", post(calibrate))
        .route("/api/publish/readme", post(set_readme))
        .route("/api/publish/push", post(push_description))
        .route("/api/videos/export", post(export_videos))
        .route("/api/videos/burned", get(video_burned))
        .route("/media/video", get(video))
        .route("/media/scrub", get(scrub))
        .route("/api/picture", post(make_picture))
        .route("/media/video/{id}", get(video_out))
        .route("/media/thumb/{id}", get(video_thumb))
        .route("/font/{name}", get(font))
        .route("/media/audio", get(audio))
        .route("/media/cover", get(cover_file))
        .route("/media/out", get(out_file))
        .route("/api/out", post(exported))
        .merge(assets::routes())
        .merge(elements::routes())
        .merge(motion::routes())
        .merge(prefs::routes())
        .merge(seq::routes())
        .merge(shelf::routes())
        .merge(start::routes())
        .merge(versions::routes())
        .layer(middleware::from_fn_with_state(app.clone(), remember))
        .layer(middleware::from_fn(guard))
        .with_state(app)
}

/// The editor inside the desktop app: no port, and a state of its own for every project, so
/// each tab has its job, its undo and its assistant. `/p/<project>/...` is that project's
/// page and API; everything else is the shelf, which lists and makes projects.
pub struct Desk {
    home: Home,
    config_path: PathBuf,
    claude: Claude,
    open: Open,
    shelf: Router,
}

impl Desk {
    pub fn new(home: &Home, config_path: &Path) -> Self {
        let (claude, open) = (Claude::default(), Open::default());
        let ask = Arc::clone(&claude);
        std::thread::spawn(move || ask.get_or_init(claude_version).is_some());
        let shelf = App::new(home, config_path, None, claude.clone(), Arc::clone(&open));
        assets::watch(&shelf);
        Self {
            home: home.clone(),
            config_path: config_path.to_path_buf(),
            claude,
            open,
            shelf: router(shelf),
        }
    }

    /// OBS runs as long as the app does, unseen, so that what needs it finds it (`[obs]
    /// launch`). Looks for it on a thread of its own: the window does not wait.
    pub fn start_obs(&self) {
        let path = self.config_path.clone();
        std::thread::spawn(move || match Config::load(&path) {
            Ok(config) => crate::live::launch(&config.obs),
            Err(e) => tracing::warn!("OBS is not started: {e}"),
        });
    }

    /// Answers one request of the app's page.
    pub async fn call(&self, mut req: Request) -> Response {
        let uri = req.uri();
        let Some(rest) = uri.path().strip_prefix("/p/") else {
            return self.send(self.shelf.clone(), req).await;
        };
        let (name, path) = rest.split_once('/').unwrap_or((rest, ""));
        let query = uri.query().map_or(String::new(), |q| format!("?{q}"));
        // A project's state stays with that project: the shelf lists, makes and deletes.
        if path == "api/open" || path.starts_with("api/projects") {
            return StatusCode::NOT_FOUND.into_response();
        }
        let (name, target) = (name.to_owned(), format!("/{path}{query}"));
        let app = match self.project(&name) {
            Ok(app) => app,
            Err(e) => return e.into_response(),
        };
        let Ok(target) = target.parse() else {
            return StatusCode::BAD_REQUEST.into_response();
        };
        *req.uri_mut() = target;
        // ponytail: the routes are laid out again for each request, some tens of microseconds;
        // keep the router beside the state if that ever shows.
        self.send(router(app), req).await
    }

    async fn send(&self, router: Router, req: Request) -> Response {
        router
            .oneshot(req)
            .await
            .unwrap_or_else(|never| match never {})
    }

    /// The state of project `name`, made when first asked for.
    fn project(&self, name: &str) -> std::result::Result<Arc<App>, (StatusCode, String)> {
        let mut open = self.open.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(app) = open.get(name) {
            return Ok(Arc::clone(app));
        }
        let dir = find_project(&self.home, &self.config_path, name)?;
        let app = App::new(
            &self.home,
            &self.config_path,
            Some(dir),
            self.claude.clone(),
            Arc::clone(&self.open),
        );
        seed_edit(&app);
        follow_lines(&app);
        open.insert(name.to_owned(), Arc::clone(&app));
        Ok(app)
    }

    #[cfg(test)]
    fn others_open(&self) -> Vec<String> {
        self.open.lock().unwrap().keys().cloned().collect()
    }

    /// The projects with work running, and what it is: they hold up an update of the app.
    pub fn busy(&self) -> Vec<(String, &'static str)> {
        let open = self.open.lock().unwrap_or_else(PoisonError::into_inner);
        open.iter()
            .filter_map(|(name, app)| {
                [app.job(), app.asked()]
                    .iter()
                    .find(|job| job.running)
                    .map(|job| (name.clone(), busy(&job.kind)))
            })
            .collect()
    }
}

/// A change needs a header that a page from another site, shown in a frame, cannot send.
async fn guard(req: Request, next: Next) -> Response {
    if req.method() != Method::GET && !req.headers().contains_key("x-aftercast") {
        return StatusCode::FORBIDDEN.into_response();
    }
    next.run(req).await
}

/// Around a request that changes the edit: what stood before it is a step to go back to.
async fn remember(State(app): State<Arc<App>>, req: Request, next: Next) -> Response {
    let edit = req.method() == Method::POST && EDITS.contains(&req.uri().path());
    let before = edit.then(|| app.before()).flatten();
    let response = next.run(req).await;
    if let Some(before) = before {
        app.changed(before);
    }
    response
}

#[derive(Deserialize)]
struct HistoryReq {
    /// Forward again, to before the last step back.
    #[serde(default)]
    redo: bool,
}

/// One step back through the edit (Ctrl Z), or forward again (Ctrl Shift Z): cuts, pause
/// rules, loudness, marks, lines split or heard again, words corrected, put back or
/// skipped, a turn of the assistant. The transcript files follow the lines.
async fn history(State(app): State<Arc<App>>, Json(req): Json<HistoryReq>) -> Api {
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

async fn font(
    State(app): State<Arc<App>>,
    axum::extract::Path(name): axum::extract::Path<String>,
) -> Response {
    let head = [
        (header::CONTENT_TYPE, "font/woff2"),
        (header::CACHE_CONTROL, "max-age=31536000, immutable"),
    ];
    if let Some((_, bytes)) = FONTS.iter().find(|(file, _)| *file == name) {
        return (head, *bytes).into_response();
    }
    // One of the home's: a bare file name of a font, nothing that walks elsewhere.
    let lower = name.to_lowercase();
    let plain = [".woff2", ".ttf", ".otf"]
        .iter()
        .any(|x| lower.ends_with(x))
        && !name.contains(['/', '\\', ':']);
    match plain.then(|| fs::read(app.home.root().join("fonts").join(&name))) {
        Some(Ok(bytes)) => (head, bytes).into_response(),
        _ => StatusCode::NOT_FOUND.into_response(),
    }
}

async fn project(State(app): State<Arc<App>>) -> Api {
    state(&app, false).map(Json).map_err(refuse)
}

/// The full video's edit, whichever video is open in the editor.
async fn whole(State(app): State<Arc<App>>) -> Api {
    state(&app, true).map(Json).map_err(refuse)
}

/// Everything the page shows of the edit. `ready` is false until the project has lines.
fn state(app: &App, whole: bool) -> std::result::Result<Value, String> {
    if app.dir().is_err() {
        return Ok(json!({ "open": false, "ready": false }));
    }
    let ctx = app.ctx()?;
    let title = ctx.session.meta.title_at_start.clone().unwrap_or_default();
    // The files as the last ingest joined them: a clip added or taken away since is not in
    // the audio yet.
    let joined = ctx.master().map(|m| m.files).unwrap_or_default();
    let clips: Vec<Value> = ctx
        .recordings
        .iter()
        .enumerate()
        .map(|(i, r)| {
            let f = joined.get(i).filter(|f| f.path == r.path);
            json!({
                "name": Path::new(&r.path).file_name().map(|n| n.to_string_lossy()),
                "seconds": f.map(|f| f.duration_s),
                "at": f.map(|f| f.offset_s),
                "gone": !ctx.dir.join(&r.path).is_file(),
            })
        })
        .collect();
    let audio_stale = joined.len() != clips.len() || clips.iter().any(|c| c["at"].is_null());
    let mut out = json!({
        "open": true,
        "ready": false,
        "title": title,
        "name": ctx.session.name(),
        "folder": ctx.dir,
        "language": ctx.language(),
        "model": ctx.whisper_model(),
        "clips": clips,
        "audio_stale": audio_stale,
        "lost": shelf::lost(&ctx),
        "stream": is_stream(&ctx.session),
    });
    let Ok(master) = ctx.master() else {
        return Ok(out);
    };
    let Ok(lines) = ac_post::read_json::<edit::Chunks>(&ctx.derived("chunks.json")) else {
        return Ok(out);
    };
    let c = &lines.chunks;
    let duration = master.duration_s;
    let cuts = edit::load(&ctx.dir)?;
    // A video is open: what the page shows as the edit is that video, the rest of the
    // recording cut away. Its stretches play at their own pace only in Video.
    let scope = if whole { None } else { app.scoped(&ctx) };
    let (removed, plan) = match &scope {
        Some(item) => {
            let keep = edit::merge(item.ranges.iter().map(|r| [r.start, r.end]).collect());
            let plan = keep.iter().map(|k| edit::Seg {
                start: k[0],
                end: k[1],
                speed: 1.0,
            });
            (edit::less(&[[0.0, duration]], &keep), plan.collect())
        }
        None => (edit::removed(&cuts), edit::plan(&cuts, c, duration)),
    };
    // What the video goes on past the recording's end, when no one video is open.
    let tail = match &scope {
        None => ac_render::seq::load(&ctx.dir).map_or(0.0, |s| s.tail),
        Some(_) => 0.0,
    };
    let plan = ac_render::seq::with_tail(plan, duration, tail);
    let span = scope.as_ref().map(|_| {
        let first = plan.first().map_or(0.0, |s| s.start);
        [first, plan.last().map_or(duration, |s| s.end)]
    });
    let gone = |t: f64| removed.iter().any(|r| t >= r[0] && t < r[1]);
    let chunks: Vec<Value> = c
        .iter()
        .enumerate()
        .map(|(i, k)| {
            json!({
                "n": i + 1,
                "s": k.start,
                "e": k.end,
                "t": k.text.trim(),
                "p": k.p,
                "noise": k.is_noise(),
                // A line is cut when all of it is: one with some words left shows them.
                "cut": if k.words.is_empty() {
                    gone((k.start + k.end) / 2.0)
                } else {
                    k.words.iter().all(|w| gone((w.s + w.e) / 2.0))
                },
                "w": k.words.iter().map(|w| json!([w.w, w.s, w.e, w.p])).collect::<Vec<_>>(),
            })
        })
        .collect();
    let ops: Vec<Value> = cuts
        .ops
        .iter()
        .map(|o| {
            json!({
                "id": o.id,
                "why": o.why,
                "restore": o.restore,
                "mute": o.mute,
                "ranges": o.ranges,
                "seconds": o.len(),
            })
        })
        .collect();
    let file = edit::out_path(&ctx);
    out.as_object_mut().expect("an object").extend(
        json!({
            "ready": true,
            "duration": duration + tail,
            "recorded": duration,
            "tail": tail,
            "length": edit::length(&plan),
            "voice": ctx.config.post.clean && ctx.media("vocals.flac").exists(),
            "picture": ctx.master().is_ok_and(|m| m.width > 0),
            // A picture to cut videos from (recorded, or made from the timeline), by when it
            // was made, so the page loads it again when it changes; and whether it is small.
            "videos": ctx.shown().is_ok_and(|m| m.width > 0).then(|| {
                ctx.shown_video().ok().and_then(|p| p.metadata().ok()).and_then(|m| m.modified().ok())
                    .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(1, |d| d.as_secs())
            }),
            "videos_draft": ctx.shown_draft(),
            "chunks": chunks,
            "removed": removed,
            "muted": if scope.is_some() { Vec::new() } else { edit::muted(&cuts) },
            "scope": scope.as_ref().map(|i| json!({ "id": i.id, "title": i.title, "span": span })),
            "marks": marks(&ctx.dir),
            "loudness": cuts.loudness,
            "plan": plan,
            "gaps": edit::gaps(c, &removed, duration),
            "ops": ops,
            "pauses": {
                "max_s": cuts.pause_max_s,
                "speed": cuts.pause_speed,
                "own": cuts.pause_overrides,
            },
            "found": {
                "retakes": edit::retakes(c, &removed),
                "mumbles": edit::mumbles(c, &removed),
                "cues": edit::cues(c, &removed),
                "slow": edit::slow(c, &removed),
            },
            "out": {
                "path": file,
                "exists": file.exists(),
                "stale": edit::out_stale(&ctx),
            },
            "lines_stale": edit::chunks_stale(&ctx),
            "spelling": spell::view(&ctx.dir, c),
            "reader": ctx.config.post.groq_text_model,
            "lines_before": ctx.dir.join(LINES_BEFORE).exists(),
        })
        .as_object()
        .expect("an object")
        .clone(),
    );
    Ok(out)
}

/// Ends the running job where it is. Stages and tasks it finished stay finished, and the
/// lines heard so far are kept for the next run.
async fn stop(State(app): State<Arc<App>>, Json(req): Json<StopReq>) -> Json<Value> {
    {
        let (work, stop) = app.place(if req.claude { "assistant" } else { "" });
        if work.running {
            stop.store(true, Ordering::Relaxed);
        }
    }
    job(State(app)).await
}

#[derive(Deserialize)]
struct StopReq {
    /// The assistant, not the job.
    #[serde(default)]
    claude: bool,
}

async fn export(State(app): State<Arc<App>>) -> Api {
    let home = app.home.clone();
    app.start("export", move |ctx| {
        crate::board_cmd::sound(&home, ctx).map(drop)
    })
}

#[cfg(test)]
mod tests;
