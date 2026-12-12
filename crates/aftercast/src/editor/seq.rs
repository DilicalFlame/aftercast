//! The timeline in the editor: read and written whole (each save a step of undo), the
//! storyboard filled into it and its renders as jobs, and what each clip plays served to
//! the page's monitor.

use std::path::Path;
use std::sync::Arc;

use ac_render::seq::{self, Sequence};
use axum::extract::{Path as UrlPath, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::{Value, json};

use super::{Api, App, file, refuse};
use crate::board_cmd;

pub fn routes() -> Router<Arc<App>> {
    Router::new()
        .route("/api/seq", get(load).post(save))
        .route("/api/seq/render", post(render))
        .route("/api/board/fill", post(fill))
        .route("/media/clip/{id}", get(clip_file))
        .route("/api/clip/reverse", axum::routing::post(reverse))
        .route("/media/preview", get(preview))
        .route("/media/final", get(final_file))
}

fn modified(p: &Path) -> Option<u64> {
    p.metadata()
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
}

/// The timeline, the storyboard, and what each clip plays as the page shows it.
fn state(app: &App) -> Result<Value, String> {
    let dir = app.dir()?;
    let s = seq::load(&dir)?;
    let board = board_cmd::load(&dir)?;
    let found = board_cmd::media(&app.home, &dir, &s);
    let cat = crate::assets_cmd::open(&app.home).ok();
    let media: serde_json::Map<String, Value> = s
        .clips
        .iter()
        .map(|c| {
            let m = found.get(&c.id);
            let a = c
                .asset
                .and_then(|id| cat.as_ref().and_then(|cat| cat.get(id).ok().flatten()));
            let kind = m.map(|m| format!("{:?}", m.kind).to_lowercase());
            (
                c.id.clone(),
                json!({
                    "found": m.is_some() || !c.text.trim().is_empty(),
                    "kind": if c.text.trim().is_empty() { kind } else { Some("text".into()) },
                    "from": m.map_or(0.0, |m| m.from),
                    "len": a.as_ref().and_then(|a| a.length()),
                    "w": a.as_ref().and_then(|a| a.width),
                    "h": a.as_ref().and_then(|a| a.height),
                    "name": a.as_ref().and_then(|a| a.caption.clone().or(a.title.clone()))
                        .or(c.file.clone()),
                    "thumb": a.as_ref().is_some_and(|a| a.state & ac_library::assets::THUMB != 0),
                }),
            )
        })
        .collect();
    let preview = dir.join(seq::PREVIEW);
    let fin = app.ctx().ok().map(|c| seq::out_path(&c));
    Ok(json!({
        "seq": s,
        "board": board,
        "media": media,
        "transitions": seq::TRANSITIONS,
        // The library's branches the project uses: what the picker shows first.
        "branches": crate::assets_cmd::project_branches(&dir),
        "preview": { "at": modified(&preview), "stale": seq::preview_stale(&dir) },
        "final": { "at": fin.as_deref().and_then(modified) },
    }))
}

async fn load(State(app): State<Arc<App>>) -> Api {
    state(&app).map(Json).map_err(refuse)
}

#[derive(Deserialize)]
struct SaveReq {
    seq: Sequence,
}

/// The timeline as the page has it now: one step of undo.
async fn save(State(app): State<Arc<App>>, Json(req): Json<SaveReq>) -> Api {
    let dir = app.edit_dir()?;
    let before = app.before();
    seq::save(&dir, &req.seq).map_err(refuse)?;
    if let Some(b) = before {
        app.changed(b);
    }
    load(State(app)).await
}

#[derive(Deserialize)]
struct RenderReq {
    #[serde(default)]
    draft: bool,
}

async fn render(State(app): State<Arc<App>>, Json(req): Json<RenderReq>) -> Api {
    let kind = if req.draft { "preview" } else { "video" };
    let home = app.home.clone();
    app.start(kind, move |ctx| {
        let (_, missing) = board_cmd::render(&home, ctx, req.draft)?;
        if missing.is_empty() {
            Ok(())
        } else {
            Err(format!("left out, not found: {}", missing.join(", ")))
        }
    })
}

#[derive(Deserialize)]
struct FillReq {
    #[serde(default)]
    again: bool,
    #[serde(default)]
    offline: bool,
}

/// The storyboard into the timeline, as a job: what was there before is a step of undo.
async fn fill(State(app): State<Arc<App>>, Json(req): Json<FillReq>) -> Api {
    let before = app.before();
    app.start_work("fill", move |app, r| {
        let ctx = app.ctx()?;
        let config = ac_core::config::Config::load(&app.config_path).map_err(|e| e.to_string())?;
        let opts = board_cmd::Fill {
            again: req.again,
            online: !req.offline,
            videos: false,
        };
        let done = board_cmd::fill(&app.home, &config, &ctx, &opts, r);
        if let Some(b) = before {
            app.changed(b);
        }
        done.map(drop)
    })
}

async fn clip_file(
    State(app): State<Arc<App>>,
    UrlPath(id): UrlPath<String>,
    headers: HeaderMap,
) -> Response {
    let Ok(dir) = app.dir() else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let Ok(s) = seq::load(&dir) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    match board_cmd::media(&app.home, &dir, &s).remove(&id) {
        Some(m) => file(&m.path, &headers),
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

#[derive(serde::Deserialize)]
struct ReverseReq {
    id: String,
}

async fn reverse(State(app): State<Arc<App>>, axum::Json(req): axum::Json<ReverseReq>) -> Response {
    let done = (|| {
        let dir = app.dir()?;
        let mut ctx = app.ctx()?;
        let plan = crate::favorites::plan(&mut ctx, &dir)?;
        board_cmd::reverse(&app.home, &dir, &ctx.config.paths.ffmpeg, &plan, &req.id)
    })();
    match done {
        Ok(()) => axum::Json(serde_json::json!({})).into_response(),
        Err(e) => (
            StatusCode::BAD_REQUEST,
            axum::Json(serde_json::json!({ "error": e })),
        )
            .into_response(),
    }
}

async fn preview(State(app): State<Arc<App>>, headers: HeaderMap) -> Response {
    match app.dir() {
        Ok(dir) => file(&dir.join(seq::PREVIEW), &headers),
        Err(_) => StatusCode::NOT_FOUND.into_response(),
    }
}

async fn final_file(State(app): State<Arc<App>>, headers: HeaderMap) -> Response {
    match app.ctx() {
        Ok(ctx) => file(&seq::out_path(&ctx), &headers),
        Err(_) => StatusCode::NOT_FOUND.into_response(),
    }
}
