//! The library page: the asset library (`assets_cmd`) in the editor. Its files and
//! branches, the branches an open project uses, deleting, searching the free sources and
//! downloading from them; and the library's folders watched, so that files put in or
//! deleted by hand are taken in or let go of without being asked.

use std::collections::HashSet;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::sync::{Arc, mpsc};
use std::time::Duration;

use ac_core::config::Config;
use ac_library::assets::{self as lib, Asset};
use axum::extract::{DefaultBodyLimit, Path as UrlPath, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use base64::Engine;
use clap::ValueEnum;
use notify::{RecursiveMode, Watcher};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use super::{Api, App, file, refuse};
use crate::assets_cmd::{self, Report};
use crate::fetch::{self, Item, Source};

pub fn routes() -> Router<Arc<App>> {
    Router::new()
        .route("/api/assets", get(list))
        .route("/api/assets/sources", get(only_sources))
        .route("/api/assets/find", get(find))
        .route("/api/assets/delete", post(delete))
        .route("/api/assets/caption", post(caption))
        .route("/api/assets/tag", post(tag))
        .route("/api/assets/move", post(move_to))
        .route("/api/assets/add", post(add))
        .route("/api/assets/used", get(used))
        .route("/api/assets/open", post(open_file))
        .route("/api/assets/branches", post(set_branches))
        .route("/api/assets/online", get(online))
        .route("/api/assets/download", post(download))
        .route(
            "/api/assets/sticker",
            post(stickers).layer(DefaultBodyLimit::max(32 << 20)),
        )
        .route("/api/assets/process", post(process))
        .route("/asset/file/{id}", get(asset_file))
        .route("/asset/thumb/{id}", get(asset_thumb))
}

type Res<T> = std::result::Result<T, String>;

impl App {
    /// Runs library work as the one job; needs no open project.
    fn start_assets(
        self: &Arc<Self>,
        work: impl FnOnce(&App, &Report) -> Res<()> + Send + 'static,
    ) -> Api {
        self.start_work("assets", work)
    }

    /// Runs work that is no edit of the project as the one job.
    pub(super) fn start_work(
        self: &Arc<Self>,
        kind: &str,
        work: impl FnOnce(&App, &Report) -> Res<()> + Send + 'static,
    ) -> Api {
        let started = self.take(kind)?;
        let app = Arc::clone(self);
        std::thread::spawn(move || {
            let step = |what: &str, done: usize, of: usize| {
                let mut job = app.job();
                if job.label != what {
                    let last = std::mem::replace(&mut job.label, what.to_owned());
                    if !last.is_empty() {
                        job.done.push(last);
                    }
                }
                job.fraction = if of == 0 {
                    1.0
                } else {
                    done as f64 / of as f64
                };
            };
            let say = |line: &str| tracing::warn!("assets: {line}");
            let report = Report {
                step: &step,
                say: &say,
                stop: &app.stop,
            };
            let result =
                std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| work(&app, &report)))
                    .unwrap_or_else(|_| Err("it crashed: see the log in the home's logs".into()));
            let mut job = app.job();
            job.running = false;
            job.stopped = app.stop.load(Ordering::Relaxed);
            job.fraction = 1.0;
            job.error = result.err();
        });
        Ok(Json(json!(started)))
    }
}

fn config(app: &App) -> Res<Config> {
    Config::load(&app.config_path).map_err(|e| e.to_string())
}

/// An asset as the page draws it. There are thousands: what one does not have is left out.
#[derive(Serialize)]
struct Card<'a> {
    id: i64,
    kind: &'a str,
    branch: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    len: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    start: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    end: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    w: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    h: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    title: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    caption: Option<&'a str>,
    free: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    license: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    source: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    author: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    page: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    credit: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    tags: Option<&'a str>,
    ready: bool,
    thumb: bool,
}

