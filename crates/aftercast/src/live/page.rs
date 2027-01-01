//! The session as the desktop app sees it: the same view the TUI draws, as JSON on the overlay
//! server, behind the API token. The app sends its commands to `/api/command`.

use std::fs;
use std::hash::{Hash, Hasher};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use crate::view::{CheckState, KeysStatus, View};
use ac_core::Home;
use ac_core::command::Command;
use ac_core::time::Clock;
use axum::extract::{Query, Request, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::middleware::{Next, from_fn_with_state};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::{Value, json};
use tokio::sync::{mpsc, watch};

/// How long a request waits for something to change before it is answered anyway.
const WAIT: Duration = Duration::from_secs(25);
/// What goes to the page of the chat and of what happened.
const LATEST: usize = 200;

pub struct Desk {
    view: watch::Receiver<Option<Arc<View>>>,
    commands: mpsc::UnboundedSender<Command>,
    clock: Arc<Clock>,
    /// OBS's latest picture of the scene watched, as an image address.
    shot: Arc<Mutex<String>>,
    /// The scene whose pictures were asked for, and when OBS was last told so.
    watched: Mutex<Option<(String, Instant)>>,
    /// OBS's pictures, many a second; none with a pretend OBS.
    eye: Option<ac_obs::Eye>,
    /// Where OBS records.
    media: PathBuf,
}

impl Desk {
    pub fn new(
        view: watch::Receiver<Option<Arc<View>>>,
        commands: mpsc::UnboundedSender<Command>,
        clock: Arc<Clock>,
        shot: Arc<Mutex<String>>,
        eye: Option<ac_obs::Eye>,
        media: PathBuf,
    ) -> Self {
        Self {
            view,
            commands,
            clock,
            shot,
            watched: Mutex::default(),
            eye,
            media,
        }
    }
}

/// When the app last asked for something: an unstarted session nobody looks at ends itself.
static ASKED: Mutex<Option<Instant>> = Mutex::new(None);

/// How long ago the app last asked for something (never: since `since`).
pub fn idle(since: Instant) -> Duration {
    let asked = *ASKED.lock().unwrap_or_else(PoisonError::into_inner);
    asked.unwrap_or(since).elapsed()
}

pub fn router(home: &Home, desk: Desk) -> Router {
    let token = ac_server::token(&home.join("state/api-token")).unwrap_or_default();
    Router::new()
        .route("/live/view", get(view))
        .route("/live/plan", post(plan))
        .route("/live/readme", get(readme).post(set_readme))
        .route("/live/levels", get(levels))
        .route("/live/shot", get(shot))
        .route("/live/frame", get(frame))
        .route("/live/picture", get(picture).post(keep_picture))
        .route("/live/screens", get(screens))
        .route("/live/replay.json", get(replay))
        .route("/live/replay", get(replay_file))
        .layer(from_fn_with_state(Arc::new(token), known))
        .with_state(Arc::new(desk))
}

/// Only who can read the token file may look.
async fn known(State(token): State<Arc<String>>, req: Request, next: Next) -> Response {
    let given = req.headers().get(ac_server::TOKEN_HEADER);
    if token.is_empty() || given.is_none_or(|t| t.as_bytes() != token.as_bytes()) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    *ASKED.lock().unwrap_or_else(PoisonError::into_inner) = Some(Instant::now());
    next.run(req).await
}

#[derive(Deserialize)]
struct Since {
    /// The `rev` of the view the page has.
    #[serde(default)]
    since: String,
}

/// The session, as soon as it differs from the one the page has.
async fn view(State(desk): State<Arc<Desk>>, Query(q): Query<Since>) -> Response {
    let mut rx = desk.view.clone();
    let until = tokio::time::Instant::now() + WAIT;
    loop {
        let body = rx.borrow_and_update().as_deref().map(shown);
        if let Some(mut body) = body {
            let mut hash = std::hash::DefaultHasher::new();
            body.to_string().hash(&mut hash);
            let rev = format!("{:x}", hash.finish());
            if rev != q.since || tokio::time::Instant::now() >= until {
                body["rev"] = rev.into();
                // These move all the time: no news of their own.
                body["now"] = json!(desk.clock.now_ts());
                body["rec_s"] = json!(rx.borrow().as_ref().map(|v| v.rec_s));
                return Json(body).into_response();
            }
        }
        match tokio::time::timeout_at(until, rx.changed()).await {
            Ok(Err(_)) => return StatusCode::GONE.into_response(),
            Err(_) if rx.borrow().is_none() => {
                return StatusCode::SERVICE_UNAVAILABLE.into_response();
            }
            _ => {}
        }
    }
}

/// The chapters planned for a recording, one a line (the TUI reads the same file).
fn outline(v: &View) -> PathBuf {
    v.readme.with_file_name("outline.md")
}

#[derive(Deserialize)]
struct Text {
    text: String,
}

async fn plan(State(desk): State<Arc<Desk>>, Json(p): Json<Text>) -> Response {
    let path = desk.view.borrow().as_deref().map(outline);
    write(&desk, path, &p.text)
}

/// The description as it is written.
async fn readme(State(desk): State<Arc<Desk>>) -> Response {
    let path = desk.view.borrow().as_ref().map(|v| v.readme.clone());
    match path.map(fs::read_to_string) {
        Some(Ok(text)) => Json(json!({ "text": text })).into_response(),
        _ => StatusCode::NOT_FOUND.into_response(),
    }
}

async fn set_readme(State(desk): State<Arc<Desk>>, Json(p): Json<Text>) -> Response {
    let path = desk.view.borrow().as_ref().map(|v| v.readme.clone());
    write(&desk, path, &p.text)
}

fn write(desk: &Desk, path: Option<PathBuf>, text: &str) -> Response {
    let Some(path) = path else {
        return StatusCode::NOT_FOUND.into_response();
    };
    match ac_core::write_atomic(&path, text) {
        Ok(()) => {
            // The view is made anew from the file.
            let _ = desk.commands.send(Command::Render);
            Json(json!({})).into_response()
        }
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}

/// What the page shows of the session.
fn shown(v: &View) -> Value {
    let c = &v.config;
    let last = |n: usize| n.saturating_sub(LATEST);
    let checks: Vec<Value> = v
        .preflight
        .iter()
        .map(|c| {
            let state = match c.state {
                CheckState::Ok => "ok",
                CheckState::Fail => "fail",
                CheckState::Pending => "wait",
            };
            json!({ "label": c.label, "state": state, "detail": c.detail, "fix": c.fix })
        })
        .collect();
    let series: Vec<Value> = v
        .series
        .all
        .iter()
        .map(|s| json!({ "slug": s.slug, "name": s.name, "short": s.short }))
        .collect();
    let overlays: Vec<Value> = ac_server::OVERLAYS
        .iter()
        .map(|o| json!({ "name": o, "on": !v.overlays_off.contains(*o) }))
        .collect();
    json!({
        "kind": if v.samples { "overlays" } else if v.rehearse { "rehearse" } else if v.meta.is_recording() { "record" } else { "live" },
        "session": v.session,
        "begun": v.begun,
        "fresh": v.fresh,
        "title": if v.title.is_empty() { v.meta.title_at_start.clone().unwrap_or_default() } else { v.title.clone() },
        "episode": v.meta.episode,
        "video_id": v.meta.video_id,
        "series": {
            "slug": v.series.slug, "name": v.series.name, "short": v.series.short,
            "episodes": v.series.episodes, "aired_s": v.series.aired_s, "all": series,
        },
        "anchors": v.meta.anchors,
        "live_since": v.meta.anchors.yt_actual_start,
        "starting_since": v.starting_since,
        "ending_at": v.ending_at,
        "obs": *v.obs,
        "editing": { "scene": *v.obs_scene, "source": *v.obs_source },
        "port": c.overlay.port,
        "scenes": {
            "main": c.obs.scenes.main, "brb": c.obs.scenes.brb, "privacy": c.obs.scenes.privacy,
            "starting": c.obs.scenes.starting, "ending": c.obs.scenes.ending,
        },
        "overlays": overlays,
        "checks": checks,
        "youtube": v.youtube.as_ref().map(|y| json!({
            "life": y.life_cycle, "privacy": y.privacy, "latency": y.latency, "dvr": y.dvr,
            "stream": y.stream, "health": y.health, "resolution": y.resolution,
            "frame_rate": y.frame_rate, "issues": y.issues, "scheduled": y.scheduled_start,
        })),
        "viewers": v.viewers,
        "most_viewers": v.most_viewers,
        "quota": v.quota_remaining,
        "chat": v.chat.iter().skip(last(v.chat.len())).collect::<Vec<_>>(),
        "state": v.state,
        "log": v.state.log.iter().skip(last(v.state.log.len())).collect::<Vec<_>>(),
        "chapters": v.chapters,
        "description": v.description.as_ref().map(|d| &d.text),
        "readme": v.readme,
        "render_error": v.render_error,
        "pending_title": v.pending_title,
        "notice": v.notice,
        "latency": { "s": v.latency_s, "running": v.latency_running },
        "keys": match v.keys {
            KeysStatus::Off => "off",
            KeysStatus::Starting => "starting",
            KeysStatus::On => "on",
            KeysStatus::Error => "error",
        },
        "typing": v.keys_per_min,
        "rec": v.rec,
        "outline": fs::read_to_string(outline(v)).unwrap_or_default(),
        "record": { "retake_s": c.record.retake_s, "countdown_s": c.record.countdown_s, "silent_mic_s": c.record.silent_mic_s },
        "end_screen_s": c.stream.end_screen_s,
        "starting_screen": c.stream.starting_screen,
    })
}

/// How loud each input is now, in dB, while the page has the meters on.
async fn levels(State(desk): State<Arc<Desk>>) -> Json<Value> {
    let view = desk.view.borrow();
    let levels = view
        .as_ref()
        .and_then(|v| Some(v.levels.lock().ok()?.clone()));
    Json(json!(levels.unwrap_or_default()))
}

#[derive(Deserialize)]
struct Scene {
    scene: String,
    /// What is see-through stays so (for a source that is laid over others).
    #[serde(default)]
    clear: bool,
}

/// OBS's picture of a scene or a source. Asking keeps OBS making new ones for a few seconds.
async fn shot(State(desk): State<Arc<Desk>>, Query(q): Query<Scene>) -> Response {
    let mut watched = desk.watched.lock().unwrap_or_else(PoisonError::into_inner);
    let told = watched
        .as_ref()
        .is_some_and(|(s, at)| *s == q.scene && at.elapsed() < Duration::from_secs(4));
    if !told {
        // Another scene's picture is not this one's.
        if watched.as_ref().is_some_and(|(s, _)| *s != q.scene)
            && let Ok(mut slot) = desk.shot.lock()
        {
            slot.clear();
        }
        let _ = desk.commands.send(Command::WatchShot {
            scene: q.scene.clone(),
            clear: q.clear,
        });
        *watched = Some((q.scene, Instant::now()));
    }
    let image = desk.shot.lock().map(|g| g.clone()).unwrap_or_default();
    ([(header::CACHE_CONTROL, "no-store")], image).into_response()
}

#[derive(Deserialize)]
struct Of {
    /// A scene or a source.
    of: String,
    #[serde(default)]
    width: Option<u32>,
}

#[derive(Deserialize)]
struct KeepAs {
    of: String,
    path: PathBuf,
}

async fn looked(desk: &Desk, of: &str, width: Option<u32>) -> Result<Vec<u8>, Response> {
    let no = |why: String| (StatusCode::SERVICE_UNAVAILABLE, why).into_response();
    let Some(eye) = &desk.eye else {
        return Err(no("OBS is not open".into()));
    };
    let asked = tokio::time::timeout(Duration::from_secs(5), eye.look(of, width)).await;
    asked
        .unwrap_or_else(|_| Err("OBS did not answer".into()))
        .map_err(no)
}

/// One picture of a scene that is edited, small and now. The page asks for the next as soon as it
/// has this one, so it gets as many a second as this computer makes.
async fn frame(State(desk): State<Arc<Desk>>, Query(q): Query<Of>) -> Response {
    let width = q.width.unwrap_or(1280).clamp(64, 1920);
    match looked(&desk, &q.of, Some(width)).await {
        Ok(bytes) => ([(header::CONTENT_TYPE, "image/jpeg")], bytes).into_response(),
        Err(no) => no,
    }
}

/// The picture of a scene or a source as large as it is.
async fn picture(State(desk): State<Arc<Desk>>, Query(q): Query<Of>) -> Response {
    match looked(&desk, &q.of, None).await {
        Ok(bytes) => ([(header::CONTENT_TYPE, "image/png")], bytes).into_response(),
        Err(no) => no,
    }
}

/// The same, as a file.
async fn keep_picture(State(desk): State<Arc<Desk>>, Json(k): Json<KeepAs>) -> Response {
    let bytes = match looked(&desk, &k.of, None).await {
        Ok(bytes) => bytes,
        Err(no) => return no,
    };
    match tokio::fs::write(&k.path, bytes).await {
        Ok(()) => Json(json!({})).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}

/// The screens a picture can fill.
async fn screens(State(desk): State<Arc<Desk>>) -> Response {
    match &desk.eye {
        Some(eye) => match eye.screens().await {
            Ok(all) => Json(json!(all)).into_response(),
            Err(e) => (StatusCode::SERVICE_UNAVAILABLE, e).into_response(),
        },
        None => Json(json!([])).into_response(),
    }
}

/// The recording being made, to go back in it.
async fn replay(State(desk): State<Arc<Desk>>) -> Response {
    ac_server::dvr::index_of(desk.media.clone()).await
}

async fn replay_file(State(desk): State<Arc<Desk>>, headers: HeaderMap) -> Response {
    ac_server::dvr::file_of(desk.media.clone(), headers).await
}
