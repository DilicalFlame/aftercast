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

#[derive(Deserialize)]
struct CutReq {
    /// Source seconds.
    #[serde(default)]
    ranges: Vec<[f64; 2]>,
    /// Chunk runs, first and last, from 1: each with the pause after it.
    #[serde(default)]
    chunks: Vec<[usize; 2]>,
    why: String,
    #[serde(default)]
    kind: edit::Kind,
}

async fn cut(State(app): State<Arc<App>>, Json(req): Json<CutReq>) -> Api {
    app.edit_dir()?;
    let ctx = app.ctx().map_err(refuse)?;
    let duration = edit::duration(&ctx).map_err(refuse)?;
    let mut ranges = req.ranges;
    if !req.chunks.is_empty() {
        let lines: edit::Chunks =
            ac_post::read_json(&ctx.derived("chunks.json")).map_err(refuse)?;
        for [first, last] in req.chunks {
            if first == 0 || first > last || last > lines.chunks.len() {
                return Err(refuse(format!("no lines {first} to {last}")));
            }
            ranges.push(edit::chunk_span(&lines.chunks, first, last, duration));
        }
    }
    if ranges.is_empty()
        || ranges
            .iter()
            .any(|r| !(r[0] >= 0.0 && r[0] < r[1] && r[1] <= duration + 0.5))
    {
        return Err(refuse("nothing to cut, or a range outside the recording"));
    }
    if let Some(open) = app.scoped(&ctx) {
        let ranges = edit::merge(ranges);
        let mut list = load_videos(&ctx);
        let item = list.items.iter_mut().find(|i| i.id == open.id);
        let item = item.ok_or_else(|| refuse("the video is gone"))?;
        item.ranges = match req.kind {
            edit::Kind::Cut => cut_from(&item.ranges, &ranges),
            edit::Kind::Restore => put_back(&item.ranges, &ranges),
            edit::Kind::Mute => return Err(refuse("silencing is for the full video")),
        };
        if item.ranges.is_empty() {
            return Err(refuse("that would leave nothing of the video"));
        }
        ac_post::write_json(&ctx.dir.join(VIDEOS), &list).map_err(refuse)?;
        return project(State(app)).await;
    }
    edit::push(&ctx.dir, req.why.trim(), ranges, req.kind).map_err(refuse)?;
    project(State(app)).await
}

/// The stretches of a video less `gone` (sorted and merged). An edge a cut makes is taken as
/// it is; a piece too short to be a stretch goes with the cut.
fn cut_from(ranges: &[ac_render::Range], gone: &[[f64; 2]]) -> Vec<ac_render::Range> {
    let mut out = Vec::new();
    for r in ranges {
        for [a, b] in edit::less(&[[r.start, r.end]], gone) {
            if b - a < 0.05 {
                continue;
            }
            out.push(ac_render::Range {
                start: a,
                end: b,
                exact_start: a != r.start || r.exact_start,
                exact_end: b != r.end || r.exact_end,
                ..r.clone()
            });
        }
    }
    out
}

/// The stretches of a video with `back` (sorted and merged) in them again: the stretches it
/// touches grow over it and become one, and where it touches none it is a stretch of its
/// own, where it falls in time.
fn put_back(ranges: &[ac_render::Range], back: &[[f64; 2]]) -> Vec<ac_render::Range> {
    let mut out = ranges.to_vec();
    for &[a, b] in back {
        let near = |r: &ac_render::Range| r.end >= a - 0.011 && r.start <= b + 0.011;
        let Some(at) = out.iter().position(near) else {
            let at = out.iter().position(|r| r.start > a).unwrap_or(out.len());
            out.insert(
                at,
                ac_render::Range {
                    start: a,
                    end: b,
                    speed: 1.0,
                    session: None,
                    label: None,
                    layers: Vec::new(),
                    with: Vec::new(),
                    exact_start: true,
                    exact_end: true,
                },
            );
            continue;
        };
        let mut one = out[at].clone();
        for r in out.iter().filter(|r| near(r)) {
            if r.start < one.start {
                (one.start, one.exact_start) = (r.start, r.exact_start);
            }
            if r.end > one.end {
                (one.end, one.exact_end) = (r.end, r.exact_end);
            }
        }
        if a < one.start {
            (one.start, one.exact_start) = (a, true);
        }
        if b > one.end {
            (one.end, one.exact_end) = (b, true);
        }
        out.retain(|r| !near(r));
        out.insert(at.min(out.len()), one);
    }
    out
}

#[derive(Deserialize)]
struct ScopeReq {
    id: Option<String>,
}

/// The video open in the page: from here on the edit is that video's.
async fn set_scope(State(app): State<Arc<App>>, Json(req): Json<ScopeReq>) -> Api {
    *app.scope.lock().unwrap_or_else(PoisonError::into_inner) = req.id;
    project(State(app)).await
}

/// A place the owner marked while listening, with a note: `.trash/marks.json`.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct Mark {
    /// Source seconds.
    at: f64,
    #[serde(default)]
    note: String,
}

const MARKS: &str = ".trash/marks.json";

fn marks(dir: &Path) -> Vec<Mark> {
    ac_post::read_json(&dir.join(MARKS)).unwrap_or_default()
}

#[derive(Deserialize)]
struct MarkReq {
    at: f64,
    note: Option<String>,
    #[serde(default)]
    remove: bool,
}

/// Adds the mark at `at`, changes its note, or removes it.
async fn mark(State(app): State<Arc<App>>, Json(req): Json<MarkReq>) -> Api {
    if !(req.at.is_finite() && req.at >= 0.0) {
        return Err(refuse("a mark is at a second of the recording"));
    }
    let dir = app.dir().map_err(refuse)?;
    let mut all = marks(&dir);
    let old = all.iter().position(|m| (m.at - req.at).abs() < 0.005);
    let note = req.note.unwrap_or_default().trim().to_owned();
    match (old, req.remove) {
        (Some(i), true) => drop(all.remove(i)),
        (Some(i), false) => all[i].note = note,
        (None, false) => all.push(Mark { at: req.at, note }),
        (None, true) => {}
    }
    all.sort_by(|a, b| a.at.total_cmp(&b.at));
    fs::create_dir_all(dir.join(".trash")).map_err(refuse)?;
    ac_post::write_json(&dir.join(MARKS), &all).map_err(refuse)?;
    project(State(app)).await
}

#[derive(Deserialize)]
struct LoudReq {
    /// LUFS; none leaves the level as recorded.
    lufs: Option<f64>,
}

async fn loudness(State(app): State<Arc<App>>, Json(req): Json<LoudReq>) -> Api {
    if req.lufs.is_some_and(|l| !(-40.0..=-5.0).contains(&l)) {
        return Err(refuse("loudness is -40 to -5 LUFS"));
    }
    edit::set_loudness(&app.edit_dir()?, req.lufs).map_err(refuse)?;
    let lufs = req.lufs.map(config::Value::Float);
    keep_for_series(&app, vec![("loudness", lufs)])?;
    project(State(app)).await
}

#[derive(Deserialize)]
struct UndoReq {
    id: Option<u32>,
    /// Several at once (a turn of the assistant): those no longer there are passed over.
    #[serde(default)]
    ids: Vec<u32>,
}

async fn undo(State(app): State<Arc<App>>, Json(req): Json<UndoReq>) -> Api {
    let dir = app.edit_dir()?;
    if req.ids.is_empty() {
        edit::pop(&dir, req.id).map_err(refuse)?;
    }
    for id in req.ids {
        let _ = edit::pop(&dir, Some(id));
    }
    project(State(app)).await
}

#[derive(Deserialize)]
struct PauseReq {
    /// Longest pause kept; none leaves pauses as recorded.
    max_s: Option<f64>,
    /// What lies beyond plays this many times faster; none drops it.
    speed: Option<f64>,
    /// With `/api/pause`: the one pause this is for, and `clear` to give it the rule of
    /// the rest again.
    gap: Option<[f64; 2]>,
    #[serde(default)]
    clear: bool,
}

impl PauseReq {
    fn checked(self) -> std::result::Result<Self, (StatusCode, String)> {
        let fine = self.max_s.is_none_or(|m| m.is_finite() && m >= 0.0)
            && self.speed.is_none_or(|s| (1.0..=16.0).contains(&s));
        if fine {
            Ok(self)
        } else {
            Err(refuse("a pause is 0 s or more, a speed 1 to 16"))
        }
    }
}

async fn pauses(State(app): State<Arc<App>>, Json(req): Json<PauseReq>) -> Api {
    let req = req.checked()?;
    let speed = req.speed.filter(|s| *s > 1.0);
    edit::set_pauses(&app.edit_dir()?, req.max_s, speed).map_err(refuse)?;
    let rule = vec![
        ("pause_max_s", req.max_s.map(config::Value::Float)),
        ("pause_speed", speed.map(config::Value::Float)),
    ];
    keep_for_series(&app, rule)?;
    project(State(app)).await
}

async fn pause(State(app): State<Arc<App>>, Json(req): Json<PauseReq>) -> Api {
    let req = req.checked()?;
    let gap = req.gap.ok_or_else(|| refuse("which pause?"))?;
    let rule = (!req.clear).then(|| edit::PauseRule {
        at: (gap[0] + gap[1]) / 2.0,
        max_s: req.max_s,
        speed: req.speed.filter(|s| *s > 1.0),
    });
    edit::set_pause_rule(&app.edit_dir()?, gap, rule).map_err(refuse)?;
    project(State(app)).await
}

/// The job, and the assistant's work beside it.
async fn job(State(app): State<Arc<App>>) -> Json<Value> {
    let mut job = json!(*app.job());
    job["claude"] = json!(*app.asked());
    Json(job)
}