impl<'a> From<&'a Asset> for Card<'a> {
    fn from(a: &'a Asset) -> Self {
        Self {
            id: a.id,
            kind: &a.kind,
            branch: &a.branch,
            len: a.length(),
            start: a.start,
            end: a.end,
            w: a.width,
            h: a.height,
            title: a.title.as_deref(),
            caption: a.caption.as_deref(),
            free: a.license.as_deref().is_some_and(lib::free),
            license: a.license.as_deref(),
            source: a.source.as_deref(),
            author: a.author.as_deref(),
            page: a.page.as_deref(),
            credit: a.credit.as_deref(),
            tags: a.tags.as_deref(),
            ready: a.state & lib::VECTOR != 0,
            thumb: a.state & lib::THUMB != 0,
        }
    }
}

#[derive(Deserialize)]
struct TagReq {
    ids: Vec<i64>,
    #[serde(default)]
    stars: Option<Value>,
    #[serde(default)]
    colour: Option<Value>,
}

/// Stars and a colour: every project sees them.
async fn tag(State(app): State<Arc<App>>, Json(req): Json<TagReq>) -> Api {
    for id in req.ids {
        crate::media_cmd::tag(&app.home, id, req.stars.as_ref(), req.colour.as_ref())
            .map_err(refuse)?;
    }
    Ok(Json(json!({})))
}

/// The whole library, the open project's branches of it, and the sources to search.
async fn list(State(app): State<Arc<App>>) -> std::result::Result<Response, (StatusCode, String)> {
    #[derive(Serialize)]
    struct Whole<'a, P, C> {
        assets: Vec<Card<'a>>,
        project: Option<P>,
        sources: Vec<Value>,
        counts: C,
    }
    let cat = assets_cmd::open(&app.home).map_err(refuse)?;
    let all = cat.list().map_err(refuse)?;
    Ok(Json(Whole {
        assets: all.iter().map(Card::from).collect(),
        project: app.dir().ok().map(|d| assets_cmd::project_branches(&d)),
        sources: sources(),
        counts: cat.counts().map_err(refuse)?,
    })
    .into_response())
}

async fn only_sources() -> Json<Value> {
    Json(json!({ "sources": sources() }))
}

fn sources() -> Vec<Value> {
    Source::value_variants()
        .iter()
        .map(|s| {
            let v = s.to_possible_value().expect("not hidden");
            json!({
                "id": v.get_name(), "help": v.get_help().map(|h| h.to_string()),
                "needs_key": s.key().is_some(),
                "has_key": assets_cmd::key_for(*s).is_ok_and(|k| k.is_some()),
            })
        })
        .collect()
}

#[derive(Deserialize)]
struct FindReq {
    #[serde(default)]
    q: String,
    /// Or an asset: those that look like it (no model to load, so at once).
    like: Option<i64>,
}

/// Assets by what they show: ids, best first (the model takes a few seconds to load).
async fn find(State(app): State<Arc<App>>, Query(req): Query<FindReq>) -> Api {
    let home = app.home.clone();
    let ids = tokio::task::spawn_blocking(move || -> Res<Vec<i64>> {
        let cat = assets_cmd::open(&home)?;
        let v = match req.like {
            Some(id) => cat
                .vector(id)?
                .ok_or_else(|| format!("a{id} has no picture to compare"))?,
            None => assets_cmd::text_vectors(&home, &[req.q])?.remove(0),
        };
        Ok(cat
            .find(&v, &lib::Filter::default(), 300)?
            .into_iter()
            .map(|(a, _)| a.id)
            .filter(|id| Some(*id) != req.like)
            .collect())
    })
    .await
    .map_err(refuse)?
    .map_err(refuse)?;
    Ok(Json(json!({ "ids": ids })))
}

#[derive(Deserialize)]
struct DeleteReq {
    ids: Vec<i64>,
}

async fn delete(State(app): State<Arc<App>>, Json(req): Json<DeleteReq>) -> Api {
    let mut cat = assets_cmd::open(&app.home).map_err(refuse)?;
    let mut gone = Vec::new();
    for id in req.ids {
        gone.extend(assets_cmd::delete(&app.home, &mut cat, id).map_err(refuse)?);
    }
    Ok(Json(json!({ "gone": gone })))
}

