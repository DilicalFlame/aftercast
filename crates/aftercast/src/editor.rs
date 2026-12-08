//! `aftercast editor`: the edit of a project as a page on this computer.
//!
//! The page is one file (`editor.html`) and talks to this server only. Nothing here keeps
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

use std::fs;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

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
use axum::response::{Html, IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use http_body_util::BodyExt;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::io::AsyncWriteExt;

use crate::error::{AppError, Result};
use crate::{project_cmd, secret, sessions_view};

const PAGE: &str = include_str!("editor.html");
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
/// A file to serve as the page in place of the built-in one, read at every request (for
/// working on the page without rebuilding).
const PAGE_ENV: &str = "AFTERCAST_EDITOR_PAGE";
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
    /// What `claude --version` says, when Claude Code is installed.
    claude: Option<String>,
    /// The assistant's turn in progress.
    turn: Mutex<Option<Turn>>,
    history: Mutex<History>,
}

/// The files the edit lives in: cuts and pause rules, marks, the lines, the spelling
/// findings. The transcript files are written from the lines, so they follow.
const EDIT_FILES: [&str; 4] = [
    ".trash/cuts.json",
    MARKS,
    "derived/chunks.json",
    "derived/spelling.json",
];
/// Steps kept to go back through.
const HISTORY_STEPS: usize = 100;
/// Requests that change the edit at once: what stood before is a step to go back to.
const EDITS: [&str; 8] = [
    "/api/cut",
    "/api/undo",
    "/api/mark",
    "/api/loudness",
    "/api/pauses",
    "/api/pause",
    "/api/spell",
    "/api/lines/undo",
];
/// Jobs that change it when they end.
const EDIT_JOBS: [&str; 4] = ["split", "hear", "spelling", "assistant"];

/// [`EDIT_FILES`] as they stand; none: no such file.
type Snap = [Option<Arc<Vec<u8>>>; 4];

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
}

type Api = std::result::Result<Json<Value>, (StatusCode, String)>;

fn refuse(e: impl ToString) -> (StatusCode, String) {
    (StatusCode::BAD_REQUEST, e.to_string())
}

impl App {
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

