//! The Motion view: a project's animations (`ai/motion/<name>/`, made by `aftercast motion`)
//! in the editor. Their pages are served to a sandboxed frame that the view drives by
//! message, so a page can neither reach the editor's API nor read the project; the owner's
//! notes pinned on frames are kept beside the page; boards and renders run as the job.

use std::fs;
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::{Duration, UNIX_EPOCH};

use axum::extract::{Path as UrlPath, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::{Value, json};

use super::{Api, App, file, refuse};

pub fn routes() -> Router<Arc<App>> {
    Router::new()
        .route("/api/motion", get(list))
        .route("/api/motion/notes", post(set_notes))
        .route("/api/motion/run", post(run))
        .route("/api/motion/new", post(begin))
        .route("/motion/{name}/{*path}", get(serve))
}

/// Added to a page as it is served: it reports its length, size and beats, and draws the
/// frame it is sent. Any page keeping the contract works, the kit's or not.
const SHIM: &str = r#"<script>(() => {
  const up = m => parent.postMessage(m, "*");
  addEventListener("error", e => up({ error: e.message }));
  Promise.resolve(window.ready).then(
    () => up({ ready: true, size: window.SIZE, total: window.TOTAL, events: window.EVENTS || [] }),
    e => up({ error: String(e) }));
  addEventListener("message", e => { if (typeof e.data?.t === "number") Promise.resolve(window.ready).then(() => window.renderAt(e.data.t)); });
})();</script>"#;

fn root(app: &App) -> Result<PathBuf, (StatusCode, String)> {
    Ok(app.dir().map_err(refuse)?.join("ai/motion"))
}

/// One animation's folder, by a name that cannot step out of `ai/motion`.
fn folder(app: &App, name: &str) -> Result<PathBuf, (StatusCode, String)> {
    let ok = !name.is_empty() && !name.starts_with('.') && !name.contains(['/', '\\', ':']);
    let dir = root(app)?.join(name);
    if !ok || !(dir.join("index.html").is_file() || dir.join("scene.py").is_file()) {
        return Err(refuse(format!("no animation {name}")));
    }
    Ok(dir)
}

fn secs(p: &Path) -> u64 {
    p.metadata()
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_secs())
}

async fn list(State(app): State<Arc<App>>) -> Api {
    let root = root(&app)?;
    let mut list = Vec::new();
    for entry in fs::read_dir(&root).into_iter().flatten().flatten() {
        let dir = entry.path();
        let page = dir.join("index.html");
        let scene = dir.join("scene.py");
        if !page.is_file() && !scene.is_file() {
            continue;
        }
        let out = dir.join("out");
        let mut renders: Vec<Value> = fs::read_dir(&out)
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path())
            .filter(|p| {
                matches!(
                    p.extension().and_then(|e| e.to_str()),
                    Some("mp4" | "mov" | "webm")
                )
            })
            .map(|p| json!({ "file": p.file_name().map(|n| n.to_string_lossy()), "at": secs(&p) }))
            .collect();
        renders.sort_by_key(|r| std::cmp::Reverse(r["at"].as_u64()));
        let notes: Value = fs::read_to_string(dir.join("notes.json"))
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_else(|| json!([]));
        let board = out.join("storyboard.jpg");
        let story: Value = fs::read_to_string(dir.join("storyboard.json"))
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default();
        list.push(json!({
            "name": entry.file_name().to_string_lossy(),
            "at": secs(if page.is_file() { &page } else { &scene }),
            "page": page.is_file(),
            "board": board.is_file().then(|| secs(&board)),
            "shots": story["shots"].as_array().cloned().unwrap_or_default(),
            "pictures": fs::read_dir(out.join("shots")).map_or(0, |d| d.flatten().count()),
            "voice": dir.join("voice.m4a").is_file(),
            "sound": out.join("sound.wav").is_file().then(|| secs(&out.join("sound.wav"))),
            "renders": renders,
            "notes": notes,
        }));
    }
    list.sort_by_key(|a| std::cmp::Reverse(a["at"].as_u64()));
    Ok(Json(json!(list)))
}

#[derive(Deserialize)]
struct NotesReq {
    name: String,
    notes: Value,
}

async fn set_notes(State(app): State<Arc<App>>, Json(req): Json<NotesReq>) -> Api {
    let dir = folder(&app, &req.name)?;
    let text = serde_json::to_string_pretty(&req.notes).map_err(refuse)?;
    fs::write(dir.join("notes.json"), text).map_err(refuse)?;
    list(State(app)).await
}