#[derive(Deserialize)]
struct CaptionReq {
    id: i64,
    caption: String,
}

/// An asset's description as the owner writes it: searched by its words from then on, and
/// kept (processing only describes what has no description yet).
async fn caption(State(app): State<Arc<App>>, Json(req): Json<CaptionReq>) -> Api {
    let cat = assets_cmd::open(&app.home).map_err(refuse)?;
    let text = req.caption.split_whitespace().collect::<Vec<_>>().join(" ");
    cat.set_caption(req.id, &text).map_err(refuse)?;
    Ok(Json(json!({ "caption": text })))
}

#[derive(Deserialize)]
struct MoveReq {
    ids: Vec<i64>,
    branch: String,
}

/// Assets into another folder of the library.
async fn move_to(State(app): State<Arc<App>>, Json(req): Json<MoveReq>) -> Api {
    let cat = assets_cmd::open(&app.home).map_err(refuse)?;
    for id in req.ids {
        assets_cmd::move_to(&app.home, &cat, id, &req.branch).map_err(refuse)?;
    }
    Ok(Json(json!({})))
}

#[derive(Deserialize)]
struct AddReq {
    paths: Vec<PathBuf>,
    branch: String,
}

/// Files of this computer into the library, made findable as soon as nothing else runs.
async fn add(State(app): State<Arc<App>>, Json(req): Json<AddReq>) -> Api {
    let home = app.home.clone();
    let new = tokio::task::spawn_blocking(move || -> Res<usize> {
        let cat = assets_cmd::open(&home)?;
        assets_cmd::bring(&home, &cat, &req.paths, &req.branch)
    })
    .await
    .map_err(refuse)?
    .map_err(refuse)?;
    // Busy now: the watcher of the folders does it after.
    let _ = process(State(app)).await;
    Ok(Json(json!({ "new": new })))
}

#[derive(Deserialize)]
struct IdReq {
    id: i64,
    /// Show it in its folder instead of opening it.
    #[serde(default)]
    folder: bool,
}

/// The projects with an asset on their timeline.
async fn used(State(app): State<Arc<App>>, Query(req): Query<IdReq>) -> Api {
    let config = config(&app).map_err(refuse)?;
    let uses = |dir: &std::path::Path| {
        fs::read_to_string(dir.join(ac_render::seq::FILE))
            .ok()
            .and_then(|t| serde_json::from_str::<Value>(&t).ok())
            .and_then(|v| Some(v["clips"].as_array()?.iter().any(|c| c["asset"] == req.id)))
            .unwrap_or(false)
    };
    let names: Vec<String> = ac_core::session::Session::list(&app.home, &config)
        .into_iter()
        .filter(|s| uses(&s.dir))
        .map(|s| s.name())
        .collect();
    Ok(Json(json!({ "projects": names })))
}

/// Opens an asset's file in the computer's own program for it, or shows its folder.
async fn open_file(State(app): State<Arc<App>>, Json(req): Json<IdReq>) -> Api {
    let path = asset_path(&app, req.id).ok_or_else(|| refuse("It is not in the library"))?;
    let what = match path.parent() {
        Some(dir) if req.folder => dir,
        _ => &path,
    };
    open::that_detached(what).map_err(refuse)?;
    Ok(Json(json!({})))
}

#[derive(Deserialize)]
struct BranchesReq {
    branches: Vec<String>,
}

/// The open project's branches of the library.
async fn set_branches(State(app): State<Arc<App>>, Json(req): Json<BranchesReq>) -> Api {
    let dir = app.dir().map_err(refuse)?;
    assets_cmd::set_project_branches(&dir, &req.branches).map_err(refuse)?;
    Ok(Json(
        json!({ "project": assets_cmd::project_branches(&dir) }),
    ))
}