    /// Keeps `before` as a step to go back to, when the edit is no longer what it was.
    fn changed(&self, (dir, before): (PathBuf, Snap)) {
        let mut h = self.history(&dir);
        if before == snap(&dir) || h.undo.last() == Some(&before) {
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
        let job = self.job();
        if job.running {
            return Err((
                StatusCode::CONFLICT,
                format!("{} is still running: wait for it, or stop it", job.kind),
            ));
        }
        Ok(())
    }

    /// The open project's folder, for a change to its edit: refused while the assistant is
    /// at work on the same file.
    fn edit_dir(&self) -> std::result::Result<PathBuf, (StatusCode, String)> {
        let job = self.job();
        if job.running && job.kind == "assistant" {
            return Err((
                StatusCode::CONFLICT,
                "Claude is editing: wait for it, or stop it".into(),
            ));
        }
        drop(job);
        self.dir().map_err(refuse)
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

    /// Runs `work` as the one job; refused while another runs.
    fn start(
        self: &Arc<Self>,
        kind: &str,
        work: impl FnOnce(&mut Ctx) -> std::result::Result<(), String> + Send + 'static,
    ) -> Api {
        let mut job = self.job();
        if job.running {
            return Err((
                StatusCode::CONFLICT,
                format!("{} is still running", job.kind),
            ));
        }
        *job = Job {
            id: job.id + 1,
            kind: kind.to_owned(),
            running: true,
            ..Job::default()
        };
        let started = job.clone();
        drop(job);
        self.stop.store(false, Ordering::Relaxed);
        let app = Arc::clone(self);
        let before = (EDIT_JOBS.contains(&kind)).then(|| self.before()).flatten();
        std::thread::spawn(move || {
            let tell = Arc::clone(&app);
            let run = std::panic::AssertUnwindSafe(|| {
                let mut ctx = app.ctx()?;
                ctx.stop = Some(Arc::clone(&app.stop));
                ctx.on_progress = Some(Box::new(move |label, fraction| {
                    let mut job = tell.job();
                    if job.label != label {
                        let last = std::mem::replace(&mut job.label, label.to_owned());
                        if !last.is_empty() {
                            job.done.push(last);
                        }
                    }
                    job.fraction = fraction;
                }));
                work(&mut ctx)
            });
            let result = std::panic::catch_unwind(run).unwrap_or_else(|_| {
                Err("it crashed: see the log in the project's derived/logs".into())
            });
            if let Some(before) = before {
                app.changed(before);
            }
            let mut job = app.job();
            job.running = false;
            job.stopped = result.is_err() && app.stop.load(Ordering::Relaxed);
            if !job.stopped {
                job.fraction = 1.0;
                job.error = result.err();
            }
        });
        Ok(Json(json!(started)))
    }
}

/// Serves the editor until stopped: on the project `session` names, or with none on the
/// list of projects.
pub fn run(
    home: &Home,
    config_path: &Path,
    session: Option<&str>,
    port: u16,
    open: bool,
) -> Result<u8> {
    let config = Config::load(config_path)?;
    let dir = match session {
        Some(s) => Some(crate::session_dir(home, &config, Some(s))?),
        None => None,
    };
    let claude = std::process::Command::new("claude")
        .arg("--version")
        .stdin(std::process::Stdio::null())
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned());
    let place = dir.as_ref().map_or_else(
        || "the projects".to_owned(),
        |d: &PathBuf| d.display().to_string(),
    );
    let app = Arc::new(App {
        home: home.clone(),
        config_path: config_path.to_path_buf(),
        dir: Mutex::new(dir),
        job: Mutex::new(Job::default()),
        stop: Arc::new(AtomicBool::new(false)),
        claude,
        turn: Mutex::new(None),
        history: Mutex::new(History::default()),
    });
    follow_lines(&app);
    let router = Router::new()
        .route("/", get(page))
        .route("/api/projects", get(projects).post(new_project))
        .route("/api/projects/delete", post(delete_project))
        .route("/api/open", post(open_project))
        .route(
            "/api/clips",
            post(add_clip).layer(DefaultBodyLimit::disable()),
        )
        .route("/api/clips/remove", post(remove_clip))
        .route("/api/hear", post(hear_again))
        .route("/api/assistant", get(chat).post(ask))
        .route("/api/project", get(project))
        .route("/api/peaks", get(peaks))
        .route("/api/job", get(job))
        .route("/api/stop", post(stop))
        .route("/api/lines/undo", post(lines_undo))
        .route("/api/settings", get(settings).post(set_settings))
        .route("/api/keys", post(set_keys))
        .route("/api/cut", post(cut))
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
        .route("/api/export", post(export))
        .route("/font/{name}", get(font))
        .route("/media/audio", get(audio))
        .route("/media/out", get(out_file))
        .layer(middleware::from_fn_with_state(app.clone(), remember))
        .layer(middleware::from_fn(guard))
        .with_state(app.clone());
    tokio::runtime::Runtime::new()?.block_on(async {
        let listener = tokio::net::TcpListener::bind(("127.0.0.1", port))
            .await
            .map_err(|e| AppError::Usage(format!("port {port}: {e} (try --port)")))?;
        let url = format!("http://127.0.0.1:{}", listener.local_addr()?.port());
        println!("editor for {place}");
        println!("{url}  (Ctrl+C stops it)");
        if open && let Err(e) = open::that(&url) {
            println!("could not open a browser ({e}): open the address yourself");
        }
        axum::serve(listener, router).await?;
        Ok(ac_core::exit::OK)
    })
}

/// Only this computer's own pages may talk to the editor: the address must be local (a
/// page elsewhere cannot rebind a name to it), and a change needs a header that a page
/// from another site cannot send.
async fn guard(req: Request, next: Next) -> Response {
    let host = req
        .headers()
        .get(header::HOST)
        .and_then(|h| h.to_str().ok())
        .unwrap_or("");
    let name = host.rsplit_once(':').map_or(host, |(name, _)| name);
    let local = matches!(name, "127.0.0.1" | "localhost");
    let change = req.method() != Method::GET;
    if !local || (change && !req.headers().contains_key("x-aftercast")) {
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
    app.idle()?;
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

async fn page() -> Html<String> {
    Html(
        std::env::var_os(PAGE_ENV)
            .and_then(|p| fs::read_to_string(p).ok())
            .unwrap_or_else(|| PAGE.to_owned()),
    )
}

async fn font(axum::extract::Path(name): axum::extract::Path<String>) -> Response {
    let Some((_, bytes)) = FONTS.iter().find(|(file, _)| *file == name) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let head = [
        (header::CONTENT_TYPE, "font/woff2"),
        (header::CACHE_CONTROL, "max-age=31536000, immutable"),
    ];
    (head, *bytes).into_response()
}

async fn project(State(app): State<Arc<App>>) -> Api {
    state(&app).map(Json).map_err(refuse)
}

/// Everything the page shows of the edit. `ready` is false until the project has lines.
fn state(app: &App) -> std::result::Result<Value, String> {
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
    let removed = edit::removed(&cuts);
    let plan = edit::plan(&cuts, c, duration);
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
                "cut": gone((k.start + k.end) / 2.0),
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
            "duration": duration,
            "length": edit::length(&plan),
            "voice": ctx.config.post.clean && ctx.media("vocals.flac").exists(),
            "chunks": chunks,
            "removed": removed,
            "muted": edit::muted(&cuts),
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
    edit::push(&ctx.dir, req.why.trim(), ranges, req.kind).map_err(refuse)?;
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
    edit::set_pauses(&app.edit_dir()?, req.max_s, req.speed.filter(|s| *s > 1.0))
        .map_err(refuse)?;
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

async fn job(State(app): State<Arc<App>>) -> Json<Value> {
    Json(json!(*app.job()))
}

#[derive(Deserialize)]
struct SplitReq {
    chunk: usize,
}

/// Ends the running job where it is. Stages and tasks it finished stay finished, and the
/// lines heard so far are kept for the next run.
async fn stop(State(app): State<Arc<App>>) -> Json<Value> {
    if app.job().running {
        app.stop.store(true, Ordering::Relaxed);
    }
    Json(json!(*app.job()))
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
    app.idle()?;
    let dir = app.dir().map_err(refuse)?;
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
async fn spell_check(State(app): State<Arc<App>>) -> Api {
    app.start("spelling", spell::check)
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
    app.idle()?;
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
}

/// The pipeline (only the stages whose inputs changed run), then the lines.
async fn prepare(State(app): State<Arc<App>>, Json(req): Json<PrepareReq>) -> Api {
    app.start("prepare", move |ctx| {
        ac_post::run(ctx, &ac_post::Options::default())?;
        let redo = req.redo || edit::chunks_stale(ctx);
        keeping_lines(ctx, |ctx| {
            edit::chunks(ctx, redo)?;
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

async fn export(State(app): State<Arc<App>>) -> Api {
    app.start("export", |ctx| edit::render(ctx).map(drop))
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
            })
        })
        .collect();
    let current = state.series_current(&config).slug;
    let mut all = state.series_list(&config);
    all.sort_by_key(|s| s.slug != current);
    let series: Vec<Value> = all
        .iter()
        .map(|s| json!({ "slug": s.slug, "name": s.name }))
        .collect();
    let open = app
        .dir()
        .ok()
        .and_then(|d| Some(d.file_name()?.to_string_lossy().into_owned()));
    Ok(Json(
        json!({ "projects": list, "series": series, "open": open }),
    ))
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
    project(State(app)).await
}

/// A project's folder by its name, as [`projects`] lists it.
fn project_dir(app: &App, name: &str) -> std::result::Result<PathBuf, (StatusCode, String)> {
    let config = Config::load(&app.config_path).map_err(refuse)?;
    let session = Session::list(&app.home, &config)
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
    if app.dir().ok().as_ref() == Some(&dir) {
        app.set_dir(None);
    }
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
/// The skill the assistant works by, the same text Claude Code loads for `aftercast-edit`.
const SKILL: &str = include_str!("../../../.claude/skills/aftercast-edit/SKILL.md");
/// What Claude Code may use here: `aftercast` commands and reading, nothing else.
const TOOLS: &str = "Bash,PowerShell,Read,Grep,Glob";
const ALLOWED: &str = "Bash(aftercast *),PowerShell(aftercast *),Read,Grep,Glob";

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
    Json(json!({ "claude": app.claude, "turns": turns, "running": running, "ops": ops }))
}

#[derive(Deserialize)]
struct AskReq {
    prompt: String,
    range: Option<[f64; 2]>,
    /// Start a new talk: what was said before is forgotten (the edits stay).
    #[serde(default)]
    fresh: bool,
}

async fn ask(State(app): State<Arc<App>>, Json(req): Json<AskReq>) -> Api {
    if app.claude.is_none() {
        return Err(refuse(
            "Claude Code was not found on this computer: install it, then start the editor again",
        ));
    }
    if req.prompt.trim().is_empty() {
        return Err(refuse("ask something"));
    }
    let dir = app.dir().map_err(refuse)?;
    if !dir.join("derived/chunks.json").exists() {
        return Err(refuse(
            "prepare the project first: there are no lines to edit yet",
        ));
    }
    let worker = Arc::clone(&app);
    app.start("assistant", move |ctx| assistant(&worker, ctx, &req))
}

/// One turn: Claude Code in the project folder until it answers. Its cuts are ordinary edits
/// (it runs `aftercast edit`), so the page shows them and each can be undone.
fn assistant(app: &App, ctx: &mut Ctx, req: &AskReq) -> std::result::Result<(), String> {
    let file = ctx.dir.join(CHAT);
    let mut talk = ac_post::read_json::<Chat>(&file).unwrap_or_default();
    if req.fresh {
        talk = Chat::default();
    }
    let ids = |dir: &Path| -> std::result::Result<Vec<u32>, String> {
        Ok(edit::load(dir)?.ops.iter().map(|o| o.id).collect())
    };
    let before = ids(&ctx.dir)?;
    let name = ctx.session.name();
    let mut prompt = String::new();
    if let Some([a, b]) = req.range {
        prompt = format!(
            "The owner selected {} to {} of the recording (source seconds {a:.2} to {b:.2}). \
             This is about that stretch only.\n\n",
            edit::clock(a),
            edit::clock(b)
        );
    }
    prompt.push_str(req.prompt.trim());
    // The skill without its front matter, and where this run differs from a terminal.
    let skill = SKILL.splitn(3, "---").nth(2).unwrap_or(SKILL).trim();
    let system = format!(
        "{skill}\n\n## In the editor\n\n\
         The owner started you from the aftercast editor, on the project `{name}`. Pass \
         `--session {name}` to every aftercast command. The owner watches the edit in the \
         page: each cut shows there at once and can be undone there. Commands do not render \
         here and you never run `aftercast edit render`: the owner exports from the page. \
         Only aftercast commands and reading files are allowed. Do what was asked and no \
         more; a question is answered, not acted on. End with a short report in plain text \
         (no tables, no headings): what you cut and why, and what you left alone because you \
         were unsure, with chunk numbers and times."
    );
    // The commands it runs are this very program, on this home and config.
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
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
    let mut args = vec![
        "-p".to_owned(),
        prompt,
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
    *app.turn() = Some(Turn {
        prompt: req.prompt.trim().to_owned(),
        range: req.range,
        ..Turn::default()
    });
    let dir = ctx.dir.clone();
    let mut session = None;
    ctx.begin_task("assistant", ctx.derived("logs/assistant.log"));
    let run = keeping_lines(ctx, |ctx| {
        tool::run_lines_in(ctx, Some(&dir), "claude", &args, |line| {
            if let Some(turn) = app.turn().as_mut()
                && let Some(id) = heard(line, turn)
            {
                session = Some(id);
            }
        })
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

/// The switches of the pipeline, the stages' last runs and the Groq keys (their last four
/// characters only).
async fn settings(State(app): State<Arc<App>>) -> Api {
    let ctx = app.ctx().map_err(refuse)?;
    let p = &ctx.config.post;
    let stages: Value = fs::read_to_string(ctx.derived(".stages.json"))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_else(|| json!({}));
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
    Ok(Json(json!({
        "series": series,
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
        "language": ctx.language(),
        "keys": keys,
        "stages": stages,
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
    if !values.is_empty() {
        let config = Config::load(&app.config_path).map_err(refuse)?;
        let session = Session::open(&app.dir().map_err(refuse)?).map_err(refuse)?;
        let (file, _) = SeriesPost::of(&app.home, &config, &session.meta.series).map_err(refuse)?;
        SeriesPost::save(&file, values).map_err(refuse)?;
    }
    // The model and the language belong to the project.
    if req.model.is_some() || req.language.is_some() {
        let mut session = Session::open(&app.dir().map_err(refuse)?).map_err(refuse)?;
        if let Some(model) = req.model {
            if !MODELS.contains(&model.as_str()) {
                return Err(refuse(format!("no model {model}")));
            }
            session.meta.whisper_model = Some(model);
        }
        if let Some(language) = req.language {
            session.meta.language = Some(language_code(&language)?);
        }
        session.save().map_err(refuse)?;
    }
    settings(State(app)).await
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
        Some("wav") => "audio/wav",
        Some("ogg" | "opus") => "audio/ogg",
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
        // A WAV with a chunk before the data: two blocks of two samples.
        let mut wav = b"RIFF\0\0\0\0WAVEfmt \x02\0\0\0\x01\0data\x08\0\0\0".to_vec();
        for s in [0i16, -8192, 100, 32767] {
            wav.extend(s.to_le_bytes());
        }
        assert_eq!(wav_peaks(&wav, 2), [127, 254]);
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