#[derive(Deserialize)]
struct RunReq {
    name: String,
    /// board, draft or render.
    what: String,
    /// The full render at twice the page's size: 4K from a 1080p page.
    #[serde(default)]
    double: bool,
    fps: Option<u32>,
    /// Nothing behind it, to lay over a picture.
    #[serde(default)]
    alpha: bool,
}

async fn run(State(app): State<Arc<App>>, Json(req): Json<RunReq>) -> Api {
    let dir = folder(&app, &req.name)?;
    // A folder with a page renders it; one with only scene.py renders in Blender.
    let page = dir.join("index.html").is_file();
    let args: &[&str] = match (req.what.as_str(), page) {
        ("board", true) => &["board"],
        ("draft", true) => &["render", "--draft"],
        ("render", true) => &["render"],
        ("draft", false) => &["blender", "--draft"],
        ("render", false) => &["blender"],
        _ => return Err(refuse("board, draft or render")),
    };
    let mut args: Vec<String> = args.iter().map(ToString::to_string).collect();
    if req.what == "render" && page {
        if req.double {
            args.extend(["--scale".into(), "2".into()]);
        }
        if let Some(fps) = req.fps.filter(|f| (1..=120).contains(f)) {
            args.extend(["--fps".into(), fps.to_string()]);
        }
        if req.alpha {
            args.push("--alpha".into());
        }
    }
    let exe = crate::cli_exe().map_err(refuse)?;
    let (home, config) = (app.home.root().to_owned(), app.config_path.clone());
    let label = match req.what.as_str() {
        "board" => "Storyboard",
        "draft" => "A quick look",
        _ => "Rendering",
    };
    // ponytail: always --gpu, the one machine this runs on has one; a flag when one lacks it
    app.start_work("motion", move |_, r| {
        (r.step)(label, 0, 1);
        let mut child = Command::new(exe)
            .args(["motion", args[0].as_str()])
            .arg(&dir)
            .args(&args[1..])
            .args(page.then_some("--gpu"))
            .env("AFTERCAST_HOME", home)
            .env("AFTERCAST_CONFIG", config)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| e.to_string())?;
        loop {
            if r.stop.load(Ordering::Relaxed) {
                let _ = child.kill();
                return Ok(());
            }
            if let Some(status) = child.try_wait().map_err(|e| e.to_string())? {
                if status.success() {
                    return Ok(());
                }
                let mut err = String::new();
                if let Some(mut e) = child.stderr.take() {
                    let _ = std::io::Read::read_to_string(&mut e, &mut err);
                }
                return Err(err.trim().lines().last().unwrap_or("it failed").to_owned());
            }
            std::thread::sleep(Duration::from_millis(200));
        }
    })
}

/// A new animation, `animation-<n>`: the starter page and the kit.
async fn begin(State(app): State<Arc<App>>) -> Api {
    let root = root(&app)?;
    let dir = (1..)
        .map(|n| root.join(format!("animation-{n}")))
        .find(|d| !d.exists())
        .expect("a free number");
    crate::motion_cmd::starter(&dir).map_err(refuse)?;
    list(State(app)).await
}

/// A render of an animation, `<name>/<file>`, for `/api/out`.
pub fn made(app: &App, at: &str) -> Option<PathBuf> {
    let (name, file) = at.split_once('/')?;
    let plain = !file.contains(['/', '\\', ':']) && !file.starts_with('.');
    plain.then(|| Some(folder(app, name).ok()?.join("out").join(file)))?
}

/// A file of an animation, for the sandboxed frame (so with CORS: its fonts load).
async fn serve(
    State(app): State<Arc<App>>,
    UrlPath((name, path)): UrlPath<(String, String)>,
    headers: HeaderMap,
) -> Response {
    let Ok(dir) = folder(&app, &name) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let rel = Path::new(&path);
    if !rel.components().all(|c| matches!(c, Component::Normal(_))) {
        return StatusCode::NOT_FOUND.into_response();
    }
    let at = dir.join(rel);
    let mut response = if at.extension().is_some_and(|e| e == "html") {
        let Ok(page) = fs::read_to_string(&at) else {
            return StatusCode::NOT_FOUND.into_response();
        };
        let page = match page.rfind("</body>") {
            Some(i) => format!("{}{SHIM}{}", &page[..i], &page[i..]),
            None => page + SHIM,
        };
        ([(header::CONTENT_TYPE, "text/html; charset=utf-8")], page).into_response()
    } else {
        file(&at, &headers)
    };
    let h = response.headers_mut();
    h.insert(
        header::ACCESS_CONTROL_ALLOW_ORIGIN,
        HeaderValue::from_static("*"),
    );
    h.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    response
}