#[derive(Deserialize)]
struct OnlineReq {
    source: Source,
    q: String,
    #[serde(default = "first")]
    page: u32,
}

fn first() -> u32 {
    1
}

/// A page of what a source has for a query; what the library has already is marked.
async fn online(State(app): State<Arc<App>>, Query(req): Query<OnlineReq>) -> Api {
    let home = app.home.clone();
    let got = tokio::task::spawn_blocking(move || -> Res<Value> {
        let key = assets_cmd::key_for(req.source)?;
        let items = fetch::search(
            &fetch::client(),
            req.source,
            &req.q,
            req.page,
            key.as_deref(),
        )?;
        let cat = assets_cmd::open(&home)?;
        let name = req.source.name();
        Ok(json!({
            "items": items.into_iter().map(|i| {
                let have = cat.has_source(name, &i.id);
                json!({ "item": i, "have": have })
            }).collect::<Vec<_>>(),
            "folder": fetch::slug(&req.q),
        }))
    })
    .await
    .map_err(refuse)?
    .map_err(refuse)?;
    Ok(Json(got))
}

#[derive(Deserialize)]
struct Pick {
    branch: String,
    item: Item,
}

#[derive(Deserialize)]
struct DownloadReq {
    source: Source,
    items: Vec<Pick>,
}

/// Downloads what was picked, each into its branch, and makes it findable.
async fn download(State(app): State<Arc<App>>, Json(req): Json<DownloadReq>) -> Api {
    let mut items = Vec::new();
    for p in req.items {
        items.push((assets_cmd::branch_name(&p.branch).map_err(refuse)?, p.item));
    }
    app.start_assets(move |app, r| {
        let config = config(app)?;
        let mut cat = assets_cmd::open(&app.home)?;
        assets_cmd::fetch_items(&app.home, &cat, req.source, items, r)?;
        assets_cmd::process(&app.home, &config, &mut cat, true, r)
    })
}

#[derive(Deserialize)]
struct StickerReq {
    files: Vec<StickerFile>,
}

#[derive(Deserialize)]
struct StickerFile {
    name: String,
    /// Base64.
    data: String,
}

/// Telegram stickers into the library's `stickers` branch, as animated PNGs.
async fn stickers(State(app): State<Arc<App>>, Json(req): Json<StickerReq>) -> Api {
    let mut files = Vec::new();
    for f in req.files {
        let (stem, ext) = f.name.rsplit_once('.').unwrap_or((&f.name, ""));
        let ext = ext.to_ascii_lowercase();
        if ext != "tgs" && ext != "webm" {
            return Err(refuse("Only Telegram stickers: .tgs or .webm"));
        }
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(f.data.as_bytes())
            .map_err(refuse)?;
        let tag: String = Sha256::digest(&bytes)
            .iter()
            .take(4)
            .map(|b| format!("{b:02x}"))
            .collect();
        let stem: String = stem
            .chars()
            .filter(|c| c.is_alphanumeric() || " -_".contains(*c))
            .take(40)
            .collect();
        files.push((format!("{stem} {tag}"), ext, bytes));
    }
    app.start_assets(move |app, r| {
        let config = config(app)?;
        let dir = assets_cmd::library_dir(&app.home).join("stickers");
        fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let mut cat = assets_cmd::open(&app.home)?;
        let of = files.len();
        let mut failed = None;
        for (n, (title, ext, bytes)) in files.into_iter().enumerate() {
            if r.stop.load(Ordering::Relaxed) {
                break;
            }
            (r.step)("drawing stickers", n, of);
            let from = dir.join(format!(".{title}.{ext}"));
            let to = dir.join(format!("{title}.apng"));
            let made = fs::write(&from, &bytes)
                .map_err(|e| e.to_string())
                .and_then(|()| {
                    crate::motion_cmd::sticker(&app.home, &config, &from, &to)
                        .map_err(|e| e.to_string())
                });
            let _ = fs::remove_file(&from);
            match made {
                Ok(()) => {
                    let size = fs::metadata(&to).map_or(0, |m| m.len());
                    cat.add(&lib::NewAsset {
                        path: to,
                        branch: "stickers".into(),
                        kind: "gif".into(),
                        title: Some(title.clone()),
                        bytes: size,
                        ..Default::default()
                    })
                    .map_err(|e| e.to_string())?;
                }
                Err(e) => failed = Some(format!("{title}: {e}")),
            }
        }
        assets_cmd::process(&app.home, &config, &mut cat, true, r)?;
        failed.map_or(Ok(()), Err)
    })
}

