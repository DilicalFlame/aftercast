//! The project's files as the page shows them: the list, what you say about one, those that
//! are gone, and the cuts found in a clip.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use ac_library::assets::Catalog;
use ac_render::media::{self, Entry, Shelf};
use ac_render::seq;
use axum::extract::{Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::{Map, Value, json};

use super::{Api, App, file, refuse};
use crate::{assets_cmd, media_cmd};

pub(super) fn routes() -> Router<Arc<App>> {
    Router::new()
        .route("/api/media", get(list))
        .route("/api/media/one", get(one))
        .route("/api/media/set", post(set))
        .route("/api/media/folders", post(folders))
        .route("/api/media/find", post(find))
        .route("/api/media/moved", post(moved))
        .route("/media/file", get(whole))
        .route("/media/face", get(face))
        .route("/media/heard", get(heard))
        .route("/api/clip/scenes", get(scenes).post(look))
}

/// One file, as the page has it.
fn row(cat: Option<&Catalog>, shelf: &Shelf, key: &str, path: &Path) -> Value {
    let asset = key.strip_prefix('a').and_then(|n| n.parse::<i64>().ok());
    let a = asset.and_then(|id| cat?.get(id).ok().flatten());
    let e = shelf.files.get(key).cloned().unwrap_or_default();
    let name = a
        .as_ref()
        .and_then(|a| a.caption.clone().or(a.title.clone()));
    let name = name.unwrap_or_else(|| {
        let n = path.file_name().unwrap_or_default();
        n.to_string_lossy().into_owned()
    });
    let (stars, colour) = match &a {
        Some(a) => media_cmd::said(a.tags.as_deref()),
        None => (e.stars, e.colour.clone()),
    };
    // A scene of the library is a part of its file.
    let len = a.as_ref().map_or(e.length(), |a| {
        a.length().map(|l| l / e.reading().pace).or(e.length())
    });
    let Entry { facts: f, .. } = &e;
    json!({
        "key": key, "name": name, "asset": asset, "file": asset.is_none().then_some(key),
        "kind": if f.kind.is_empty() { a.as_ref().map(|a| a.kind.clone()) } else { Some(f.kind.clone()) },
        "len": len, "w": f.w, "h": f.h, "fps": f.fps, "sounds": f.sounds,
        "pixel": f.pixel, "sound": f.sounds > 0, "at": f.changed, "bytes": f.bytes,
        "start": a.as_ref().and_then(|a| a.start),
        "folder": e.folder, "stars": stars, "colour": colour, "note": e.note,
        "read": e.read, "reading": e.reading(), "pieces": e.pieces,
        "lost": !path.is_file(), "was": path.parent(),
    })
}

#[derive(Deserialize)]
struct OneReq {
    key: String,
}

/// One of the library, which the project need not play yet: for the viewer.
async fn one(State(app): State<Arc<App>>, Query(req): Query<OneReq>) -> Api {
    let ctx = app.ctx().map_err(refuse)?;
    let path = place(&app, &req.key).ok_or_else(|| refuse("It is not there"))?;
    let done = tokio::task::spawn_blocking(move || -> Result<Value, String> {
        let ffprobe = ctx.config.paths.ffmpeg.with_file_name("ffprobe");
        let shelf = media::refresh(&ctx.dir, &ffprobe, &[(req.key.clone(), path.clone())])?;
        let cat = assets_cmd::open(&app.home).ok();
        Ok(row(cat.as_ref(), &shelf, &req.key, &path))
    });
    done.await.map_err(refuse)?.map(Json).map_err(refuse)
}

/// Every file with what it is and what was said of it. Those the timeline plays that are not
/// there are marked as lost.
async fn list(State(app): State<Arc<App>>) -> Api {
    let ctx = app.ctx().map_err(refuse)?;
    let home = app.home.clone();
    let done = tokio::task::spawn_blocking(move || -> Result<Value, String> {
        let s = seq::films::together(&ctx.dir)?;
        let (shelf, all) = media_cmd::shelf(&home, &ctx, &s)?;
        let cat = assets_cmd::open(&home).ok();
        let mut out = Vec::new();
        for (key, path) in &all {
            out.push(row(cat.as_ref(), &shelf, key, path));
        }
        Ok(json!({ "files": out, "folders": shelf.folders }))
    });
    done.await.map_err(refuse)?.map(Json).map_err(refuse)
}

#[derive(Deserialize)]
struct SetReq {
    keys: Vec<String>,
    set: Map<String, Value>,
}

/// What is said about files: stars, a colour, a note, a folder, how they are read, pieces.
async fn set(State(app): State<Arc<App>>, Json(req): Json<SetReq>) -> Api {
    let dir = app.edit_dir()?;
    let ctx = app.ctx().map_err(refuse)?;
    let s = seq::films::together(&dir).map_err(refuse)?;
    for key in &req.keys {
        let mut set = req.set.clone();
        let asset = key.strip_prefix('a').and_then(|n| n.parse::<i64>().ok());
        if let Some(id) = asset {
            let (stars, colour) = (set.remove("stars"), set.remove("colour"));
            if stars.is_some() || colour.is_some() {
                media_cmd::tag(&app.home, id, stars.as_ref(), colour.as_ref()).map_err(refuse)?;
            }
        }
        if set.is_empty() {
            continue;
        }
        // One of the library that the project does not play yet gets its entry now.
        if let Some(id) = asset {
            let cat = assets_cmd::open(&app.home).map_err(refuse)?;
            let path = cat.get(id).map_err(refuse)?.map(|a| a.path);
            let ffprobe = ctx.config.paths.ffmpeg.with_file_name("ffprobe");
            if let Some(path) = path {
                tokio::task::block_in_place(|| {
                    media::refresh(&dir, &ffprobe, &[(key.clone(), path)])
                })
                .map_err(refuse)?;
            }
        } else if !media::load(&dir).is_ok_and(|s| s.files.contains_key(key)) {
            tokio::task::block_in_place(|| media_cmd::shelf(&app.home, &ctx, &s))
                .map_err(refuse)?;
        }
        media::set(&dir, key, &set).map_err(refuse)?;
    }
    list(State(app)).await
}

#[derive(Deserialize)]
struct FoldersReq {
    folders: Vec<String>,
    /// One that has another name now: its files go along.
    #[serde(default)]
    renamed: Option<(String, String)>,
}

async fn folders(State(app): State<Arc<App>>, Json(req): Json<FoldersReq>) -> Api {
    let dir = app.edit_dir()?;
    media::change(&dir, |shelf| {
        let mut seen = HashSet::new();
        let named = req
            .folders
            .iter()
            .map(|f| f.trim().chars().take(60).collect::<String>());
        shelf.folders = named
            .filter(|f| !f.is_empty() && seen.insert(f.clone()))
            .collect();
        for e in shelf.files.values_mut() {
            if let Some((old, new)) = &req.renamed
                && e.folder == *old
            {
                e.folder.clone_from(new);
            }
            if !e.folder.is_empty() && !shelf.folders.contains(&e.folder) {
                e.folder.clear();
            }
        }
        Ok(())
    })
    .map_err(refuse)?;
    list(State(app)).await
}

#[derive(Deserialize)]
struct FindReq {
    /// A folder, or one of the files, to look beside.
    #[serde(default)]
    near: Option<PathBuf>,
}

/// Where the files are that the timeline plays and that are not where they were.
async fn find(State(app): State<Arc<App>>, Json(req): Json<FindReq>) -> Api {
    let ctx = app.ctx().map_err(refuse)?;
    let home = app.home.clone();
    let done = tokio::task::spawn_blocking(move || -> Result<Value, String> {
        let s = seq::films::together(&ctx.dir)?;
        let cat = assets_cmd::open(&home).ok();
        let shelf = media::load(&ctx.dir)?;
        let all = media_cmd::files(cat.as_ref(), &ctx.dir, &s);
        let lost: Vec<_> = all.into_iter().filter(|(_, p)| !p.is_file()).collect();
        let found = media_cmd::find(&home, &lost, &shelf, req.near.as_deref());
        Ok(json!({ "found": found }))
    });
    done.await.map_err(refuse)?.map(Json).map_err(refuse)
}

#[derive(Deserialize)]
struct MovedReq {
    files: Vec<media_cmd::Found>,
}

/// They are there now: one step of undo.
async fn moved(State(app): State<Arc<App>>, Json(req): Json<MovedReq>) -> Api {
    let dir = app.edit_dir()?;
    let before = app.before();
    media_cmd::moved(&app.home, &dir, &req.files).map_err(refuse)?;
    if let Some(b) = before {
        app.changed_as(b, Some("Found files again".into()));
    }
    list(State(app)).await
}

#[derive(Deserialize)]
struct FaceReq {
    key: String,
    /// The second of the file; none: near its beginning.
    #[serde(default)]
    at: Option<f64>,
}

/// Where a file of the project is, by its key.
fn place(app: &App, key: &str) -> Option<PathBuf> {
    let dir = app.dir().ok()?;
    let s = seq::films::together(&dir).ok()?;
    let cat = assets_cmd::open(&app.home).ok();
    if let Some(id) = key.strip_prefix('a').and_then(|n| n.parse().ok()) {
        return Some(cat?.get(id).ok()??.path);
    }
    let all = media_cmd::files(cat.as_ref(), &dir, &s);
    all.into_iter().find(|f| f.0 == key).map(|f| f.1)
}

/// A file as it is, for the viewer.
async fn whole(
    State(app): State<Arc<App>>,
    Query(req): Query<FaceReq>,
    headers: HeaderMap,
) -> Response {
    match place(&app, &req.key) {
        Some(p) => file(&p, &headers),
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

/// A small picture of a file.
async fn face(
    State(app): State<Arc<App>>,
    Query(req): Query<FaceReq>,
    headers: HeaderMap,
) -> Response {
    let done = tokio::task::spawn_blocking(move || {
        let path = place(&app, &req.key).ok_or("It is not there")?;
        super::stills::small(&app, &path, req.at.unwrap_or(0.5))
    });
    match done.await {
        Ok(Ok(p)) => file(&p, &headers),
        _ => StatusCode::NOT_FOUND.into_response(),
    }
}

/// The sound track of a file that is chosen in place of its first: by itself, as a player in a
/// page cannot choose.
async fn heard(
    State(app): State<Arc<App>>,
    Query(req): Query<FaceReq>,
    headers: HeaderMap,
) -> Response {
    let done = tokio::task::spawn_blocking(move || {
        let path = place(&app, &req.key).ok_or("It is not there")?;
        let n = media::reading(&app.dir()?, &req.key).sound.unwrap_or(0);
        super::stills::track(&app, &path, n)
    });
    match done.await {
        Ok(Ok(p)) => file(&p, &headers),
        _ => StatusCode::NOT_FOUND.into_response(),
    }
}

#[derive(Deserialize)]
struct ScenesReq {
    id: String,
}

/// The cuts found in a clip before, or none: not looked for yet.
async fn scenes(State(app): State<Arc<App>>, Query(req): Query<ScenesReq>) -> Api {
    let mut ctx = app.ctx().map_err(refuse)?;
    let home = app.home.clone();
    let found = tokio::task::block_in_place(|| media_cmd::scenes(&home, &mut ctx, &req.id, false));
    Ok(Json(
        json!({ "found": found.map_err(refuse)?, "sure": media_cmd::SURE }),
    ))
}

/// Looks for them: a job.
async fn look(State(app): State<Arc<App>>, Json(req): Json<ScenesReq>) -> Api {
    app.start("scenes", move |ctx| {
        let home = ctx.home.clone();
        media_cmd::scenes(&home, ctx, &req.id, true).map(drop)
    })
}