#[derive(Deserialize)]
struct SplitReq {
    chunk: usize,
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

/// The lines as they were before the last job that changed them.
const LINES_BEFORE: &str = ".trash/lines.before.json";

/// Runs `work`, and if it changed the lines keeps the old ones for `/api/lines/undo`.
fn keeping_lines(
    ctx: &mut Ctx,
    work: impl FnOnce(&mut Ctx) -> std::result::Result<(), String>,
) -> std::result::Result<(), String> {
    let lines = ctx.derived("chunks.json");
    let old = fs::read(&lines).ok();
    let result = work(ctx);
    if let Some(old) = old
        && fs::read(&lines).ok().as_ref() != Some(&old)
    {
        let keep = ctx.dir.join(LINES_BEFORE);
        fs::create_dir_all(ctx.dir.join(".trash")).map_err(|e| e.to_string())?;
        fs::write(&keep, old).map_err(|e| format!("{}: {e}", keep.display()))?;
    }
    result
}

async fn lines_undo(State(app): State<Arc<App>>) -> Api {
    app.lines_free()?;
    let dir = app.edit_dir()?;
    let keep = dir.join(LINES_BEFORE);
    let lines = dir.join("derived/chunks.json");
    fs::copy(&keep, &lines).map_err(|e| refuse(format!("no earlier lines to go back to: {e}")))?;
    let _ = fs::remove_file(&keep);
    edit::transcript(&mut app.ctx().map_err(refuse)?).map_err(refuse)?;
    project(State(app)).await
}

async fn split(State(app): State<Arc<App>>, Json(req): Json<SplitReq>) -> Api {
    app.start("split", move |ctx| {
        keeping_lines(ctx, |ctx| edit::split(ctx, req.chunk).map(drop))
    })
}

/// The model that reads the transcript lists the words written wrong.
/// Not a job: it only writes `spelling.json`, so it need not wait for an export to end.
async fn spell_check(State(app): State<Arc<App>>) -> Api {
    let mut ctx = app.ctx().map_err(refuse)?;
    tokio::task::spawn_blocking(move || spell::check(&mut ctx))
        .await
        .map_err(refuse)?
        .map_err(refuse)?;
    project(State(app)).await
}

#[derive(Deserialize)]
struct SpellReq {
    /// The found word that starts at this source second: write `to` in its place, or with
    /// none put back the word as heard.
    s: Option<f64>,
    to: Option<String>,
    /// A word that is right as it is: not shown again in this project.
    skip: Option<String>,
    /// Show every skipped word again.
    #[serde(default)]
    unskip: bool,
}

async fn spell_word(State(app): State<Arc<App>>, Json(req): Json<SpellReq>) -> Api {
    // ponytail: beside the assistant too, which seldom writes the lines. Should it hear a
    // stretch again in that moment, the later writer wins; a lock on the lines if that shows.
    app.lines_free()?;
    let dir = app.dir().map_err(refuse)?;
    if let Some(s) = req.s {
        let mut ctx = app.ctx().map_err(refuse)?;
        spell::fix(&mut ctx, s, req.to.as_deref()).map_err(refuse)?;
    } else if req.unskip || req.skip.is_some() {
        spell::skip(&dir, req.skip.as_deref()).map_err(refuse)?;
    }
    project(State(app)).await
}

#[derive(Deserialize)]
struct PrepareReq {
    /// Find the lines again even when they are up to date.
    #[serde(default)]
    redo: bool,
    /// Run these steps again, whatever their state, and no others.
    #[serde(default)]
    only: Vec<String>,
}

#[derive(Deserialize)]
struct KeepReq {
    names: Vec<String>,
}

/// Steps taken as up to date as they stand: they do not run again at the next Begin.
async fn keep_steps(State(app): State<Arc<App>>, Json(req): Json<KeepReq>) -> Api {
    let ctx = app.ctx().map_err(refuse)?;
    let stages: Vec<_> = ac_post::STAGES
        .into_iter()
        .filter(|s| req.names.iter().any(|n| n == s.name()))
        .collect();
    ac_post::keep(&ctx, &stages).map_err(refuse)?;
    settings(State(app)).await
}

/// The pipeline (only the stages whose inputs changed run), then the lines.
async fn prepare(State(app): State<Arc<App>>, Json(req): Json<PrepareReq>) -> Api {
    app.start("prepare", move |ctx| {
        if req.only.is_empty() {
            ac_post::run(ctx, &ac_post::Options::default())?;
        }
        for only in ac_post::STAGES {
            if req.only.iter().any(|n| n == only.name()) {
                let opts = ac_post::Options {
                    only: Some(only),
                    ..Default::default()
                };
                ac_post::run(ctx, &opts)?;
            }
        }
        let redo = req.redo || edit::chunks_stale(ctx);
        let heard = crate::board_cmd::heard_clips(ctx);
        keeping_lines(ctx, |ctx| {
            edit::chunks(ctx, redo)?;
            let home = ctx.home.clone();
            crate::board_cmd::voiceover(&home, ctx, &heard, true)?;
            edit::terms(ctx)
        })?;
        // The pipeline writes the transcript from its own hearing: the lines are it, and
        // what it found sentence by sentence (emotion, voice) is found again for them.
        if edit::transcript(ctx)? {
            ac_post::rejudge(ctx)?;
        }
        Ok(())
    })
}

/// Whether the shift was measured against YouTube's copy, and the match was clear.
fn measured(ctx: &Ctx) -> bool {
    ac_post::read_json::<Value>(&ctx.derived("calibration.json"))
        .is_ok_and(|c| c["accepted"] == true)
}

/// Measures the shift of the times on the video: fetches the start of YouTube's copy and
/// finds it in the recording. Whatever `post.use_vod` says: it was asked for here.
async fn calibrate(State(app): State<Arc<App>>) -> Api {
    app.start("calibrate", |ctx| {
        let was = std::mem::replace(&mut ctx.config.post.use_vod, true);
        let ran = [ac_post::Stage::Vod, ac_post::Stage::Calibrate]
            .into_iter()
            .try_for_each(|only| {
                let opts = ac_post::Options {
                    only: Some(only),
                    ..Default::default()
                };
                ac_post::run(ctx, &opts).map(drop)
            });
        ctx.config.post.use_vod = was;
        ran?;
        if measured(ctx) {
            Ok(())
        } else {
            Err(
                "YouTube's copy did not match the recording clearly. The shift stays as it was."
                    .into(),
            )
        }
    })
}

async fn export(State(app): State<Arc<App>>) -> Api {
    let home = app.home.clone();
    app.start("export", move |ctx| {
        crate::board_cmd::sound(&home, ctx).map(drop)
    })
}

#[derive(Deserialize)]
struct LineReq {
    /// The line, counted from 1.
    n: usize,
    text: String,
}

/// A line written again by hand. Every transcript file follows.
async fn set_line(State(app): State<Arc<App>>, Json(req): Json<LineReq>) -> Api {
    app.edit_dir()?;
    let mut ctx = app.ctx().map_err(refuse)?;
    edit::rewrite_line(&mut ctx, req.n, &req.text).map_err(refuse)?;
    project(State(app)).await
}

/// What a stream shows on YouTube: its chapters and its description.
struct Published {
    state: ac_core::session_state::SessionState,
    chapters: Vec<ac_template::chapters::Chapter>,
    readme: String,
    /// The description the README renders to, or why it does not.
    description: std::result::Result<String, String>,
}

fn published(ctx: &Ctx) -> std::result::Result<Published, String> {
    let session = &ctx.session;
    let events = ac_core::event::read_events(&session.events_file()).unwrap_or_default();
    let state = ac_core::session_state::SessionState::from_events(&events);
    let series = ac_template::series_ctx(&ctx.home, &ctx.config, &session.meta.series);
    let (mut vars, mut chapters) = ac_template::context(&ac_template::ContextInput {
        config: &ctx.config,
        meta: &session.meta,
        state: &state,
        now: ac_core::time::Timestamp::now(),
        series: Some(&series),
    });
    // A project of its own is watched as edited: its chapters stand at the edit's seconds.
    if !is_stream(session)
        && let Some(plan) = edit_plan(ctx)?
    {
        use ac_template::chapters::{ChapterKind, block, build};
        let at = |c: &ac_core::session_state::Checkpoint| {
            let t = edit::on_edit(&plan, video_t(ctx, c.pressed_at)?);
            Some((t, c.title.clone(), ChapterKind::Checkpoint))
        };
        chapters = build(
            state.checkpoints.iter().filter_map(at).collect(),
            edit::length(&plan),
            &ctx.config.stream.first_chapter_title,
        );
        vars["chapters"] = json!(chapters);
        vars["chapters_block"] = json!(block(&chapters));
    }
    let readme = fs::read_to_string(session.readme()).unwrap_or_default();
    let templates = ctx.home.path(&ctx.config.paths.templates);
    let description = ac_template::Renderer::for_series(&templates, Some(&series.slug))
        .render(&readme, &vars, &ctx.config.readme)
        .map(|d| d.text)
        .map_err(|e| e.to_string());
    Ok(Published {
        state,
        chapters,
        readme,
        description,
    })
}

/// What is left of the recording, stretch by stretch; none before it has its lines.
fn edit_plan(ctx: &Ctx) -> std::result::Result<Option<Vec<edit::Seg>>, String> {
    let (Ok(master), Ok(lines)) = (
        ctx.master(),
        ac_post::read_json::<edit::Chunks>(&ctx.derived("chunks.json")),
    ) else {
        return Ok(None);
    };
    let cuts = edit::load(&ctx.dir)?;
    Ok(Some(edit::plan(&cuts, &lines.chunks, master.duration_s)))
}

fn pushed_file(ctx: &Ctx) -> PathBuf {
    ctx.session.render_dir().join("description.pushed.txt")
}

async fn publish(State(app): State<Arc<App>>) -> Api {
    let ctx = app.ctx().map_err(refuse)?;
    let p = published(&ctx).map_err(refuse)?;
    let anchors = &ctx.session.meta.anchors;
    let offset = anchors.vod_offset_ms;
    let vod = |t| video_t(&ctx, t);
    // Where 0:00 of the video lies in the recording, to show a chapter in the picture (a
    // recording's video is the recording itself).
    let zero = if recorded(&ctx) {
        Some(0.0)
    } else {
        anchors.yt_actual_start.and_then(|start| {
            let first = ctx.recordings.first()?;
            Some(start.secs_since(first.start) - offset as f64 / 1000.0)
        })
    };
    let own: Vec<Value> = p
        .state
        .checkpoints
        .iter()
        .map(|c| json!({ "cid": c.cid, "title": c.title, "vod_t": vod(c.pressed_at) }))
        .collect();
    let text = p.description.as_ref().ok();
    Ok(Json(json!({
        "stream": is_stream(&ctx.session),
        "video_id": ctx.session.meta.video_id,
        "live": ctx.session.meta.status == Status::Live,
        "timed": timed(&ctx),
        "offset_ms": offset,
        "calibrated": measured(&ctx),
        "zero": zero,
        "own": own,
        "chapters": p.chapters,
        "readme": p.readme,
        "description": text,
        "error": p.description.as_ref().err(),
        "chars": text.map(|t| t.chars().count()),
        "pushed": text.is_some_and(|t| fs::read_to_string(pushed_file(&ctx)).is_ok_and(|was| &was == t)),
    })))
}

#[derive(Deserialize)]
struct ChapterReq {
    /// The chapter to change; none: a new one.
    cid: Option<String>,
    title: Option<String>,
    /// Where it starts, in seconds of the video on YouTube.
    vod_t: Option<f64>,
    #[serde(default)]
    delete: bool,
}

async fn set_chapter(State(app): State<Arc<App>>, Json(req): Json<ChapterReq>) -> Api {
    let ctx = app.ctx().map_err(refuse)?;
    let anchors = &ctx.session.meta.anchors;
    let at = match (req.vod_t, anchors.yt_actual_start) {
        (Some(t), _) if recorded(&ctx) => ac_core::time::wall_t(&ctx.recordings, t.max(0.0)),
        (Some(t), Some(start)) => {
            let ms = (t.max(0.0) * 1000.0).round() as i64 - anchors.vod_offset_ms;
            Some(ac_core::time::Timestamp::from_unix_ms(start.unix_ms() + ms))
        }
        _ => None,
    };
    change_chapter(&ctx, req.cid, req.title, at, req.delete).map_err(refuse)?;
    publish(State(app)).await
}

/// A chapter renamed, moved, added (no `cid`) or taken away: one more line in the stream's
/// events, as the dashboard writes them.
fn change_chapter(
    ctx: &Ctx,
    cid: Option<String>,
    title: Option<String>,
    at: Option<ac_core::time::Timestamp>,
    delete: bool,
) -> std::result::Result<(), String> {
    use ac_core::event::{By, Event, EventKind, EventLog};
    let meta = &ctx.session.meta;
    if meta.status == Status::Live {
        return Err("the stream is live: change its chapters in the dashboard".into());
    }
    if !timed(ctx) {
        return Err("chapters need a stream: this has no start time on YouTube".into());
    }
    let title = title
        .map(|t| t.trim().chars().take(100).collect::<String>())
        .filter(|t| !t.is_empty());
    let kind = match cid {
        Some(cid) if delete => EventKind::CheckpointDelete { cid },
        Some(cid) => {
            let old = published(ctx)?.state.checkpoints;
            let was = old.iter().find(|c| c.cid == cid).ok_or("no such chapter")?;
            EventKind::CheckpointEdit {
                title: title.unwrap_or_else(|| was.title.clone()),
                pressed_at: at,
                cid,
            }
        }
        None => EventKind::Checkpoint {
            cid: ulid::Ulid::generate().to_string(),
            title: title.ok_or("a chapter needs a title")?,
            pressed_at: at.ok_or("a chapter needs a time")?,
            by: By::Tui,
            latency_corrected_s: None,
        },
    };
    let mut log = EventLog::open(&ctx.session.events_file()).map_err(|e| e.to_string())?;
    log.append(&Event::new(&ac_core::time::Clock::new(), "editor", kind))
        .and_then(|()| log.flush())
        .map_err(|e| e.to_string())
}

/// The wall time of a second of the recording.
// ponytail: a recording paused and resumed in one file is not accounted for; the
// recording anchors hold the pauses if that is ever needed.
fn wall_of(ctx: &Ctx, t: f64) -> Option<ac_core::time::Timestamp> {
    let files = ctx.master().ok()?.files;
    let i = files.iter().rposition(|f| f.offset_s <= t + 1e-6)?;
    if t > files[i].offset_s + files[i].duration_s + 1.0 {
        return None;
    }
    let start = ctx.recordings.get(i)?.start;
    let ms = ((t - files[i].offset_s) * 1000.0).round() as i64;
    Some(ac_core::time::Timestamp::from_unix_ms(start.unix_ms() + ms))
}

/// `aftercast chapter`: what the Chapters panel does, for a terminal or a model. Times are
/// seconds of the recording, as everywhere in a session's files.
pub fn chapter_cmd(
    home: &Home,
    config_path: &Path,
    session: Option<&str>,
    action: Option<crate::cli::ChapterAction>,
) -> Result<u8> {
    use crate::cli::ChapterAction as A;
    let config = Config::load(config_path)?;
    let dir = crate::session_dir(home, &config, session)?;
    let ctx = Ctx::open(home.clone(), config, &dir).map_err(AppError::Usage)?;
    let at = |text: &str| -> Result<ac_core::time::Timestamp> {
        let secs = crate::board_cmd::clock(text).ok_or_else(|| {
            AppError::Usage(format!("{text:?} is not a time: seconds, or 1:02:03"))
        })?;
        let wall = if recorded(&ctx) {
            ac_core::time::wall_t(&ctx.recordings, secs)
        } else {
            wall_of(&ctx, secs)
        };
        wall.ok_or_else(|| AppError::Usage(format!("{text} is outside the recording")))
    };
    let done = match action.unwrap_or(A::List) {
        A::List => Ok(()),
        A::Add { at: t, title } => change_chapter(&ctx, None, Some(title), Some(at(&t)?), false),
        A::Move { id, at: t } => change_chapter(&ctx, Some(id), None, Some(at(&t)?), false),
        A::Rename { id, title } => change_chapter(&ctx, Some(id), Some(title), None, false),
        A::Rm { id } => change_chapter(&ctx, Some(id), None, None, true),
    };
    done.map_err(AppError::Usage)?;
    let p = published(&ctx).map_err(AppError::Usage)?;
    let mut own = p.state.checkpoints;
    own.sort_by_key(|c| c.pressed_at.unix_ms());
    for c in &own {
        let rec = ctx
            .rec(c.pressed_at)
            .map_or("-".into(), |t| format!("{t:.1}"));
        println!("{}  rec {rec}  {}", c.cid, c.title);
    }
    println!("as the description lists them:");
    for c in &p.chapters {
        println!("  {} {}", c.ts, c.title);
    }
    Ok(crate::exit::OK)
}

/// The prompts kept for the assistant: `state/prompts.json`, or these until one is saved.
const PROMPTS: &str = "state/prompts.json";
const FIRST_PROMPTS: [(&str, &str); 7] = [
    (
        "Find videos",
        "Find the shorts, clips and topic videos in this recording. Frame every short with layers: look at a frame from inside it first.",
    ),
    (
        "Five best shorts",
        "Find the five best shorts in this recording and nothing else. Each must stand on its own and open on its hook in the first two seconds. Frame each with layers (look at a frame from inside it): the camera below, the part of the screen that matters above, and a closer look in a range of its own where one line is being talked about.",
    ),
    (
        "Frame the shorts again",
        "Look at a frame from inside every short in ai/suggestions.json and frame it again with layers, so the text that matters is readable on a phone and the camera is in. Change nothing else about them.",
    ),
    (
        "Chapters from what happened",
        "Rewrite the chapters of this stream from what happened in it. Read derived/index.md, and look at frames in derived/frames where the work seems to change. See the chapters with `aftercast chapter list`, then: add one wherever a new piece of work, topic or problem begins (`aftercast chapter add --at <recording seconds> \"title\"`), move one that starts early or late to the sentence where its topic begins (`aftercast chapter move <id> --at <seconds>`), and rename the vague ones (`aftercast chapter rename <id> \"title\"`). Titles say what was done, in under 50 characters. At most one about every five minutes, never closer than 10 seconds. Keep Starting Soon, Start and Ending. End with the list.",
    ),
    (
        "Titles and a description",
        "From what happened in this recording, suggest five titles (under 70 characters, no clickbait) and a description of three sentences. Change nothing.",
    ),
    (
        "Edit the whole recording",
        "Edit the whole recording: cut the retakes and false starts, keeping the later take.",
    ),
    (
        "Check the joins",
        "Read the joins of the cuts and tell me which may sound wrong.",
    ),
];

#[derive(Serialize, Deserialize, Clone)]
struct Prompt {
    id: String,
    title: String,
    text: String,
}

fn load_prompts(home: &Home) -> Vec<Prompt> {
    ac_post::read_json(&home.join(PROMPTS)).unwrap_or_else(|_| {
        let first = |(n, (title, text)): (usize, &(&str, &str))| Prompt {
            id: format!("first{n}"),
            title: (*title).into(),
            text: (*text).into(),
        };
        FIRST_PROMPTS.iter().enumerate().map(first).collect()
    })
}

async fn prompts(State(app): State<Arc<App>>) -> Json<Value> {
    Json(json!(load_prompts(&app.home)))
}

#[derive(Deserialize)]
struct PromptReq {
    /// Kept: with the id of one that is there it takes its place, else it is new.
    save: Option<Prompt>,
    remove: Option<String>,
    /// The first ones again, in place of all that is kept.
    #[serde(default)]
    reset: bool,
}

async fn set_prompts(State(app): State<Arc<App>>, Json(req): Json<PromptReq>) -> Api {
    let file = app.home.join(PROMPTS);
    if req.reset {
        let _ = fs::remove_file(&file);
        return Ok(prompts(State(app)).await);
    }
    let mut list = load_prompts(&app.home);
    if let Some(id) = req.remove {
        list.retain(|p| p.id != id);
    }
    if let Some(mut p) = req.save {
        p.title = p.title.trim().chars().take(60).collect();
        if p.title.is_empty() || p.text.trim().is_empty() {
            return Err(refuse("a prompt needs a name and its text"));
        }
        match list.iter_mut().find(|old| old.id == p.id) {
            Some(old) => *old = p,
            None => {
                p.id = ulid::Ulid::generate().to_string();
                list.insert(0, p);
            }
        }
    }
    ac_post::write_json(&file, &list).map_err(refuse)?;
    Ok(prompts(State(app)).await)
}

#[derive(Deserialize)]
struct OffsetReq {
    offset_ms: i64,
}

/// Every time on the video moved by the same amount: what calibrating against YouTube's
/// copy measures, set by hand.
async fn set_offset(State(app): State<Arc<App>>, Json(req): Json<OffsetReq>) -> Api {
    app.idle()?;
    let mut ctx = app.ctx().map_err(refuse)?;
    ctx.session.meta.anchors.vod_offset_ms = req.offset_ms.clamp(-600_000, 600_000);
    ctx.session.save().map_err(refuse)?;
    publish(State(app)).await
}

#[derive(Deserialize)]
struct ReadmeReq {
    text: String,
}

async fn set_readme(State(app): State<Arc<App>>, Json(req): Json<ReadmeReq>) -> Api {
    let ctx = app.ctx().map_err(refuse)?;
    ac_core::write_atomic(&ctx.session.readme(), &req.text).map_err(refuse)?;
    publish(State(app)).await
}

/// Sends the description to the stream's video on YouTube.
async fn push_description(State(app): State<Arc<App>>) -> Api {
    let (text, video, file, yt) = {
        let ctx = app.ctx().map_err(refuse)?;
        let text = published(&ctx)
            .map_err(refuse)?
            .description
            .map_err(refuse)?;
        let video = ctx.session.meta.video_id.clone();
        if video.is_empty() {
            return Err(refuse("this project has no video on YouTube"));
        }
        let clock = Arc::new(ac_core::time::Clock::new());
        let yt = crate::live::client(&ctx.home, &ctx.config, None, clock).map_err(refuse)?;
        (text, video, pushed_file(&ctx), yt)
    };
    yt.update_description(&video, &text, false)
        .await
        .map_err(refuse)?;
    if let Some(dir) = file.parent() {
        fs::create_dir_all(dir).map_err(refuse)?;
    }
    fs::write(&file, &text).map_err(refuse)?;
    publish(State(app)).await
}

pub(crate) fn load_videos(ctx: &Ctx) -> ac_render::Suggestions {
    let mut list =
        ac_post::read_json(&ctx.dir.join(VIDEOS)).unwrap_or_else(|_| ac_render::Suggestions {
            schema_version: 1,
            session: ctx.session.name(),
            generated_by: None,
            generated_at: None,
            items: Vec::new(),
        });
    ac_render::with_full(ctx, &mut list);
    ac_render::one_framing(&mut list);
    list
}

/// The first file of a rendered video (the video itself), when it was rendered.
fn rendered(dir: &Path) -> Option<(ac_render::Meta, PathBuf)> {
    let meta: ac_render::Meta = ac_post::read_json(&dir.join("meta.json")).ok()?;
    let file = dir.join(meta.outputs.first()?);
    file.exists().then_some((meta, file))
}

/// The videos cut from the recording, each checked as the renderer checks it (its ranges
/// moved to word edges and padded) and with where it stands: `new`, `exported`, or
/// `changed` since it was exported.
async fn videos(State(app): State<Arc<App>>) -> Api {
    let ctx = app.ctx().map_err(refuse)?;
    let list = load_videos(&ctx);
    let tl = match ac_render::Timeline::load(&ctx) {
        Ok(tl) => tl,
        Err(why) => return Ok(Json(json!({ "ready": false, "why": why, "items": [] }))),
    };
    let stale = ac_render::seq::made_stale(&ctx);
    // A video exported while the made one was behind carries what it was made from.
    let now = ac_render::seq::made_of(&ctx.dir);
    let timeline = ac_render::seq::added(&ctx);
    let modified = |p: PathBuf| fs::metadata(p).and_then(|m| m.modified()).ok();
    // When the made video in use was made; none: the recording has its own picture.
    let made = modified(ctx.derived("seq/picture.json"));
    let items: Vec<Value> = ac_render::check(&list, &ctx.session.name(), &tl, &ctx.config.render)
        .into_iter()
        .map(|c| {
            let dir = ac_render::out_dir(&ctx.dir, &c.item);
            let done = rendered(&dir);
            // Words fixed since: the captions it was exported with are no longer these.
            let said = |m: &ac_render::Meta| {
                !m.outputs.iter().any(|o| o == "captions.srt")
                    || fs::read_to_string(dir.join("captions.srt"))
                        .is_ok_and(|was| was == ac_render::captions_srt(&tl, &c.cuts))
            };
            let state = match &done {
                Some((m, _))
                    if json!(m.item) == json!(c.item)
                        && json!(m.ranges) == json!(c.cuts)
                        && said(m)
                        && (m.timeline.as_ref() == Some(&now)
                            || (!stale
                                && m.timeline == timeline
                                && made <= modified(dir.join("meta.json")))) =>
                {
                    "exported"
                }
                Some(_) => "changed",
                None => "new",
            };
            json!({
                "item": c.item,
                "cuts": c.cuts,
                "length": c.out_len(),
                "warnings": c.warnings,
                "errors": c.errors,
                "state": state,
                "folder": dir,
                "file": done.as_ref().map(|(_, f)| f),
                "thumb": dir.join("thumb.jpg").exists(),
            })
        })
        .collect();
    Ok(Json(json!({
        "ready": true,
        "stale": stale,
        "redraw": ac_render::seq::picture_stale(&ctx),
        "picture": ctx.shown().is_ok_and(|m| m.width > 0),
        "aspect": ctx
            .shown()
            .ok()
            .filter(|m| m.height > 0)
            .map(|m| f64::from(m.width) / f64::from(m.height)),
        "duration": tl.duration,
        "short_max_s": ctx.config.render.short_max_s,
        "by": list.generated_by,
        "items": items,
    })))
}

#[derive(Deserialize)]
struct BurnedReq {
    id: String,
}

/// What an export burns over the video `id`: its captions and the keys pressed, in the
/// video's own time, for the preview to show.
async fn video_burned(State(app): State<Arc<App>>, Query(req): Query<BurnedReq>) -> Api {
    let ctx = app.ctx().map_err(refuse)?;
    let tl = ac_render::Timeline::load(&ctx).map_err(refuse)?;
    let list = load_videos(&ctx);
    let c = ac_render::check(&list, &ctx.session.name(), &tl, &ctx.config.render)
        .into_iter()
        .find(|c| c.item.id == req.id)
        .ok_or_else(|| refuse(format!("no video {}", req.id)))?;
    Ok(Json(json!(ac_render::burned(&ctx, &c, &tl))))
}

#[derive(Deserialize)]
struct VideoReq {
    /// The video to keep: with an id it takes the place of the one that has it, without one
    /// it is new. Its slug follows its title.
    item: Option<ac_render::Item>,
    /// The id of a video to take away; its exported files go to `.trash/videos`.
    remove: Option<String>,
}

async fn set_video(State(app): State<Arc<App>>, Json(req): Json<VideoReq>) -> Api {
    let ctx = app.ctx().map_err(refuse)?;
    let mut list = load_videos(&ctx);
    if req.remove.as_deref() == Some(ac_render::FULL) {
        return Err(refuse("the full video is the project itself"));
    }
    if let Some(id) = req.remove {
        let Some(at) = list.items.iter().position(|i| i.id == id) else {
            return Err(refuse(format!("no video {id}")));
        };
        let gone = list.items.remove(at);
        let dir = ac_render::out_dir(&ctx.dir, &gone);
        if dir.exists() {
            let keep = ctx.dir.join(".trash/videos");
            fs::create_dir_all(&keep).map_err(refuse)?;
            let to = keep.join(dir.file_name().unwrap_or_default());
            let _ = fs::remove_dir_all(&to);
            fs::rename(&dir, &to).map_err(refuse)?;
        }
    }
    if let Some(mut item) = req.item {
        if item.title.trim().is_empty() {
            return Err(refuse("a video needs a title"));
        }
        let full = item.id == ac_render::FULL || item.kind == ac_render::Kind::Full;
        if full {
            // Its stretches are the edit's: what was cut from them, or put back, is an edit.
            (item.id, item.kind) = (ac_render::FULL.into(), ac_render::Kind::Full);
            let spans = |it: &mut dyn Iterator<Item = [f64; 2]>| edit::merge(it.collect());
            if let Some(plan) = ac_render::full_plan(&ctx) {
                let all = [[0.0, edit::duration(&ctx).map_err(refuse)?]];
                let was = edit::less(&all, &spans(&mut plan.iter().map(|s| [s.start, s.end])));
                let now = edit::less(
                    &all,
                    &spans(&mut item.ranges.iter().map(|r| [r.start, r.end])),
                );
                let (cut, back) = (edit::less(&now, &was), edit::less(&was, &now));
                if !cut.is_empty() {
                    edit::push(&ctx.dir, "Cut in Video", cut, edit::Kind::Cut).map_err(refuse)?;
                }
                if !back.is_empty() {
                    edit::push(&ctx.dir, "Put back in Video", back, edit::Kind::Restore)
                        .map_err(refuse)?;
                }
            }
        }
        let old = list.items.iter().position(|i| i.id == item.id);
        if old.is_none() {
            item.id = (1..)
                .map(|n| format!("{n:03}"))
                .find(|id| list.items.iter().all(|i| &i.id != id))
                .expect("an endless range");
        }
        let taken = |slug: &str| list.items.iter().any(|i| i.id != item.id && i.slug == slug);
        let mut base: String = ac_core::series::slugify(&item.title)
            .chars()
            .take(50)
            .collect();
        base = base.trim_matches('-').to_owned();
        if base.is_empty() {
            base = "video".into();
        }
        item.slug = (1..)
            .map(|n| {
                if n == 1 {
                    base.clone()
                } else {
                    format!("{base}-{n}")
                }
            })
            .find(|slug| !taken(slug))
            .expect("an endless range");
        match old {
            Some(at) => {
                // Its exported files follow it to the folder of its new name or kind.
                let (was, now) = (
                    ac_render::out_dir(&ctx.dir, &list.items[at]),
                    ac_render::out_dir(&ctx.dir, &item),
                );
                if was != now && was.exists() && !now.exists() {
                    if let Some(parent) = now.parent() {
                        fs::create_dir_all(parent).map_err(refuse)?;
                    }
                    fs::rename(&was, &now).map_err(refuse)?;
                }
                list.items[at] = item;
            }
            None => list.items.push(item),
        }
    }
    list.schema_version = 1;
    list.session = ctx.session.name();
    fs::create_dir_all(ctx.dir.join("ai")).map_err(refuse)?;
    ac_post::write_json(&ctx.dir.join(VIDEOS), &list).map_err(refuse)?;
    videos(State(app)).await
}

#[derive(Deserialize)]
struct VideosExportReq {
    /// Only these; none: every video that is new or changed.
    #[serde(default)]
    ids: Vec<String>,
}

/// How many videos are encoded at once.
// ponytail: fixed; a setting if a card allows fewer sessions or the filters starve.
const AT_ONCE: usize = 3;

/// Renders the videos, as `aftercast render` does, several at once. Asked again while it
/// runs, it takes the new ones into the same batch. One that fails does not stop the others.
async fn export_videos(State(app): State<Arc<App>>, Json(req): Json<VideosExportReq>) -> Api {
    let mut ids = req.ids;
    if ids.is_empty() {
        ids = load_videos(&app.ctx().map_err(refuse)?)
            .items
            .into_iter()
            .map(|i| i.id)
            .collect();
    }
    let add = |job: &mut Job, ids: &[String]| {
        for id in ids {
            if !job.batch.iter().any(|e| &e.id == id && e.open()) {
                job.batch.retain(|e| &e.id != id);
                job.batch.push(Entry::new(id));
            }
        }
    };
    {
        let mut job = app.job();
        if job.running && job.kind == "videos" && !job.closed {
            add(&mut job, &ids);
            return Ok(Json(json!(*job)));
        }
    }
    let worker = Arc::clone(&app);
    let (go, gate) = std::sync::mpsc::channel::<()>();
    let started = app.start("videos", move |_| {
        // The batch is filled in first.
        let _ = gate.recv();
        export_batch(&worker)
    })?;
    let mut job = app.job();
    add(&mut job, &ids);
    drop(go);
    let _ = started;
    Ok(Json(json!(*job)))
}

/// What a video is encoded from: what the timeline's clips play, and the made video where it
/// had to be made again. Shared by the videos made together, the last one removes its files.
type Made = Arc<(
    std::collections::HashMap<String, ac_render::seq::Media>,
    Option<ac_render::seq::Slices>,
)>;

/// Takes the batch's videos as they come. The pictures of all those waiting are made in one
/// go ([`prepare_videos`]), then they are encoded [`AT_ONCE`] at a time, while the pictures
/// of any asked for since are made.
fn export_batch(app: &Arc<App>) -> std::result::Result<(), String> {
    let ready: Mutex<VecDeque<(String, Made)>> = Mutex::default();
    let stopped = || app.stop.load(Ordering::Relaxed);
    std::thread::scope(|scope| {
        let mut preparing: Option<std::thread::ScopedJoinHandle<'_, ()>> = None;
        loop {
            if preparing.as_ref().is_some_and(|t| t.is_finished()) {
                preparing = None;
            }
            let mut queue = ready.lock().unwrap_or_else(PoisonError::into_inner);
            let mut job = app.job();
            if stopped() {
                queue.clear();
                for e in job
                    .batch
                    .iter_mut()
                    .filter(|e| e.state != "making" && e.open())
                {
                    e.state = "stopped";
                }
            }
            let waiting: Vec<String> = job
                .batch
                .iter()
                .filter(|e| e.state == "waiting")
                .map(|e| e.id.clone())
                .collect();
            if preparing.is_none() && !waiting.is_empty() {
                for e in job.batch.iter_mut().filter(|e| e.state == "waiting") {
                    e.state = "preparing";
                }
                let ready = &ready;
                preparing = Some(scope.spawn(move || {
                    let run = std::panic::AssertUnwindSafe(|| prepare_videos(app, &waiting));
                    let made = std::panic::catch_unwind(run).unwrap_or_else(|_| {
                        Err("it crashed: see the log in the project's derived/logs".into())
                    });
                    match made {
                        Ok(made) => ready
                            .lock()
                            .unwrap_or_else(PoisonError::into_inner)
                            .extend(waiting.into_iter().map(|id| (id, Arc::clone(&made)))),
                        Err(why) => {
                            for id in waiting {
                                ended(app, &id, Err(why.clone()));
                            }
                        }
                    }
                }));
            }
            let making = job.batch.iter().filter(|e| e.state == "making").count();
            if making < AT_ONCE
                && let Some((id, made)) = queue.pop_front()
            {
                if let Some(e) = job.batch.iter_mut().find(|e| e.id == id) {
                    e.state = "making";
                }
                scope.spawn(move || {
                    let run = std::panic::AssertUnwindSafe(|| export_one(app, &id, &made));
                    let done = std::panic::catch_unwind(run).unwrap_or_else(|_| {
                        Err("it crashed: see the log in the video's folder".into())
                    });
                    if let Some((_, Some(slices))) = Arc::into_inner(made) {
                        slices.remove();
                    }
                    ended(app, &id, done);
                });
            } else if preparing.is_none() && !job.batch.iter().any(Entry::open) {
                job.closed = true;
                break;
            }
            drop((job, queue));
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
    });
    let failed: Vec<String> = app
        .job()
        .batch
        .iter()
        .filter_map(|e| e.error.clone())
        .collect();
    if stopped() {
        Err(tool::STOPPED.into())
    } else if failed.is_empty() {
        Ok(())
    } else {
        Err(failed.join("\n"))
    }
}

/// Changes the batch's entry of `id`; the job's one bar is how far the whole batch is.
fn entry(app: &App, id: &str, change: impl FnOnce(&mut Entry)) {
    let mut job = app.job();
    if let Some(e) = job.batch.iter_mut().find(|e| e.id == id) {
        change(e);
    }
    let sum: f64 = job.batch.iter().map(|e| e.fraction).sum();
    job.fraction = sum / job.batch.len().max(1) as f64;
}

fn ended(app: &App, id: &str, done: std::result::Result<(), String>) {
    let stopped = app.stop.load(Ordering::Relaxed);
    entry(app, id, |e| {
        e.fraction = 1.0;
        e.state = match &done {
            Ok(()) => "done",
            Err(_) if stopped => "stopped",
            Err(_) => "failed",
        };
        e.error = done.err().filter(|_| !stopped);
    });
}

/// How much of a video's bar is its pictures, when they have to be made; the rest is its
/// encode.
const PICTURES: f64 = 0.5;

/// A made video that is small, or from before the timeline changed, is made again where
/// the videos `ids` cut from it, and nowhere else.
fn prepare_videos(app: &Arc<App>, ids: &[String]) -> std::result::Result<Made, String> {
    let mut ctx = app.ctx()?;
    ctx.stop = Some(Arc::clone(&app.stop));
    let (tell, mine) = (Arc::clone(app), ids.to_vec());
    ctx.on_progress = Some(Box::new(move |_, fraction| {
        for id in &mine {
            entry(&tell, id, |e| {
                e.fraction = e.fraction.max(fraction * PICTURES)
            });
        }
    }));
    crate::board_cmd::made_for(&app.home, &mut ctx, ids).map(Arc::new)
}

fn export_one(app: &Arc<App>, id: &str, made: &Made) -> std::result::Result<(), String> {
    let mut ctx = app.ctx()?;
    ctx.stop = Some(Arc::clone(&app.stop));
    let (tell, mine) = (Arc::clone(app), id.to_owned());
    let from = if made.1.is_some() { PICTURES } else { 0.0 };
    ctx.on_progress = Some(Box::new(move |_, fraction| {
        let at = from + (1.0 - from) * fraction;
        entry(&tell, &mine, |e| e.fraction = e.fraction.max(at));
    }));
    let opts = ac_render::Options {
        ids: vec![id.to_owned()],
        dry_run: false,
        force: false,
        // As the page's preview shows them: on the picture. (`aftercast render` goes by
        // `render.keys_overlay` and `render.captions`.)
        keys: config::KeysOverlay::Burn,
        captions: config::Captions::Burn,
        media: made.0.clone(),
        slices: made.1.clone(),
    };
    for (c, outcome) in ac_render::run(&mut ctx, &opts)? {
        if let ac_render::Outcome::Failed(why) = outcome {
            return Err(format!("{}: {why}", c.item.title));
        }
    }
    Ok(())
}

/// The recording as a copy the page can jump about in.
const PREVIEW: &str = "media/preview.mp4";

/// Whether a browser can seek in this file: an MP4 that is not fragmented. OBS writes
/// fragmented ones (they survive a crash), and a browser plays those only from the start.
fn seekable(path: &Path) -> bool {
    use std::io::{Read, Seek, SeekFrom};
    let mp4 = matches!(
        path.extension().and_then(|e| e.to_str()),
        Some("mp4" | "m4v" | "mov")
    );
    let Ok(mut f) = fs::File::open(path) else {
        return false;
    };
    let mut at = 0u64;
    // The boxes at the top: sound and picture (`mdat`) before any fragment (`moof`).
    for _ in 0..16 {
        let mut head = [0u8; 16];
        if f.seek(SeekFrom::Start(at)).is_err() || f.read_exact(&mut head).is_err() {
            break;
        }
        let size = match u32::from_be_bytes([head[0], head[1], head[2], head[3]]) {
            1 => u64::from_be_bytes(head[8..16].try_into().expect("8 bytes")),
            n => u64::from(n),
        };
        match &head[4..8] {
            b"moof" => return false,
            b"mdat" => return mp4,
            _ if size < 8 => break,
            _ => at += size,
        }
    }
    mp4
}

/// The file the page shows the picture from: the recording, or its copy; none: the copy
/// has to be made first.
fn picture(ctx: &Ctx) -> std::result::Result<Option<PathBuf>, String> {
    let master = ctx.shown_video()?;
    if seekable(&master) {
        return Ok(Some(master));
    }
    let copy = ctx.dir.join(PREVIEW);
    let changed = |p: &Path| fs::metadata(p).and_then(|m| m.modified()).ok();
    Ok((copy.exists() && changed(&copy) >= changed(&master)).then_some(copy))
}

/// Makes the copy the page can jump about in. Nothing is encoded again.
// ponytail: a second file as large as the recording; a small encoded proxy if disk matters.
async fn make_picture(State(app): State<Arc<App>>) -> Api {
    app.start("picture", |ctx| {
        if picture(ctx)?.is_some() {
            return Ok(());
        }
        let master = ctx.shown_video()?;
        let length = ctx.master()?.duration_s;
        let (part, copy) = (
            ctx.dir.join("media/preview.part.mp4"),
            ctx.dir.join(PREVIEW),
        );
        ctx.begin_task("picture", ctx.derived("logs/picture.log"));
        let args: Vec<std::ffi::OsString> = [
            "-i".into(),
            master.into_os_string(),
            "-map".into(),
            "0:v:0".into(),
            "-map".into(),
            "0:a:0?".into(),
            "-c".into(),
            "copy".into(),
            "-movflags".into(),
            "+faststart".into(),
            part.clone().into_os_string(),
        ]
        .into();
        let made = tool::ffmpeg(ctx, args, length);
        ctx.end();
        made?;
        fs::rename(&part, &copy).map_err(|e| e.to_string())
    })
}

/// The recording's picture, to look at: 409 while its copy has yet to be made, 404 for a
/// recording without a picture.
async fn video(State(app): State<Arc<App>>, headers: HeaderMap) -> Response {
    let Ok(ctx) = app.ctx() else {
        return StatusCode::NOT_FOUND.into_response();
    };
    if !ctx.shown().is_ok_and(|m| m.width > 0) {
        return StatusCode::NOT_FOUND.into_response();
    }
    match picture(&ctx) {
        Ok(Some(path)) => file(&path, &headers),
        Ok(None) => StatusCode::CONFLICT.into_response(),
        Err(e) => (StatusCode::NOT_FOUND, e).into_response(),
    }
}

/// A small copy of the picture to look through fast: every few frames one that stands by
/// itself, so that a place in it shows at once while the playhead is dragged.
const SCRUB: &str = "media/scrub.mp4";

/// The copies being made, and those that failed: not started twice.
static SCRUBS: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());

/// `/media/scrub`: the copy; 409 while it is being made, which the asking starts.
async fn scrub(State(app): State<Arc<App>>, headers: HeaderMap) -> Response {
    let Ok(ctx) = app.ctx() else {
        return StatusCode::NOT_FOUND.into_response();
    };
    // A made picture has a keyframe a second: it is its own copy to drag through.
    if ctx.master().is_ok_and(|m| m.width == 0) {
        return StatusCode::NOT_FOUND.into_response();
    }
    let copy = ctx.dir.join(SCRUB);
    if copy.exists() {
        return file(&copy, &headers);
    }
    let Some(from) = ctx
        .shown()
        .ok()
        .filter(|m| m.width > 0)
        .and(ctx.shown_video().ok())
    else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let mut making = SCRUBS.lock().unwrap_or_else(PoisonError::into_inner);
    if !making.contains(&copy) {
        making.push(copy.clone());
        // ponytail: outside the jobs, so that it does not hold them up for minutes; it has
        // no progress and no stop, and one that fails is not tried again until the editor
        // starts again. A job of its own if that is missed.
        std::thread::spawn(move || {
            let part = copy.with_extension("part.mp4");
            let made = std::process::Command::new("ffmpeg")
                .args(["-v", "error", "-y", "-i"])
                .arg(&from)
                .args(["-an", "-vf", "fps=15,scale=-2:360", "-c:v", "libx264"])
                .args([
                    "-preset",
                    "ultrafast",
                    "-tune",
                    "fastdecode",
                    "-g",
                    "3",
                    "-bf",
                    "0",
                ])
                .args([
                    "-crf",
                    "32",
                    "-pix_fmt",
                    "yuv420p",
                    "-movflags",
                    "+faststart",
                ])
                .arg(&part)
                .stdin(std::process::Stdio::null())
                .status()
                .is_ok_and(|s| s.success());
            if made && fs::rename(&part, &copy).is_ok() {
                SCRUBS
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .retain(|p| *p != copy);
            } else {
                let _ = fs::remove_file(&part);
            }
        });
    }
    StatusCode::CONFLICT.into_response()
}

/// A file of the exported video `id`: the video, or its thumbnail.
fn video_file(app: &App, id: &str, thumb: bool, headers: &HeaderMap) -> Response {
    let found = app.ctx().ok().and_then(|ctx| {
        let list = load_videos(&ctx);
        let dir = ac_render::out_dir(&ctx.dir, list.items.iter().find(|i| i.id == id)?);
        if thumb {
            Some(dir.join("thumb.jpg"))
        } else {
            rendered(&dir).map(|(_, file)| file)
        }
    });
    match found {
        Some(path) => file(&path, headers),
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

#[derive(Deserialize)]
struct OutReq {
    /// "sound", "video" (the whole one), "motion/<name>/<file>", or the id of a short.
    what: String,
    /// "play" opens it in the computer's own player, "folder" shows where it is.
    open: Option<String>,
}

/// An exported file: where it is and how large, opened when asked.
async fn exported(State(app): State<Arc<App>>, Json(req): Json<OutReq>) -> Api {
    let ctx = app.ctx().map_err(refuse)?;
    let made = |id: &str| {
        let list = load_videos(&ctx);
        let item = list.items.iter().find(|i| i.id == id)?;
        rendered(&ac_render::out_dir(&ctx.dir, item)).map(|(_, file)| file)
    };
    let when = |p: &PathBuf| p.metadata().and_then(|m| m.modified()).ok();
    let path = match req.what.as_str() {
        "sound" => Some(edit::out_path(&ctx)),
        // Made from the timeline, or cut from the recording: the later of the two.
        "video" => [Some(ac_render::seq::out_path(&ctx)), made("full")]
            .into_iter()
            .flatten()
            .filter(|p| p.is_file())
            .max_by_key(when),
        id => match id.strip_prefix("motion/") {
            Some(at) => motion::made(&app, at),
            None => made(id),
        },
    }
    .filter(|p| p.is_file())
    .ok_or_else(|| refuse("It is not exported yet"))?;
    match req.open.as_deref() {
        Some("play") => open::that_detached(&path).map_err(refuse)?,
        Some("folder") => {
            open::that_detached(path.parent().unwrap_or(&ctx.dir)).map_err(refuse)?;
        }
        _ => {}
    }
    let bytes = path.metadata().map_or(0, |m| m.len());
    Ok(Json(json!({ "path": path, "bytes": bytes })))
}

async fn video_out(
    State(app): State<Arc<App>>,
    axum::extract::Path(id): axum::extract::Path<String>,
    headers: HeaderMap,
) -> Response {
    video_file(&app, &id, false, &headers)
}

async fn video_thumb(
    State(app): State<Arc<App>>,
    axum::extract::Path(id): axum::extract::Path<String>,
    headers: HeaderMap,
) -> Response {
    video_file(&app, &id, true, &headers)
}

/// The projects (every episode of every series, streams too, newest first) and the series,
/// the current one first.
async fn projects(State(app): State<Arc<App>>) -> Api {
    let config = Config::load(&app.config_path).map_err(refuse)?;
    let state = ac_core::state::State::load(&app.home.state_file()).map_err(refuse)?;
    let list: Vec<Value> = Session::list(&app.home, &config)
        .into_iter()
        .rev()
        .map(|s| {
            let clips = Recordings::load(&s.recordings_file()).map_or(0, |r| r.files.len());
            let exported = fs::read_dir(s.dir.join("out")).is_ok_and(|mut d| d.next().is_some());
            json!({
                "name": s.name(),
                "title": s.meta.title_at_start,
                // The slug of its series, also for a project from before there were series.
                "series": state.series_of(&config, &s.meta.series).slug,
                "episode": s.meta.episode,
                "created": s.meta.created_at,
                "seconds": sessions_view::duration(&s.dir),
                "clips": clips,
                "lines": s.dir.join("derived/chunks.json").exists(),
                "cuts": edit::load(&s.dir).map_or(0, |c| c.ops.len()),
                "exported": exported,
                "stream": is_stream(&s),
                "live": s.meta.status == Status::Live,
                "recorded": s.meta.is_recording(),
                "touched": touched(&s.dir),
                "shorts": shorts(&s.dir),
                "cover": cover(&s.dir).is_some(),
                "prepared": s.dir.join("derived/index.md").exists(),
                "found": shelf::found(&s.dir),
                "failed": sessions_view::failed(&s.dir),
                "rehearsal": s.meta.is_rehearse(),
            })
        })
        .collect();
    let current = state.series_current(&config).slug;
    let mut all = state.series_list(&config);
    all.sort_by_key(|s| s.slug != current);
    let series: Vec<Value> = all
        .iter()
        .map(|s| {
            json!({
                "slug": s.slug, "name": s.name, "short": s.short, "next": s.next_episode,
                "colour": shelf::own(&app, &config, &s.slug).colour,
            })
        })
        .collect();
    let open = app
        .dir()
        .ok()
        .and_then(|d| Some(d.file_name()?.to_string_lossy().into_owned()));
    Ok(Json(
        json!({ "projects": list, "series": series, "open": open }),
    ))
}

/// When the edit of the project in `dir` last changed, in seconds since 1970.
fn touched(dir: &Path) -> u64 {
    EDIT_FILES
        .iter()
        .chain(&["session.toml"])
        .filter_map(|f| dir.join(f).metadata().ok()?.modified().ok())
        .filter_map(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .max()
        .unwrap_or(0)
}

/// How many shorts were cut from the project in `dir` and exported.
fn shorts(dir: &Path) -> usize {
    fs::read_dir(dir.join("out/shorts")).map_or(0, |d| {
        d.flatten()
            .filter(|e| rendered(&e.path()).is_some())
            .count()
    })
}

/// A still picture that stands for the project in `dir`: the thumbnail of a video made from
/// it, or what was on screen in the middle of the recording.
fn cover(dir: &Path) -> Option<PathBuf> {
    let folders = |p: &Path| -> Vec<PathBuf> {
        let mut all: Vec<_> = fs::read_dir(p)
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path())
            .collect();
        all.sort();
        all
    };
    let thumb = folders(&dir.join("out"))
        .iter()
        .flat_map(|kind| folders(kind))
        .map(|video| video.join("thumb.jpg"))
        .find(|t| t.is_file());
    thumb.or_else(|| {
        let mut frames = folders(&dir.join("derived/frames"));
        frames.retain(|f| f.extension().is_some_and(|x| x == "jpg"));
        (!frames.is_empty()).then(|| frames.swap_remove(frames.len() / 2))
    })
}

/// `/media/cover`: the open project's [`cover`].
async fn cover_file(State(app): State<Arc<App>>, headers: HeaderMap) -> Response {
    match app.dir().ok().and_then(|d| cover(&d)) {
        Some(path) => file(&path, &headers),
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

#[derive(Deserialize)]
struct NewReq {
    title: String,
    language: Option<String>,
    /// Slug of the series; none: the one used last.
    series: Option<String>,
    /// Name of a series to make for it, instead of `series`.
    new_series: Option<String>,
}

/// Makes an empty project and opens it.
async fn new_project(State(app): State<Arc<App>>, Json(req): Json<NewReq>) -> Api {
    app.idle()?;
    let title = req.title.trim();
    if title.is_empty() {
        return Err(refuse("a project needs a title"));
    }
    let language = match req.language.as_deref().map(str::trim) {
        Some(l) if !l.is_empty() => Some(language_code(l)?),
        _ => None,
    };
    let meta = project_cmd::Meta {
        title: Some(title.to_owned()),
        language,
        whisper_model: None,
    };
    let named = req.new_series.as_deref().map(str::trim).unwrap_or("");
    let series = if named.is_empty() {
        req.series.filter(|s| !s.is_empty())
    } else {
        let config = Config::load(&app.config_path).map_err(refuse)?;
        let path = app.home.state_file();
        let mut state = ac_core::state::State::load(&path).map_err(refuse)?;
        let made = state
            .series_add(&config, named, None, None)
            .map_err(refuse)?;
        state.save(&path).map_err(refuse)?;
        Some(made.slug)
    };
    let session = project_cmd::new(&app.home, &app.config_path, series.as_deref(), meta, &[])
        .map_err(refuse)?;
    app.set_dir(Some(session.dir));
    seed_edit(&app);
    project(State(app)).await
}

/// A project's folder by its name, as [`projects`] lists it.
fn project_dir(app: &App, name: &str) -> std::result::Result<PathBuf, (StatusCode, String)> {
    find_project(&app.home, &app.config_path, name)
}

fn find_project(
    home: &Home,
    config_path: &Path,
    name: &str,
) -> std::result::Result<PathBuf, (StatusCode, String)> {
    let config = Config::load(config_path).map_err(refuse)?;
    let session = Session::list(home, &config)
        .into_iter()
        .find(|s| s.name() == name)
        .ok_or_else(|| refuse(format!("no project {name}")))?;
    if session.meta.status == Status::Live {
        return Err(refuse(format!(
            "{name} is still live: end the stream first"
        )));
    }
    Ok(session.dir)
}

/// A recording (`aftercast record`) or a project of its own, with its files: chapters run on
/// the recording, pauses left out, as OBS wrote it. Files brought to a project have no end
/// noted, so its chapters are counted from the first file on.
fn recorded(ctx: &Ctx) -> bool {
    (ctx.session.meta.is_recording() || !is_stream(&ctx.session)) && !ctx.recordings.is_empty()
}

/// Chapters can be placed: on the recording, or on the VOD once YouTube said when it began.
fn timed(ctx: &Ctx) -> bool {
    recorded(ctx) || ctx.session.meta.anchors.yt_actual_start.is_some()
}

/// Seconds into the video for wall time `t`: the recording's for a recording, else the VOD's.
fn video_t(ctx: &Ctx, t: ac_core::time::Timestamp) -> Option<f64> {
    if recorded(ctx) {
        return ac_core::time::rec_t(&ctx.recordings, t);
    }
    let anchors = &ctx.session.meta.anchors;
    anchors
        .yt_actual_start
        .map(|start| ac_core::time::vod_t(t, start, anchors.vod_offset_ms))
}

/// A stream's session: its media are OBS recordings, not clips brought to a project.
fn is_stream(session: &Session) -> bool {
    session.meta.platform != "local"
}

const STREAM_CLIPS: &str = "a stream's recordings stay as they are: no clips to add or take out";

#[derive(Deserialize)]
struct OpenReq {
    /// None goes back to the list.
    name: Option<String>,
}

async fn open_project(State(app): State<Arc<App>>, Json(req): Json<OpenReq>) -> Api {
    app.idle()?;
    let dir = match req.name {
        Some(name) => Some(project_dir(&app, &name)?),
        None => None,
    };
    app.set_dir(dir);
    seed_edit(&app);
    follow_lines(&app);
    project(State(app)).await
}

/// A project opened: its transcript files follow its lines, should they not yet (lines from
/// before they did, or a pipeline run outside the editor). Left alone while the lines wait
/// to be found again.
fn follow_lines(app: &App) {
    if let Ok(mut ctx) = app.ctx()
        && !edit::chunks_stale(&ctx)
    {
        let _ = edit::transcript(&mut ctx);
    }
}

#[derive(Deserialize)]
struct DeleteReq {
    name: String,
}

/// Deletes a project's folder: everything in it, the clips added through the page too.
async fn delete_project(State(app): State<Arc<App>>, Json(req): Json<DeleteReq>) -> Api {
    app.idle()?;
    let dir = project_dir(&app, &req.name)?;
    let config = Config::load(&app.config_path).map_err(refuse)?;
    app.let_go(&req.name, &dir)?;
    Session::open(&dir)
        .and_then(|s| s.remove(&app.home, &config))
        .map_err(refuse)?;
    projects(State(app)).await
}

#[derive(Deserialize)]
struct ClipQuery {
    name: String,
}

/// Adds the audio file in the body to the project, after the clips it has: kept in the
/// project's `media/clips`. It is in the audio after the next Prepare.
async fn add_clip(State(app): State<Arc<App>>, Query(q): Query<ClipQuery>, body: Body) -> Api {
    app.idle()?;
    let ctx = app.ctx().map_err(refuse)?;
    if is_stream(&ctx.session) {
        return Err(refuse(STREAM_CLIPS));
    }
    let name: String = Path::new(&q.name)
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
        .chars()
        .map(|c| {
            if c.is_control() || r#"<>:"/\|?*"#.contains(c) {
                '_'
            } else {
                c
            }
        })
        .collect();
    if name.trim_matches(['.', ' ', '_']).is_empty() {
        return Err(refuse("the file has no name"));
    }
    let dir = ctx.media("clips");
    fs::create_dir_all(&dir).map_err(refuse)?;
    let path = (1..)
        .map(|n| match n {
            1 => dir.join(&name),
            n => dir.join(format!("{n} {name}")),
        })
        .find(|p| !p.exists())
        .expect("a free name");
    let write = async {
        let mut file = tokio::fs::File::create(&path).await?;
        let mut body = body;
        while let Some(frame) = body.frame().await {
            let frame = frame.map_err(std::io::Error::other)?;
            if let Some(data) = frame.data_ref() {
                file.write_all(data).await?;
            }
        }
        file.flush().await
    };
    let has = |info: &Value, kind: &str| {
        info["streams"].as_array().is_some_and(|a| {
            a.iter()
                .any(|s| s["codec_type"] == kind && s["disposition"]["attached_pic"] != 1)
        })
    };
    let fine = match write.await {
        Err(e) => Err(format!("{}: {e}", path.display())),
        Ok(()) => match tool::probe(&ctx, &path) {
            Ok(info) if has(&info, "video") => {
                Err("that file has a picture: the editor takes audio for now".to_owned())
            }
            Ok(info) if has(&info, "audio") => Ok(()),
            _ => Err(format!("{name} is not an audio file")),
        },
    };
    if let Err(e) = fine.and_then(|()| {
        project_cmd::add(&ctx.session, std::slice::from_ref(&path)).map_err(|e| e.to_string())
    }) {
        let _ = fs::remove_file(&path);
        return Err(refuse(e));
    }
    project(State(app)).await
}

#[derive(Deserialize)]
struct ClipRemove {
    /// Position among the project's clips, from 0.
    index: usize,
}

/// Takes a clip out of the project. Everything after it moves earlier, so it is refused
/// while the edit has anything in or after the clip.
async fn remove_clip(State(app): State<Arc<App>>, Json(req): Json<ClipRemove>) -> Api {
    app.idle()?;
    let ctx = app.ctx().map_err(refuse)?;
    if is_stream(&ctx.session) {
        return Err(refuse(STREAM_CLIPS));
    }
    let Some(clip) = ctx.recordings.get(req.index) else {
        return Err(refuse("no such clip"));
    };
    let joined = ctx.master().map(|m| m.files).unwrap_or_default();
    if let Some(at) = joined
        .iter()
        .find(|f| f.path == clip.path)
        .map(|f| f.offset_s)
    {
        let cuts = edit::load(&ctx.dir).map_err(refuse)?;
        if cuts.ops.iter().flat_map(|o| &o.ranges).any(|r| r[1] > at)
            || cuts.pause_overrides.iter().any(|o| o.at >= at)
            || marks(&ctx.dir).iter().any(|m| m.at >= at)
        {
            return Err(refuse(
                "the edit has cuts or marks in or after this clip: undo them first",
            ));
        }
    }
    let file = ctx.session.recordings_file();
    let mut all = Recordings::load(&file).map_err(refuse)?;
    all.files.retain(|r| r.path != clip.path);
    all.save(&file).map_err(refuse)?;
    // A file the page brought in goes with it; one added by path stays where it is.
    if Path::new(&clip.path).starts_with(ctx.media("clips")) {
        let _ = fs::remove_file(&clip.path);
    }
    project(State(app)).await
}

#[derive(Deserialize)]
struct HearReq {
    /// Source seconds.
    range: [f64; 2],
    /// For this once: another model, and where it runs.
    model: Option<String>,
    online: Option<bool>,
}

/// Hears a stretch again, as it is set up or with another model for this once.
async fn hear_again(State(app): State<Arc<App>>, Json(req): Json<HearReq>) -> Api {
    if req.model.as_deref().is_some_and(|m| !MODELS.contains(&m)) {
        return Err(refuse("no such model"));
    }
    if !(req.range[0] >= 0.0 && req.range[0] < req.range[1]) {
        return Err(refuse("a stretch runs from a second to a later one"));
    }
    app.start("hear", move |ctx| {
        if let Some(model) = req.model {
            ctx.session.meta.whisper_model = Some(model);
        }
        if let Some(online) = req.online {
            ctx.config.post.transcriber = if online {
                Transcriber::Groq
            } else {
                Transcriber::FasterWhisper
            };
            ctx.env = secret::tool_env(&ctx.config)?;
        }
        keeping_lines(ctx, |ctx| edit::rehear(ctx, req.range).map(drop))
    })
}

/// The talk with the assistant: `ai/assistant.json`.
const CHAT: &str = "ai/assistant.json";
/// The pictures sent in the talks.
const CHAT_PICTURES: &str = "ai/chat";
/// The skills the assistant works by, the same text Claude Code loads.
use crate::skills_cmd::{
    BOARD as BOARD_SKILL, CLIPS as CLIPS_SKILL, EDIT as SKILL, MOTION as MOTION_SKILL,
    MOTION_REFERENCES,
};
/// What Claude Code may use here: `aftercast` commands, reading, and writing in the
/// project's `ai` folder (the videos it suggests), nothing else.
const TOOLS: &str = "Bash,PowerShell,Read,Grep,Glob,Write,Edit";
const ALLOWED: &str =
    "Bash(aftercast *),PowerShell(aftercast *),Read,Grep,Glob,Write(ai/**),Edit(ai/**)";

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct Chat {
    /// Claude Code's session, so the next turn goes on from this one.
    session: Option<String>,
    turns: Vec<Turn>,
}

/// What the owner asked and what came of it.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct Turn {
    prompt: String,
    /// The pictures sent with it, by their names in [`CHAT_PICTURES`].
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pictures: Vec<String>,
    /// The stretch it was asked about, in source seconds.
    range: Option<[f64; 2]>,
    steps: Vec<Step>,
    reply: String,
    /// The edits it made, by id.
    ops: Vec<u32>,
    error: Option<String>,
    #[serde(default)]
    stopped: bool,
    cost_usd: Option<f64>,
}

/// One thing the assistant said (`say`) or ran (`run`) on the way.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Step {
    kind: String,
    text: String,
}

/// What a line of `claude -p --output-format stream-json` adds to the turn. Returns the
/// session id the line names.
fn heard(line: &str, turn: &mut Turn) -> Option<String> {
    let v: Value = serde_json::from_str(line).ok()?;
    let step = |kind: &str, text: &str| Step {
        kind: kind.into(),
        text: text.trim().into(),
    };
    match v["type"].as_str() {
        Some("assistant") => {
            for block in v["message"]["content"].as_array().into_iter().flatten() {
                let input = &block["input"];
                match block["type"].as_str() {
                    Some("text") => {
                        turn.steps
                            .push(step("say", block["text"].as_str().unwrap_or("")));
                    }
                    Some("tool_use") => turn.steps.push(match input["command"].as_str() {
                        Some(command) => step("run", command),
                        // Reading: the file's name says enough.
                        None => step(
                            "run",
                            &["file_path", "path", "pattern"]
                                .iter()
                                .find_map(|k| input[*k].as_str())
                                .map_or_else(
                                    || "read".to_owned(),
                                    |p| {
                                        let name = p.rsplit(['/', '\\']).next().unwrap_or(p);
                                        format!("read {name}")
                                    },
                                ),
                        ),
                    }),
                    _ => {}
                }
            }
            turn.steps.retain(|s| !s.text.is_empty());
        }
        Some("result") => {
            let text = v["result"].as_str().unwrap_or("").trim();
            // Its last words are the answer, not a step on the way.
            if turn
                .steps
                .last()
                .is_some_and(|s| s.kind == "say" && s.text == text)
            {
                turn.steps.pop();
            }
            turn.reply = text.to_owned();
            turn.cost_usd = v["total_cost_usd"].as_f64();
            if v["is_error"] == true {
                turn.error = Some(text.to_owned());
            }
        }
        _ => {}
    }
    v["session_id"].as_str().map(str::to_owned)
}

/// Earlier talks with Claude, one file each, named by when they were put away.
const CHATS: &str = "ai/chats";

/// Puts the talk away among the earlier ones, so that the next question starts a new one.
fn shelve(dir: &Path) -> std::result::Result<(), String> {
    let file = dir.join(CHAT);
    let Ok(talk) = ac_post::read_json::<Chat>(&file) else {
        return Ok(());
    };
    if talk.turns.is_empty() {
        return fs::remove_file(&file).map_err(|e| e.to_string());
    }
    let to = dir.join(CHATS);
    fs::create_dir_all(&to).map_err(|e| e.to_string())?;
    let name = format!("{}.json", ac_core::time::Timestamp::now().unix_ms());
    fs::rename(&file, to.join(name)).map_err(|e| e.to_string())
}

/// The earlier talks, the latest first: id, what was first asked, how many questions.
fn chats_of(dir: &Path) -> Vec<Value> {
    let mut ids: Vec<String> = fs::read_dir(dir.join(CHATS))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| Some(e.file_name().to_str()?.strip_suffix(".json")?.to_owned()))
        .collect();
    ids.sort();
    ids.into_iter()
        .rev()
        .filter_map(|id| {
            let talk: Chat =
                ac_post::read_json(&dir.join(CHATS).join(format!("{id}.json"))).ok()?;
            let first = talk.turns.first()?.prompt.clone();
            Some(json!({ "id": id, "title": first, "turns": talk.turns.len() }))
        })
        .collect()
}

async fn chats(State(app): State<Arc<App>>) -> Api {
    Ok(Json(json!(chats_of(&app.dir().map_err(refuse)?))))
}

#[derive(Deserialize)]
struct ChatsReq {
    /// Put the talk away and start a new one.
    #[serde(default)]
    new: bool,
    /// Go on with an earlier talk: the present one is put away.
    open: Option<String>,
    /// Take an earlier talk away (to `.trash/chats`).
    remove: Option<String>,
}

async fn set_chats(State(app): State<Arc<App>>, Json(req): Json<ChatsReq>) -> Api {
    let dir = app.dir().map_err(refuse)?;
    if app.turn().is_some() {
        return Err(refuse("Claude is at work: wait for it, or stop it"));
    }
    let file = |id: &str| {
        (!id.is_empty() && id.bytes().all(|b| b.is_ascii_digit()))
            .then(|| dir.join(CHATS).join(format!("{id}.json")))
            .filter(|p| p.exists())
            .ok_or_else(|| refuse("no such chat"))
    };
    if let Some(id) = &req.remove {
        let from = file(id)?;
        let to = dir.join(".trash/chats");
        fs::create_dir_all(&to).map_err(refuse)?;
        fs::rename(&from, to.join(format!("{id}.json"))).map_err(refuse)?;
    }
    if let Some(id) = &req.open {
        let from = file(id)?;
        shelve(&dir).map_err(refuse)?;
        fs::rename(&from, dir.join(CHAT)).map_err(refuse)?;
    } else if req.new {
        shelve(&dir).map_err(refuse)?;
    }
    Ok(Json(json!(chats_of(&dir))))
}

/// The talk so far, the turn in progress last, and whether Claude Code is there to ask.
async fn chat(State(app): State<Arc<App>>) -> Json<Value> {
    let mut turns = app
        .dir()
        .ok()
        .and_then(|d| ac_post::read_json::<Chat>(&d.join(CHAT)).ok())
        .unwrap_or_default()
        .turns;
    let live = app.turn().clone();
    let running = live.is_some();
    turns.extend(live);
    // How many edits there are now: the page shows the assistant's cuts as they come.
    let ops = app
        .dir()
        .ok()
        .and_then(|d| edit::load(&d).ok())
        .map_or(0, |c| c.ops.len());
    Json(json!({ "claude": app.claude(), "turns": turns, "running": running, "ops": ops }))
}

#[derive(Deserialize)]
struct AskVideo {
    id: String,
    at: f64,
    layer: Option<String>,
}

/// Where the owner is in the edit as they ask.
#[derive(Deserialize)]
struct Here {
    /// The playhead: second of the recording.
    at: f64,
    /// The same, as second of the edit.
    edit: f64,
    /// The clips picked on the timeline, by id.
    #[serde(default)]
    picked: Vec<String>,
}

/// [`Here`] in words: the time, the line that is said, the clips under the playhead (the
/// front one first) and the ones picked.
fn whereabouts(here: &Here, seq: &ac_render::seq::Sequence, lines: &[edit::Chunk]) -> String {
    let mut out = format!(
        "The playhead is at {{{{{}}}}} (source second {:.2}; the owner's player shows {}).",
        edit::clock(here.at),
        here.at,
        edit::clock(here.edit)
    );
    if let Some((n, c)) = (lines.iter().enumerate())
        .rfind(|(_, c)| c.start <= here.at && here.at < c.end && !c.is_noise())
    {
        out.push_str(&format!(
            " The line there is C{}: {}.",
            n + 1,
            c.text.trim()
        ));
    }
    let name = |c: &ac_render::seq::Clip| {
        let what = match (&c.asset, &c.file) {
            _ if !c.text.is_empty() => format!("the title {:?}", c.text),
            (_, Some(f)) => format!("file {f}"),
            (Some(a), _) => format!("asset {a}"),
            _ => "nothing".into(),
        };
        let label = if c.label.is_empty() { "" } else { ", " };
        format!(
            "`{}` on track {} ({:.2} to {:.2} s, {what}{label}{})",
            c.id, c.track, c.start, c.end, c.label
        )
    };
    let under: Vec<String> = seq
        .tracks
        .iter()
        .flat_map(|t| seq.clips.iter().filter(|c| c.track == t.id))
        .filter(|c| c.start <= here.at && here.at < c.end)
        .map(name)
        .collect();
    if !under.is_empty() {
        out.push_str(&format!(" Clips under it: {}.", under.join("; ")));
    }
    let picked: Vec<String> = seq
        .clips
        .iter()
        .filter(|c| here.picked.contains(&c.id))
        .map(name)
        .collect();
    if !picked.is_empty() {
        out.push_str(&format!(" Picked in the page: {}.", picked.join("; ")));
    }
    out.push_str(
        " \"This clip\" or \"here\" means the picked one, else the one under the playhead. \
         Say nothing of this when the ask is about something else.\n\n",
    );
    out
}

#[derive(Deserialize)]
struct AskReq {
    prompt: String,
    /// The times written in it, each with the second of the recording it stands for: the
    /// owner reads them off a player that shows the edited video.
    #[serde(default)]
    times: Vec<(String, f64)>,
    /// Pictures put in the ask, in base64.
    #[serde(default)]
    pictures: Vec<String>,
    range: Option<[f64; 2]>,
    /// The playhead and what is picked, always sent.
    here: Option<Here>,
    /// Asked from Videos: the video open there, the playhead in it, the layer in hand.
    video: Option<AskVideo>,
    /// Asked from Motion: the animation open there (`ai/motion/<name>`).
    motion: Option<String>,
    /// The playhead in it, in seconds.
    motion_at: Option<f64>,
    /// Asked from the storyboard: the assistant works by the board skill alone.
    #[serde(default)]
    board: bool,
    /// Which Claude: sonnet (when none is named), opus or haiku. Or `groq:<model>`, one of
    /// [`AGENT_MODELS`]: then Groq answers, with the tools of `agent`.
    model: Option<String>,
    /// Start a new talk: what was said before is forgotten (the edits stay).
    #[serde(default)]
    fresh: bool,
}

async fn ask(State(app): State<Arc<App>>, Json(req): Json<AskReq>) -> Api {
    match req.model.as_deref().and_then(|m| m.strip_prefix("groq:")) {
        Some(m) if !AGENT_MODELS.contains(&m) => return Err(refuse("no such model")),
        Some(_) if !req.pictures.is_empty() => {
            return Err(refuse("a Groq model cannot see pictures: choose Claude"));
        }
        Some(_) => {}
        None if app.claude().is_none() => {
            return Err(refuse(
                "Claude Code was not found on this computer: install it, or choose a Groq model",
            ));
        }
        None => {}
    }
    if req.prompt.trim().is_empty() && req.pictures.is_empty() {
        return Err(refuse("ask something"));
    }
    let pictures = pictures_of(&req.pictures).map_err(refuse)?;
    let dir = app.dir().map_err(refuse)?;
    if !dir.join("derived/chunks.json").exists() {
        return Err(refuse(
            "prepare the project first: there are no lines to edit yet",
        ));
    }
    let worker = Arc::clone(&app);
    app.start("assistant", move |ctx| {
        assistant(&worker, ctx, &req, &pictures)
    })
}

/// The pictures sent with an ask, as bytes and the ending of their files.
fn pictures_of(sent: &[String]) -> std::result::Result<Vec<(Vec<u8>, &'static str)>, String> {
    if sent.len() > 8 {
        return Err("at most 8 pictures at once".into());
    }
    let read = |data: &String| {
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(data)
            .map_err(|_| "a picture could not be read")?;
        let kind = match bytes.as_slice() {
            [0x89, b'P', b'N', b'G', ..] => "png",
            [0xff, 0xd8, 0xff, ..] => "jpg",
            [b'G', b'I', b'F', b'8', ..] => "gif",
            [
                b'R',
                b'I',
                b'F',
                b'F',
                _,
                _,
                _,
                _,
                b'W',
                b'E',
                b'B',
                b'P',
                ..,
            ] => "webp",
            _ => return Err("only PNG, JPEG, GIF and WebP pictures can be sent"),
        };
        Ok((bytes, kind))
    };
    (sent
        .iter()
        .map(read)
        .collect::<std::result::Result<_, &str>>())
    .map_err(Into::into)
}

/// A picture of the talk, for the page to show.
async fn chat_picture(
    State(app): State<Arc<App>>,
    axum::extract::Path(name): axum::extract::Path<String>,
    headers: HeaderMap,
) -> Response {
    let plain = name
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-');
    match app.dir() {
        Ok(dir) if plain && !name.contains("..") => {
            file(&dir.join(CHAT_PICTURES).join(name), &headers)
        }
        _ => StatusCode::NOT_FOUND.into_response(),
    }
}

/// How the assistant writes a time, so that the page can show it as the player does.
const TIMES: &str = "\n\nTimes: commands print and take times of the recording. The owner sees \
    the edited video, where cuts make every time earlier, so a time of the recording means \
    nothing to them. Write each time in your answer in double braces, as the time of the \
    recording: `{{12:05.4}}` or, in seconds, `{{725.4}}`. The page turns it into the time the \
    owner sees, and a press puts the playhead there. Never write a time of the recording \
    without the braces, and never work out a time of the edit yourself.";

/// One turn: Claude Code in the project folder until it answers. Its cuts are ordinary edits
/// (it runs `aftercast edit`), so the page shows them and each can be undone.
fn assistant(
    app: &App,
    ctx: &mut Ctx,
    req: &AskReq,
    pictures: &[(Vec<u8>, &'static str)],
) -> std::result::Result<(), String> {
    let file = ctx.dir.join(CHAT);
    if req.fresh {
        shelve(&ctx.dir)?;
    }
    let mut talk = ac_post::read_json::<Chat>(&file).unwrap_or_default();
    let ids = |dir: &Path| -> std::result::Result<Vec<u32>, String> {
        Ok(edit::load(dir)?.ops.iter().map(|o| o.id).collect())
    };
    let before = ids(&ctx.dir)?;
    let name = ctx.session.name();
    let mut prompt = String::new();
    if let Some([a, b]) = req.range {
        prompt = format!(
            "The owner selected {{{{{}}}}} to {{{{{}}}}} (source seconds {a:.2} to {b:.2}). \
             This is about that stretch only.\n\n",
            edit::clock(a),
            edit::clock(b)
        );
    }
    if let Some(v) = &req.video {
        prompt = format!(
            "The owner is in Video, looking at the video `{}`, {:.1} s into it{}. This is about \
             that video unless they say otherwise. Change it with `aftercast video` and look \
             at a frame of what you made before you report.\n\n",
            v.id,
            v.at,
            v.layer
                .as_deref()
                .map(|l| format!(", with the layer `{l}` in hand"))
                .unwrap_or_default()
        );
    }
    if let Some(m) = &req.motion {
        prompt = if m.is_empty() {
            "The owner is in Motion, which has no animation yet: this is for a new one.\n\n".into()
        } else {
            format!(
                "The owner is in Motion, looking at the animation `ai/motion/{m}`, {:.2} s into \
                 it. This is about it unless they say otherwise, and the times you give are \
                 minutes and seconds of the animation.\n\n",
                req.motion_at.unwrap_or(0.0)
            )
        };
    }
    if let Some(here) = req.here.as_ref().filter(|_| req.motion.is_none()) {
        let seq = ac_render::seq::load(&ctx.dir).unwrap_or_default();
        let lines = ac_post::read_json::<edit::Chunks>(&ctx.derived("chunks.json"));
        let lines = lines.map(|l| l.chunks).unwrap_or_default();
        prompt.push_str(&whereabouts(here, &seq, &lines));
    }
    if !req.times.is_empty() {
        prompt.push_str("The times the owner writes are the player's, of what it shows now:");
        for (t, at) in &req.times {
            let clock = edit::clock(*at);
            prompt.push_str(&format!(" {t} is {{{{{clock}}}}} (source second {at:.2});"));
        }
        prompt.push_str("\n\n");
    }
    let mut names = Vec::new();
    if !pictures.is_empty() {
        let to = ctx.dir.join(CHAT_PICTURES);
        fs::create_dir_all(&to).map_err(|e| e.to_string())?;
        prompt.push_str("The owner sent pictures with this. Read each one first:");
        let stamp = std::time::UNIX_EPOCH.elapsed().map_or(0, |d| d.as_millis());
        for (i, (bytes, kind)) in pictures.iter().enumerate() {
            let name = format!("{stamp}-{i}.{kind}");
            fs::write(to.join(&name), bytes).map_err(|e| e.to_string())?;
            prompt.push_str(&format!(" `{}`", to.join(&name).display()));
            names.push(name);
        }
        prompt.push_str("\n\n");
    }
    if req.motion.is_none() {
        prompt.push_str(
            "Write every time in your answer in double braces, `{{4:46.8}}`, as the recording \
             has it, whatever was done earlier in this talk. The owner sees it as their \
             player's time, so do not add which clock it is of.\n\n",
        );
    }
    prompt.push_str(req.prompt.trim());
    // The skill without its front matter, and where this run differs from a terminal.
    let body = |skill: &'static str| skill.splitn(3, "---").nth(2).unwrap_or(skill).trim();
    let (skill, clips) = (body(SKILL), body(CLIPS_SKILL));
    let motion_dir = ctx.home.join("state/skills/aftercast-motion");
    std::fs::create_dir_all(motion_dir.join("references")).map_err(|e| e.to_string())?;
    std::fs::write(motion_dir.join("SKILL.md"), MOTION_SKILL).map_err(|e| e.to_string())?;
    for (name, text) in MOTION_REFERENCES {
        std::fs::write(motion_dir.join("references").join(name), text)
            .map_err(|e| e.to_string())?;
    }
    let board_skill = ctx.home.join("state/skills/aftercast-board/SKILL.md");
    std::fs::create_dir_all(board_skill.parent().expect("has a parent"))
        .map_err(|e| e.to_string())?;
    std::fs::write(&board_skill, BOARD_SKILL).map_err(|e| e.to_string())?;
    // Motion graphics come in full only when asked from the Motion view; anywhere else the
    // assistant is told where the skill is, and reads it if the ask turns out to need it.
    let motion = if req.motion.is_some() {
        format!("\n\n{}", body(MOTION_SKILL))
    } else {
        String::new()
    };
    let refs = motion_dir.display();
    let system = if req.board {
        format!(
            "{}\n\n## In the editor\n\n\
             The owner started you from the aftercast editor, on the project `{name}`. Pass \
             `--session {name}` to every aftercast command. The timeline shows in the page as \
             you change it, and the owner moves, swaps and trims clips there. Only aftercast \
             commands, reading files and writing under `ai/` are allowed. Never render \
             without `--draft`. The motion skill, for an animation a scene needs, is \
             `{refs}/SKILL.md`.",
            body(BOARD_SKILL)
        )
    } else {
        format!(
            "{skill}\n\n{clips}{motion}\n\n## In the editor\n\n\
         The owner started you from the aftercast editor, on the project `{name}`. Pass \
         `--session {name}` to every aftercast command. The owner watches the edit in the \
         page: each cut shows there at once and can be undone there. Commands do not render \
         here and you never run `aftercast edit render`: the owner exports from the page. \
         Only aftercast commands and reading files are allowed. Do what was asked and no \
         more; a question is answered, not acted on. End with a short report in plain text \
         (no tables, no headings): what you cut and why, and what you left alone because you \
         were unsure, with chunk numbers and times. \
         When asked for shorts, clips or topic videos: you are in the project's folder and \
         there is no MCP here; keep the videos already in `ai/suggestions.json` unless told to \
         replace them, check with `aftercast render {name} --dry-run`, and never render: the \
         owner looks at each one in the page's Video view and exports from there. Report \
         them as a plain list (title, length, where it starts, why), no table. \
         Chapters of a stream are changed with `aftercast chapter --session {name}` \
         (`list`, `add --at <recording seconds> \"title\"`, `move <id> --at <seconds>`, \
         `rename <id> \"title\"`, `rm <id>`); the owner sends the description to YouTube \
         from the page, you never do. To see what was on screen, read the frames in \
         `derived/frames` (`derived/frames.json` says when each was taken). \
         Motion graphics (an animation, a promo, a logo reveal, animated text): the skill is \
         `{refs}/SKILL.md`, read it first if it is not above, and its `references/...` are in \
         `{refs}/references`. Each animation is a folder `ai/motion/<name>` (`aftercast motion \
         new ai/motion/<name> --project {name}` for one timed to this project's voice). Show \
         the storyboard and stop: the \
         owner approves it in the page's Motion view, which then tells you. Render only \
         `--draft` unless asked; the owner watches and exports from the Motion view. \
         Clips on the timeline (`ai/timeline.json`: pictures, overlays, sounds): \
         `aftercast board show` lists them. To put something else in a clip's place, find it \
         with `aftercast assets find --project \"words\"` and run `aftercast board swap \
         <clip id> <asset id>`: its times and place stay. The rest of it is in \
         `{board}`.",
            board = board_skill.display()
        )
    };
    let system = if req.motion.is_some() {
        system
    } else {
        system + TIMES
    };
    // The commands it runs are this very program, on this home and config.
    let exe = crate::cli_exe().map_err(|e| e.to_string())?;
    let mut path = vec![exe.parent().unwrap_or(Path::new(".")).to_path_buf()];
    path.extend(std::env::split_paths(
        &std::env::var_os("PATH").unwrap_or_default(),
    ));
    let path = std::env::join_paths(path).map_err(|e| e.to_string())?;
    let text = |p: &Path| p.to_string_lossy().into_owned();
    ctx.env = vec![
        ("PATH".into(), path.to_string_lossy().into_owned()),
        ("AFTERCAST_HOME".into(), text(ctx.home.root())),
        ("AFTERCAST_CONFIG".into(), text(&app.config_path)),
        (edit::NO_RENDER_ENV.into(), "1".into()),
    ];
    *app.turn() = Some(Turn {
        prompt: req.prompt.trim().to_owned(),
        pictures: names,
        range: req.range,
        ..Turn::default()
    });
    let dir = ctx.dir.clone();
    let mut session = None;
    ctx.begin_task("assistant", ctx.derived("logs/assistant.log"));
    let groq = req.model.as_deref().and_then(|m| m.strip_prefix("groq:"));
    let run = keeping_lines(ctx, |ctx| {
        let Some(model) = groq else {
            let mut args = vec![
                "-p".to_owned(),
                prompt,
                // Named every time: whatever the owner's own Claude Code is set to stays out of it.
                "--model".into(),
                match req.model.as_deref() {
                    Some(m @ ("opus" | "haiku")) => m.into(),
                    _ => "sonnet".into(),
                },
                "--output-format".into(),
                "stream-json".into(),
                "--verbose".into(),
                // The owner's own Claude Code setup (plugins, hooks, memory) stays out of it: the
                // same instructions and tools every time.
                "--safe-mode".into(),
                "--tools".into(),
                TOOLS.into(),
                "--allowedTools".into(),
                ALLOWED.into(),
                "--permission-mode".into(),
                "dontAsk".into(),
                "--append-system-prompt".into(),
                system,
            ];
            if let Some(id) = &talk.session {
                args.extend(["--resume".into(), id.clone()]);
            }
            return tool::run_lines_in(ctx, Some(&dir), "claude", &args, |line| {
                if let Some(turn) = app.turn().as_mut()
                    && let Some(id) = heard(line, turn)
                {
                    session = Some(id);
                }
            });
        };
        // Groq: what was asked and answered before is told again, the steps between are not.
        let past: Vec<(String, String)> = talk
            .turns
            .iter()
            .filter(|t| !t.reply.is_empty())
            .map(|t| (t.prompt.clone(), t.reply.clone()))
            .collect();
        // ponytail: one skill a question, picked by its words, since Groq's free allowance
        // has no room for both. Send both when the allowance is known to be large.
        let about_videos = req.video.is_some()
            || ["short", "clip", "video", "topic", "highlight"]
                .iter()
                .any(|w| req.prompt.to_lowercase().contains(w));
        let drop = if about_videos { skill } else { clips };
        let keys = keys(&ctx.config)?;
        let reply = agent::turn(
            &keys,
            model,
            &format!("{}\n\n{}", system.replacen(drop, "", 1), agent::NOTE),
            &past,
            &prompt,
            &dir,
            |args| {
                let mut out = String::new();
                let ran = tool::run_lines_in(ctx, Some(&dir), &exe.to_string_lossy(), args, |l| {
                    out.push_str(l);
                    out.push('\n');
                });
                if let Err(e) = ran {
                    out.push_str(&format!("failed: {e}"));
                }
                out
            },
            |kind: &str, text: &str| {
                if let Some(turn) = app.turn().as_mut() {
                    turn.steps.push(Step {
                        kind: kind.into(),
                        text: text.into(),
                    });
                }
            },
            || ctx.stopping(),
        )?;
        if let Some(turn) = app.turn().as_mut() {
            turn.reply = reply;
        }
        Ok(())
    });
    ctx.end();
    let mut turn = app.turn().take().unwrap_or_default();
    turn.ops = ids(&ctx.dir)?
        .into_iter()
        .filter(|id| !before.contains(id))
        .collect();
    match &run {
        Err(_) if ctx.stopping() => turn.stopped = true,
        Err(e) if turn.error.is_none() => turn.error = Some(e.clone()),
        _ => {}
    }
    talk.session = session.or(talk.session);
    talk.turns.push(turn);
    ac_post::write_json(&file, &talk)?;
    run
}

/// The switches of the pipeline, where every stage stands and the Groq keys (their last four
/// characters only).
async fn settings(State(app): State<Arc<App>>) -> Api {
    let ctx = app.ctx().map_err(refuse)?;
    let p = &ctx.config.post;
    let lines = ac_post::read_json::<edit::Chunks>(&ctx.derived("chunks.json")).ok();
    let cuts = edit::load(&ctx.dir).map_err(refuse)?;
    let keys: Vec<String> = keys(&ctx.config)
        .unwrap_or_default()
        .iter()
        .map(|k| {
            k.chars()
                .rev()
                .take(4)
                .collect::<Vec<_>>()
                .into_iter()
                .rev()
                .collect()
        })
        .collect();
    let (series, _) = ac_core::series::names(&app.home, &ctx.config, &ctx.session.meta.series);
    let (_, own) =
        SeriesPost::of(&app.home, &ctx.config, &ctx.session.meta.series).map_err(refuse)?;
    let stream = is_stream(&ctx.session);
    // Whether there is a picture to take frames of. Before the recording is taken in: a
    // stream has one, a project when a file of its is not sound alone by its name.
    let sound = |path: &str| {
        let ext = Path::new(path).extension().unwrap_or_default();
        ["mp3", "m4a", "wav", "flac", "opus", "ogg", "aac"]
            .iter()
            .any(|e| ext.eq_ignore_ascii_case(e))
    };
    let picture = ctx.master().map_or_else(
        |_| stream || ctx.recordings.iter().any(|r| !sound(&r.path)),
        |m| m.width > 0,
    );
    let steps: Vec<Value> = ac_post::steps(&ctx)
        .into_iter()
        .map(|(stage, state)| json!({ "name": stage.name(), "state": state }))
        .collect();
    Ok(Json(json!({
        "series": series,
        "stream": stream,
        "picture": picture,
        "steps": steps,
        "use_vod": p.use_vod,
        "frames": p.frames,
        "ocr": p.ocr,
        "first_edit": own.first_edit.unwrap_or(false),
        "clean": p.clean,
        "correct": p.correct,
        "emotion": p.emotion,
        "voice": p.voice,
        "online": p.transcriber == Transcriber::Groq,
        "model": ctx.whisper_model(),
        "models": MODELS,
        "online_models": &MODELS[..GROQ_MODELS],
        "text_model": p.groq_text_model,
        "text_models": TEXT_MODELS,
        "agent_models": AGENT_MODELS,
        "language": ctx.language(),
        "keys": keys,
        "pauses": { "max_s": cuts.pause_max_s, "speed": cuts.pause_speed },
        "loudness": cuts.loudness,
        "lines": lines.map(|l| json!({
            "count": l.chunks.len(),
            "model": l.model,
            "stale": edit::chunks_stale(&ctx),
        })),
    })))
}

#[derive(Deserialize)]
struct SettingsReq {
    clean: Option<bool>,
    correct: Option<bool>,
    emotion: Option<bool>,
    voice: Option<bool>,
    use_vod: Option<bool>,
    frames: Option<bool>,
    ocr: Option<bool>,
    /// Claude makes the first edit once a project of the series is prepared.
    first_edit: Option<bool>,
    online: Option<bool>,
    model: Option<String>,
    language: Option<String>,
    /// The Groq model that reads the transcript; empty: the local one.
    text_model: Option<String>,
}

async fn set_settings(State(app): State<Arc<App>>, Json(req): Json<SettingsReq>) -> Api {
    use config::Value::{Bool, Text};
    // What is chosen in a project is its series' choice: `aftercast.toml` stays as it is.
    let mut values: Vec<(&str, Option<config::Value>)> = [
        ("clean", req.clean),
        ("correct", req.correct),
        ("emotion", req.emotion),
        ("voice", req.voice),
        ("use_vod", req.use_vod),
        ("frames", req.frames),
        ("ocr", req.ocr),
        ("first_edit", req.first_edit),
    ]
    .into_iter()
    .filter_map(|(key, on)| Some((key, Some(Bool(on?)))))
    .collect();
    if let Some(online) = req.online {
        let name = if online { "groq" } else { "faster-whisper" };
        values.push(("transcriber", Some(Text(name.into()))));
    }
    if let Some(model) = req.text_model {
        if !model.is_empty() && !TEXT_MODELS.contains(&model.as_str()) {
            return Err(refuse(format!("no model {model}")));
        }
        values.push(("groq_text_model", Some(Text(model))));
    }
    // The model and the language are the series' too: a project that had its own follows
    // its series from here on.
    let mut session = Session::open(&app.dir().map_err(refuse)?).map_err(refuse)?;
    let own = (
        session.meta.whisper_model.take(),
        session.meta.language.take(),
    );
    if let Some(model) = req.model {
        if !MODELS.contains(&model.as_str()) {
            return Err(refuse(format!("no model {model}")));
        }
        values.push(("whisper_model", Some(Text(model))));
    } else {
        session.meta.whisper_model = own.0;
    }
    if let Some(language) = req.language {
        values.push(("language", Some(Text(language_code(&language)?))));
    } else {
        session.meta.language = own.1;
    }
    keep_for_series(&app, values)?;
    session.save().map_err(refuse)?;
    settings(State(app)).await
}

/// Writes what was chosen in the open project to its series' `post.toml`.
fn keep_for_series(
    app: &App,
    values: Vec<(&str, Option<config::Value>)>,
) -> std::result::Result<(), (StatusCode, String)> {
    if values.is_empty() {
        return Ok(());
    }
    let config = Config::load(&app.config_path).map_err(refuse)?;
    let session = Session::open(&app.dir().map_err(refuse)?).map_err(refuse)?;
    let (file, _) = SeriesPost::of(&app.home, &config, &session.meta.series).map_err(refuse)?;
    SeriesPost::save(&file, values).map_err(refuse)
}

/// A project with no edit yet starts with the pause rule and the loudness last chosen in
/// its series.
fn seed_edit(app: &App) {
    let Ok(ctx) = app.ctx() else { return };
    if ctx.dir.join(EDIT_FILES[0]).exists() {
        return;
    }
    let Ok((_, own)) = SeriesPost::of(&app.home, &ctx.config, &ctx.session.meta.series) else {
        return;
    };
    if own.pause_max_s.is_some() {
        let _ = edit::set_pauses(&ctx.dir, own.pause_max_s, own.pause_speed);
    }
    if own.loudness.is_some() {
        let _ = edit::set_loudness(&ctx.dir, own.loudness);
    }
}

/// A language as the transcriber takes it: a code like `hi`, or `auto`.
fn language_code(text: &str) -> std::result::Result<String, (StatusCode, String)> {
    let code = text.trim().to_lowercase();
    if code == "auto"
        || (2..=3).contains(&code.len()) && code.chars().all(|c| c.is_ascii_lowercase())
    {
        Ok(code)
    } else {
        Err(refuse("a language is a code like hi or en, or auto"))
    }
}

/// The Groq keys, one a line in the secret `post.groq_keys` names.
fn keys(config: &Config) -> std::result::Result<Vec<String>, String> {
    Ok(secret::resolve(&config.post.groq_keys)?
        .unwrap_or_default()
        .lines()
        .map(str::trim)
        .filter(|k| !k.is_empty())
        .map(str::to_owned)
        .collect())
}

#[derive(Deserialize)]
struct KeysReq {
    add: Option<String>,
    /// Position in the list, from 0.
    remove: Option<usize>,
}

async fn set_keys(State(app): State<Arc<App>>, Json(req): Json<KeysReq>) -> Api {
    let config = Config::load(&app.config_path).map_err(refuse)?;
    let Some(name) = config.post.groq_keys.strip_prefix("keyring:") else {
        return Err(refuse(
            "post.groq_keys is not kept in the keyring: change the keys where it points",
        ));
    };
    let mut all = keys(&config).map_err(refuse)?;
    if let Some(key) = req
        .add
        .map(|k| k.trim().to_owned())
        .filter(|k| !k.is_empty())
    {
        if key.contains(char::is_whitespace) {
            return Err(refuse("a key has no spaces: add them one at a time"));
        }
        if !all.contains(&key) {
            all.push(key);
        }
    }
    if let Some(i) = req.remove.filter(|i| *i < all.len()) {
        all.remove(i);
    }
    secret::store(name, &all.join("\n")).map_err(refuse)?;
    settings(State(app)).await
}

/// The speech as loudness, [`PEAKS_HZ`] bytes a second (0 to 255, square root of the peak
/// so quiet sounds show).
async fn peaks(State(app): State<Arc<App>>) -> Response {
    let read = || -> std::result::Result<Vec<u8>, String> {
        let path = app.ctx()?.speech();
        let bytes = fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        Ok(wav_peaks(&bytes, 16000 / PEAKS_HZ))
    };
    match read() {
        Ok(peaks) => ([(header::CONTENT_TYPE, "application/octet-stream")], peaks).into_response(),
        Err(e) => (StatusCode::NOT_FOUND, e).into_response(),
    }
}

/// The loudest sample of every `step` samples of a 16-bit mono WAV file.
fn wav_peaks(wav: &[u8], step: usize) -> Vec<u8> {
    // Chunks after the 12-byte RIFF header: four letters, a length, the data.
    let mut at = 12;
    let mut pcm: &[u8] = &[];
    while at + 8 <= wav.len() {
        let len = u32::from_le_bytes([wav[at + 4], wav[at + 5], wav[at + 6], wav[at + 7]]) as usize;
        let body = at + 8;
        if &wav[at..at + 4] == b"data" {
            pcm = &wav[body..wav.len().min(body.saturating_add(len))];
            break;
        }
        at = body.saturating_add(len + len % 2);
    }
    pcm.chunks(step * 2)
        .map(|block| {
            let peak = block
                .chunks_exact(2)
                .map(|s| i16::from_le_bytes([s[0], s[1]]).unsigned_abs())
                .max()
                .unwrap_or(0);
            ((f64::from(peak) / 32768.0).sqrt() * 255.0) as u8
        })
        .collect()
}

/// What the edit is cut from, for the page to play.
async fn audio(State(app): State<Arc<App>>, headers: HeaderMap) -> Response {
    let heard = app.ctx().and_then(|ctx| {
        let source = edit::source(&ctx)?;
        // A recording with a picture is gigabytes: the page plays the speech taken from it.
        let video = ctx.master()?.width > 0 && source == ctx.master_video()?;
        Ok(if video { ctx.speech() } else { source })
    });
    match heard {
        Ok(path) => file(&path, &headers),
        Err(e) => (StatusCode::NOT_FOUND, e).into_response(),
    }
}

/// The exported file.
async fn out_file(State(app): State<Arc<App>>, headers: HeaderMap) -> Response {
    match app.ctx() {
        Ok(ctx) => file(&edit::out_path(&ctx), &headers),
        Err(e) => (StatusCode::NOT_FOUND, e).into_response(),
    }
}

/// A media file, whole or the byte range asked for (a player seeks with ranges).
fn file(path: &Path, headers: &HeaderMap) -> Response {
    let Ok(mut f) = fs::File::open(path) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let total = f.metadata().map_or(0, |m| m.len());
    let kind = match path.extension().and_then(|e| e.to_str()) {
        Some("flac") => "audio/flac",
        Some("mp3") => "audio/mpeg",
        Some("m4a") => "audio/mp4",
        Some("mp4") => "video/mp4",
        Some("jpg" | "jpeg") => "image/jpeg",
        Some("wav") => "audio/wav",
        Some("ogg" | "opus") => "audio/ogg",
        Some("png") => "image/png",
        Some("gif") => "image/gif",
        Some("apng") => "image/apng",
        Some("svg") => "image/svg+xml",
        Some("webp") => "image/webp",
        Some("webm") => "video/webm",
        Some("mov") => "video/quicktime",
        Some("js" | "mjs") => "text/javascript",
        Some("css") => "text/css",
        Some("json") => "application/json",
        Some("ttf") => "font/ttf",
        Some("otf") => "font/otf",
        Some("woff2") => "font/woff2",
        _ => "application/octet-stream",
    };
    let range = headers
        .get(header::RANGE)
        .and_then(|h| h.to_str().ok())
        .and_then(|h| byte_range(h, total));
    let (from, to) = range.unwrap_or((0, total.saturating_sub(1)));
    // A player asks for "from here on" at every seek: answer a part, it asks for the next.
    let to = if range.is_some() {
        to.min(from + PART - 1)
    } else {
        to
    };
    let mut bytes = vec![0; (to + 1 - from).min(total) as usize];
    if f.seek(SeekFrom::Start(from)).is_err() || f.read_exact(&mut bytes).is_err() {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    }
    let mut response = Response::builder()
        .header(header::CONTENT_TYPE, kind)
        .header(header::ACCEPT_RANGES, "bytes")
        .header(header::CACHE_CONTROL, "no-store");
    if range.is_some() {
        response = response
            .status(StatusCode::PARTIAL_CONTENT)
            .header(header::CONTENT_RANGE, format!("bytes {from}-{to}/{total}"));
    }
    response.body(Body::from(bytes)).expect("a response")
}

/// `bytes=a-b` or `bytes=a-` as the first and last byte of a file of `total` bytes.
fn byte_range(header: &str, total: u64) -> Option<(u64, u64)> {
    let (a, b) = header.strip_prefix("bytes=")?.split_once('-')?;
    let last = total.checked_sub(1)?;
    let from: u64 = a.trim().parse().ok()?;
    let to = match b.trim() {
        "" => last,
        b => b.parse::<u64>().ok()?.min(last),
    };
    (from <= to).then_some((from, to))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ranges_and_peaks() {
        assert_eq!(byte_range("bytes=0-", 10), Some((0, 9)));
        assert_eq!(byte_range("bytes=4-99", 10), Some((4, 9)));
        assert_eq!(byte_range("bytes=12-", 10), None);
        assert_eq!(byte_range("lines=1-2", 10), None);
        // An ordinary MP4 can be jumped about in, a fragmented one cannot.
        let dir = tempfile::tempdir().unwrap();
        let boxed = |name: &str, boxes: &[&[u8; 4]]| {
            let path = dir.path().join(name);
            let bytes: Vec<u8> = boxes
                .iter()
                .flat_map(|b| [&[0, 0, 0, 8][..], &b[..]].concat())
                .collect();
            fs::write(&path, bytes).unwrap();
            path
        };
        assert!(seekable(&boxed("a.mp4", &[b"ftyp", b"moov", b"mdat"])));
        assert!(seekable(&boxed("b.mp4", &[b"ftyp", b"mdat", b"moov"])));
        assert!(!seekable(&boxed(
            "c.mp4",
            &[b"ftyp", b"moov", b"moof", b"mdat"]
        )));
        assert!(!seekable(&boxed("d.mkv", &[b"ftyp", b"moov", b"mdat"])));
        // A WAV with a chunk before the data: two blocks of two samples.
        let mut wav = b"RIFF\0\0\0\0WAVEfmt \x02\0\0\0\x01\0data\x08\0\0\0".to_vec();
        for s in [0i16, -8192, 100, 32767] {
            wav.extend(s.to_le_bytes());
        }
        assert_eq!(wav_peaks(&wav, 2), [127, 254]);
    }

    #[test]
    fn each_open_project_has_a_state_of_its_own() {
        let dir = tempfile::tempdir().unwrap();
        let home = Home::resolve(Some(dir.path().join("home"))).unwrap();
        home.init().unwrap();
        let desk = Desk::new(&home, &home.config_file());
        let ask = async |method: &str, uri: &str, body: Value, ours: bool| {
            let mut req = Request::builder()
                .method(method)
                .uri(uri)
                .header(header::CONTENT_TYPE, "application/json");
            if ours {
                req = req.header("x-aftercast", "1");
            }
            let res = desk
                .call(req.body(Body::from(body.to_string())).unwrap())
                .await;
            let status = res.status();
            let bytes = res.into_body().collect().await.unwrap().to_bytes();
            let value = serde_json::from_slice(&bytes)
                .unwrap_or_else(|_| json!(String::from_utf8_lossy(&bytes)));
            (status, value)
        };
        tokio::runtime::Runtime::new().unwrap().block_on(async {
            for title in ["One", "Two"] {
                let new = json!({ "title": title });
                let (status, said) = ask("POST", "/api/projects", new, true).await;
                assert_eq!(status, 200, "{said}");
            }
            let (_, list) = ask("GET", "/api/projects", Value::Null, false).await;
            let name = |i: usize| list["projects"][i]["name"].as_str().unwrap().to_owned();
            let (two, one) = (name(0), name(1));

            // Work in one leaves the other free.
            let state = desk.project(&one).unwrap();
            state.job().running = true;
            state.job().kind = "export".into();
            let job = async |p: &str| {
                let (_, v) = ask("GET", &format!("/p/{p}/api/job"), Value::Null, false).await;
                v["running"].clone()
            };
            assert_eq!(job(&one).await, true);
            assert_eq!(job(&two).await, false);
            assert_eq!(desk.busy(), [(one.clone(), busy("export"))]);

            // Not from another site, not to another project, not one that is not there.
            let undo = format!("/p/{two}/api/history");
            assert_eq!(ask("POST", &undo, json!({}), false).await.0, 403);
            let open = format!("/p/{two}/api/open");
            let other = json!({ "name": one });
            assert_eq!(ask("POST", &open, other.clone(), true).await.0, 404);
            assert_eq!(
                ask("GET", "/p/nope/api/job", Value::Null, false).await.0,
                400
            );

            // Deleted only once its work is done, and then its state is gone too.
            let gone = async || {
                ask("POST", "/api/projects/delete", other.clone(), true)
                    .await
                    .0
            };
            assert_eq!(gone().await, 409);
            state.job().running = false;
            assert_eq!(gone().await, 200);
            assert_eq!(desk.others_open(), [two]);
        });
    }

    #[test]
    fn only_pictures_are_taken_with_an_ask() {
        let b64 = |b: &[u8]| base64::engine::general_purpose::STANDARD.encode(b);
        let got = pictures_of(&[b64(b"\x89PNG...."), b64(b"RIFF1234WEBP")]).unwrap();
        assert_eq!((got[0].1, got[1].1), ("png", "webp"));
        assert!(pictures_of(&[b64(b"MZ\x90")]).is_err() && pictures_of(&["?".into()]).is_err());
    }

    #[test]
    fn the_assistant_works_beside_an_export() {
        let dir = tempfile::tempdir().unwrap();
        let home = Home::resolve(Some(dir.path().join("home"))).unwrap();
        home.init().unwrap();
        let project = dir.path().join("ep");
        fs::create_dir_all(project.join(".trash")).unwrap();
        let app = App::new(
            &home,
            &home.config_file(),
            Some(project.clone()),
            Claude::default(),
            Open::default(),
        );
        app.take("export").unwrap();
        app.take("assistant").unwrap();
        assert!(app.take("video").is_err());
        assert!(app.lines_free().is_ok() && app.edit_dir().is_err());
        app.job().running = false;
        assert!(app.take("hear").is_err() && app.take("video").is_ok());
        (app.job().running, app.asked().running) = (false, false);
        app.take("prepare").unwrap();
        assert!(app.take("assistant").is_err() && app.lines_free().is_err());

        // The owner corrects a word in the middle of a turn: three steps, in their order.
        let file = project.join(EDIT_FILES[0]);
        let write = |s: &str| fs::write(&file, s).unwrap();
        write("a");
        *app.turn_before() = app.before();
        write("ab");
        let before = app.before().unwrap();
        write("abc");
        app.changed(before);
        write("abcd");
        let turn = app.turn_before().take().unwrap();
        app.changed(turn);
        let steps: Vec<_> = (app.history(&project).undo.iter())
            .map(|s| s[0].as_ref().unwrap().to_vec())
            .collect();
        assert_eq!(steps, [b"a".to_vec(), b"ab".to_vec(), b"abc".to_vec()]);
    }

    #[test]
    fn the_assistant_is_told_what_is_at_the_playhead() {
        let seq = serde_json::from_value(json!({ "clips": [
            { "id": "p1", "track": "v1", "start": 10.0, "end": 14.0, "asset": 7, "label": "a door" },
            { "id": "p2", "track": "v1", "start": 14.0, "end": 20.0, "asset": 8 }
        ] }))
        .unwrap();
        let here = Here {
            at: 12.0,
            edit: 9.0,
            picked: vec!["p2".into()],
        };
        let said = whereabouts(&here, &seq, &[]);
        assert!(said.contains("source second 12.00"), "{said}");
        assert!(said.contains("under it: `p1` on track v1 (10.00 to 14.00 s, asset 7, a door)."));
        assert!(said.contains("Picked in the page: `p2`"));
    }

    #[test]
    fn a_turn_is_read_from_claudes_stream() {
        let mut turn = Turn::default();
        let lines = [
            r#"{"type":"system","subtype":"init","session_id":"s1"}"#,
            r#"{"type":"assistant","message":{"content":[{"type":"text","text":"Reading the lines."},{"type":"tool_use","name":"PowerShell","input":{"command":"aftercast edit text --session ep1"}}]}}"#,
            r#"{"type":"assistant","message":{"content":[{"type":"tool_use","name":"Read","input":{"file_path":"P:\\x\\.trash\\marks.json"}}]}}"#,
            "not json",
            r#"{"type":"assistant","message":{"content":[{"type":"text","text":"Cut C4, a retake."}]}}"#,
            r#"{"type":"result","is_error":false,"result":"Cut C4, a retake.","total_cost_usd":0.1,"session_id":"s1"}"#,
        ];
        let ids: Vec<_> = lines.iter().filter_map(|l| heard(l, &mut turn)).collect();
        assert_eq!(ids, ["s1", "s1"]);
        let step = |kind: &str, text: &str| Step {
            kind: kind.into(),
            text: text.into(),
        };
        assert_eq!(
            turn.steps,
            [
                step("say", "Reading the lines."),
                step("run", "aftercast edit text --session ep1"),
                step("run", "read marks.json"),
            ]
        );
        assert_eq!(turn.reply, "Cut C4, a retake.");
        assert!(turn.error.is_none());
    }
}