/// Makes what is new in the library findable.
async fn process(State(app): State<Arc<App>>) -> Api {
    app.start_assets(|app, r| {
        let config = config(app)?;
        let mut cat = assets_cmd::open(&app.home)?;
        assets_cmd::process(&app.home, &config, &mut cat, true, r)
    })
}

fn asset_path(app: &App, id: i64) -> Option<PathBuf> {
    assets_cmd::open(&app.home)
        .ok()?
        .get(id)
        .ok()
        .flatten()
        .map(|a| a.path)
}

async fn asset_file(
    State(app): State<Arc<App>>,
    UrlPath(id): UrlPath<i64>,
    headers: HeaderMap,
) -> Response {
    match asset_path(&app, id) {
        Some(p) => file(&p, &headers),
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

async fn asset_thumb(
    State(app): State<Arc<App>>,
    UrlPath(id): UrlPath<i64>,
    headers: HeaderMap,
) -> Response {
    file(&assets_cmd::thumb(&app.home, id), &headers)
}

/// Watches the library's folders: a file deleted by hand leaves the catalog, a file put in
/// by hand comes in and is made findable (as a job, once no other job runs).
pub fn watch(app: &Arc<App>) {
    let app = Arc::clone(app);
    std::thread::spawn(move || {
        let (tx, rx) = mpsc::channel();
        let Ok(mut watcher) =
            notify::recommended_watcher(move |res: notify::Result<notify::Event>| {
                if res.is_ok_and(|e| !e.kind.is_access()) {
                    let _ = tx.send(());
                }
            })
        else {
            return;
        };
        let mut watched: HashSet<PathBuf> = HashSet::new();
        // Once at the start: what changed while the editor was not running.
        let mut due = true;
        loop {
            if let Ok(cat) = assets_cmd::open(&app.home) {
                for root in cat.roots().unwrap_or_default() {
                    if root.is_dir() && !watched.contains(&root) {
                        let _ = watcher.watch(&root, RecursiveMode::Recursive);
                        watched.insert(root);
                    }
                }
            }
            if !due {
                match rx.recv_timeout(Duration::from_secs(60)) {
                    Ok(()) => due = true,
                    Err(mpsc::RecvTimeoutError::Timeout) => continue,
                    Err(mpsc::RecvTimeoutError::Disconnected) => return,
                }
            }
            // A copy of many files is many events: wait for them to settle.
            std::thread::sleep(Duration::from_secs(3));
            while rx.try_recv().is_ok() {}
            let at_work = app.others().values().any(|a| a.job().running);
            if at_work || app.job().running {
                continue; // after it, again
            }
            due = false;
            let Ok(mut cat) = assets_cmd::open(&app.home) else {
                continue;
            };
            match assets_cmd::tidy(&app.home, &mut cat) {
                Ok((gone, new)) => {
                    if gone + new > 0 {
                        tracing::info!("library: {gone} gone, {new} new");
                    }
                    let waiting = !cat
                        .pending(lib::VECTOR, &["video", "image", "gif"])
                        .unwrap_or_default()
                        .is_empty();
                    if new > 0 || waiting {
                        let _ = app.start_assets(|app, r| {
                            let config = config(app)?;
                            let mut cat = assets_cmd::open(&app.home)?;
                            assets_cmd::process(&app.home, &config, &mut cat, true, r)
                        });
                    }
                }
                Err(e) => tracing::warn!("library: {e}"),
            }
        }
    });
}
