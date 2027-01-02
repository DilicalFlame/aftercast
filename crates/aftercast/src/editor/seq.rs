//! The timeline in the editor: read and written whole (each save a step of undo), the
//! storyboard filled into it and its renders as jobs, and what each clip plays served to
//! the page's monitor.

use std::collections::HashMap;
use std::fs;
use std::path::Path;
use std::sync::Arc;

use ac_core::config::Config;
use ac_library::assets as lib;
use ac_render::edit::Seg;
use ac_render::seq::ops::{self, Bench, Do, Source};
use ac_render::seq::{self, Clip, MediaKind, Sequence};
use axum::body::Bytes;
use axum::extract::{DefaultBodyLimit, Path as UrlPath, Query, State};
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
        .route("/api/seq/do", post(change))
        .route("/api/paste/part", axum::routing::post(part))
        // ponytail: a file is held in memory while it is written; stream it if files of
        // many gigabytes come.
        .route(
            "/api/import",
            get(imports)
                .post(import)
                .layer(DefaultBodyLimit::max(4 << 30)),
        )
        .route("/api/import/keep", axum::routing::post(import_keep))
        .route("/api/import/remove", axum::routing::post(import_remove))
        .route("/media/import", get(import_file))
        .route("/api/voice/sync", axum::routing::post(voice))
        .route("/api/clip/hear", axum::routing::post(hear_clip))
        .route("/api/paste/files", axum::routing::post(copied))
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
    let (dir, ctx) = (app.dir()?, app.ctx());
    let s = seq::load(&app.place()?)?;
    let board = board_cmd::load(&dir)?;
    let cat = crate::assets_cmd::open(&app.home).ok();
    let found = board_cmd::media_in(cat.as_ref(), &dir, &s);
    let shelf = ac_render::media::load(&dir).unwrap_or_default();
    let ffprobe = Config::load(&app.config_path)
        .ok()
        .map(|c| c.paths.ffmpeg.with_file_name("ffprobe"));
    let media: serde_json::Map<String, Value> = s
        .clips
        .iter()
        .map(|c| {
            let m = found.get(&c.id);
            let a = c
                .asset
                .and_then(|id| cat.as_ref().and_then(|cat| cat.get(id).ok().flatten()));
            let e = ac_render::media::key(c.asset, c.file.as_deref())
                .and_then(|k| shelf.files.get(&k));
            let kind = m.map(|m| format!("{:?}", m.kind).to_lowercase());
            (
                c.id.clone(),
                json!({
                    "found": m.is_some() || !c.text.trim().is_empty() || c.line.is_some(),
                    "kind": if c.text.trim().is_empty() && c.line.is_none() { kind } else { Some("text".into()) },
                    "from": m.map_or(0.0, |m| m.from),
                    "read": m.map(|m| &m.read),
                    "squeeze": e.and_then(|e| Some(e.read.pixel? / e.facts.pixel.unwrap_or(1.0))),
                    "len": a.as_ref().and_then(|a| a.length()).or_else(|| {
                        let runs = m.filter(|m| matches!(m.kind, MediaKind::Video | MediaKind::Audio));
                        crate::clip_cmd::length(ffprobe.as_deref()?, &runs?.path)
                    }).map(|l| l / m.map_or(1.0, |m| m.read.pace)),
                    "w": a.as_ref().and_then(|a| a.width).or(e.and_then(|e| e.facts.w.map(i64::from))),
                    "h": a.as_ref().and_then(|a| a.height).or(e.and_then(|e| e.facts.h.map(i64::from))),
                    "name": a.as_ref().and_then(|a| a.caption.clone().or(a.title.clone()))
                        .or(c.file.clone()),
                    "thumb": a.as_ref().is_some_and(|a| a.state & ac_library::assets::THUMB != 0),
                }),
            )
        })
        .collect();
    // None before there is a recording.
    let ctx = ctx.ok();
    let preview = ctx.as_ref().map(seq::preview_path);
    let fin = ctx.as_ref().map(seq::out_path);
    Ok(json!({
        "seq": s,
        "board": board,
        "media": media,
        "transitions": seq::TRANSITIONS,
        // The library's branches the project uses: what the picker shows first.
        "branches": crate::assets_cmd::project_branches(&dir),
        "preview": {
            "at": preview.as_deref().and_then(modified),
            "stale": ctx.as_ref().is_none_or(seq::preview_stale),
        },
        "final": { "at": fin.as_deref().and_then(modified) },
    }))
}

async fn load(State(app): State<Arc<App>>) -> Api {
    state(&app).map(Json).map_err(refuse)
}

#[derive(Deserialize)]
struct SaveReq {
    seq: Sequence,
    /// What was done, in plain words.
    #[serde(default)]
    name: Option<String>,
    /// What the change before it left to be drawn: no step of its own.
    #[serde(default)]
    drawn: bool,
}

/// The timeline as the page has it now: one step of undo.
async fn save(State(app): State<Arc<App>>, Json(req): Json<SaveReq>) -> Api {
    app.edit_dir()?;
    let before = app.before();
    seq::save(&app.edit_place()?, &req.seq).map_err(refuse)?;
    if req.drawn {
        app.settle();
    } else if let Some(b) = before {
        app.changed_as(b, req.name);
    }
    load(State(app)).await
}

#[derive(Deserialize)]
struct DoReq {
    change: Do,
    /// Its times are of the recording with nothing cut out: the page shows it that way.
    #[serde(default)]
    original: bool,
    /// Only asked what would come of it, by a page that says what it has itself: a drag asks
    /// on every frame, and nothing is read or kept for it.
    #[serde(default, rename = "try")]
    trial: Option<Trial>,
}

#[derive(Deserialize)]
struct Trial {
    seq: Sequence,
    plan: Vec<Seg>,
    recorded: f64,
    /// What the clips play, by their ids.
    #[serde(default)]
    media: HashMap<String, Played>,
}

#[derive(Deserialize)]
struct Played {
    kind: Option<String>,
    len: Option<f64>,
}

/// One change to the timeline: kept, one step of undo, and answered with the timeline and
/// the clips it made; or only tried.
async fn change(State(app): State<Arc<App>>, Json(req): Json<DoReq>) -> Api {
    if let Some(t) = req.trial {
        let source = |c: &Clip| {
            let m = t.media.get(&c.id)?;
            Some(Source {
                kind: board_cmd::kind(m.kind.as_deref()?),
                len: m.len,
            })
        };
        let bench = Bench {
            plan: &t.plan,
            recorded: t.recorded,
            source: &source,
        };
        let after = ops::apply(&t.seq, &bench, &req.change).map_err(refuse)?;
        return Ok(Json(json!({ "seq": after })));
    }
    app.edit_dir()?;
    let before = app.before();
    app.edit_place()?;
    let done = tokio::task::block_in_place(|| {
        let mut ctx = app.ctx()?;
        crate::clip_cmd::change(&app.home, &mut ctx, &req.change, req.original)
    })
    .map_err(refuse)?;
    match before {
        // In and out are no step to go back to.
        Some((dir, snap)) if matches!(req.change, Do::Marks { .. }) => {
            app.history(&dir).notice(&snap);
            app.settle();
        }
        Some(b) => app.changed_as(b, Some(done.name)),
        None => {}
    }
    let mut now = state(&app).map_err(refuse)?;
    now["made"] = json!(done.made);
    Ok(Json(now))
}

#[derive(Deserialize)]
struct PartReq {
    /// The project it was copied from.
    source: String,
    ranges: Vec<(f64, f64)>,
    /// Where it is pasted, in seconds of this recording; none: the end.
    at: Option<f64>,
}

/// A part of another project's recording, pasted here: one step of undo.
async fn part(State(app): State<Arc<App>>, Json(req): Json<PartReq>) -> Api {
    app.lines_free()?;
    let before = app.before();
    app.edit_place()?;
    let ctx = app.ctx().map_err(refuse)?;
    let done = tokio::task::block_in_place(|| {
        board_cmd::paste(
            &app.home,
            &app.config_path,
            &ctx,
            &req.source,
            &req.ranges,
            req.at,
        )
    });
    done.map_err(refuse)?;
    if let Some(b) = before {
        app.changed(b);
    }
    load(State(app)).await
}

#[derive(Deserialize)]
struct HearClipReq {
    id: String,
}

/// The words of a clip's sound, into the transcript where it plays: a job, one step of undo.
async fn hear_clip(State(app): State<Arc<App>>, Json(req): Json<HearClipReq>) -> Api {
    app.start("hear", move |ctx| {
        let home = ctx.home.clone();
        let s = seq::load(&ctx.place)?;
        let clip = s
            .clips
            .iter()
            .find(|c| c.id == req.id)
            .ok_or("that clip is gone")?;
        let media = board_cmd::media(&home, &ctx.dir, &s);
        let m = media.get(&clip.id).ok_or("the clip's file is not found")?;
        let speed = clip.rate() * m.read.pace;
        let (file, from) = (m.path.clone(), m.at(clip.from) / speed);
        let at = [clip.start, clip.end];
        // Past the recording the lines are the clip's: they move and go with it.
        let own =
            (clip.start >= ctx.master()?.duration_s - 0.05).then(|| board_cmd::heard_as(clip, m));
        super::keeping_lines(ctx, |ctx| {
            ac_render::edit::hear_file(ctx, &file, (from, speed), at, own.as_deref()).map(drop)
        })
    })
}

/// The transcript past the recording's end after the timeline changed: lines move and go
/// with their clips at once; what is new on the voiceover is heard by a job.
async fn voice(State(app): State<Arc<App>>) -> Api {
    if app.idle().is_err() {
        return Ok(Json(json!({ "busy": true })));
    }
    let home = app.home.clone();
    let mut ctx = app.ctx().map_err(refuse)?;
    let (due, moved) =
        tokio::task::block_in_place(|| board_cmd::voiceover(&home, &mut ctx, &[], false))
            .map_err(refuse)?;
    app.settle();
    if due > 0 {
        let _ = app.start("hear", move |ctx| {
            let home = ctx.home.clone();
            board_cmd::voiceover(&home, ctx, &[], true).map(drop)
        })?;
    }
    Ok(Json(json!({ "hearing": due > 0, "moved": moved })))
}

/// A file's name as one kept in the project: nothing that walks elsewhere.
fn plain(name: &str) -> std::result::Result<String, (StatusCode, String)> {
    let name: String = name
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or_default()
        .chars()
        .filter(|c| c.is_alphanumeric() || " -_.()".contains(*c))
        .collect();
    let name = name.trim().trim_start_matches('.').to_owned();
    if lib::kind_of(Path::new(&name)).is_none() {
        return Err(refuse("Only video, sound and picture files"));
    }
    Ok(name)
}

#[derive(Deserialize)]
struct NameReq {
    name: String,
    /// It was spoken into the editor: it goes to `clips/voice/`.
    #[serde(default)]
    voice: bool,
}

/// A file brought into the project (`imports/`), or a voice recorded for it: the body is the file.
async fn import(State(app): State<Arc<App>>, Query(req): Query<NameReq>, body: Bytes) -> Api {
    let place = if req.voice { "clips/voice" } else { "imports" };
    let dir = app.edit_dir()?.join(place);
    fs::create_dir_all(&dir).map_err(refuse)?;
    let name = plain(&req.name)?;
    let (stem, ext) = name.rsplit_once('.').unwrap_or((&name, ""));
    // The same file again is the one already there; another of its name gets a number.
    let mut to = dir.join(&name);
    let mut n = 1;
    while to.exists() && fs::read(&to).ok().as_deref() != Some(&body[..]) {
        n += 1;
        to = dir.join(format!("{stem} {n}.{ext}"));
    }
    fs::write(&to, &body).map_err(refuse)?;
    let kept = to.file_name().and_then(|n| n.to_str()).unwrap_or(&name);
    Ok(Json(
        json!({ "name": kept, "file": format!("{place}/{kept}") }),
    ))
}

/// What the project has brought in: each file with its length, size and whether it sounds.
async fn imports(State(app): State<Arc<App>>) -> Api {
    let dir = app.dir().map_err(refuse)?.join("imports");
    let config = Config::load(&app.config_path).map_err(refuse)?;
    let ffprobe = config.paths.ffmpeg.with_file_name("ffprobe");
    let mut files: Vec<_> = fs::read_dir(&dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .collect();
    files.sort();
    let all: Vec<Value> = tokio::task::block_in_place(|| {
        files
            .iter()
            .filter_map(|path| {
                let kind = lib::kind_of(path)?;
                let name = path.file_name()?.to_str()?;
                let probed = std::process::Command::new(&ffprobe)
                    .args(["-v", "error", "-of", "json"])
                    .args([
                        "-show_entries",
                        "format=duration:stream=codec_type,width,height",
                    ])
                    .arg(path)
                    .output()
                    .ok()?;
                let v: Value = serde_json::from_slice(&probed.stdout).ok()?;
                let streams = v["streams"].as_array()?;
                let seen = streams.iter().find(|s| s["codec_type"] == "video");
                let len: Option<f64> = v["format"]["duration"]
                    .as_str()
                    .and_then(|d| d.parse().ok());
                Some(json!({
                    "name": name, "file": format!("imports/{name}"), "kind": kind,
                    "len": len.filter(|_| kind != "image"),
                    "w": seen.map(|s| &s["width"]), "h": seen.map(|s| &s["height"]),
                    "sound": streams.iter().any(|s| s["codec_type"] == "audio"),
                }))
            })
            .collect()
    });
    Ok(Json(json!({ "files": all })))
}

async fn import_file(
    State(app): State<Arc<App>>,
    Query(req): Query<NameReq>,
    headers: HeaderMap,
) -> Response {
    let found = plain(&req.name).ok().zip(app.dir().ok());
    match found {
        Some((name, dir)) => file(&dir.join("imports").join(name), &headers),
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

/// A star on an imported file: a copy into the library (`favorites`), where every project
/// finds it. The watcher takes it in.
async fn import_keep(State(app): State<Arc<App>>, Json(req): Json<NameReq>) -> Api {
    let name = plain(&req.name)?;
    let from = app.dir().map_err(refuse)?.join("imports").join(&name);
    let to = crate::assets_cmd::library_dir(&app.home).join("favorites");
    fs::create_dir_all(&to).map_err(refuse)?;
    fs::copy(from, to.join(&name)).map_err(refuse)?;
    Ok(Json(json!({})))
}

/// An imported file taken out of the project; refused while a clip plays it.
async fn import_remove(State(app): State<Arc<App>>, Json(req): Json<NameReq>) -> Api {
    let dir = app.edit_dir()?;
    let name = plain(&req.name)?;
    let used = format!("imports/{name}");
    let s = seq::films::together(&dir).map_err(refuse)?;
    if s.clips.iter().any(|c| c.file.as_deref() == Some(&used)) {
        return Err(refuse("It is on the timeline: delete its clips first"));
    }
    fs::remove_file(dir.join(used)).map_err(refuse)?;
    Ok(Json(json!({})))
}

#[derive(Deserialize)]
struct CopyReq {
    /// The project the clips were copied from, and the files they play in it.
    source: String,
    files: Vec<String>,
}

/// The files of clips copied from another project, brought into this one.
async fn copied(State(app): State<Arc<App>>, Json(req): Json<CopyReq>) -> Api {
    let dir = app.edit_dir()?;
    let config = Config::load(&app.config_path).map_err(refuse)?;
    let from = crate::session_dir(&app.home, &config, Some(&req.source)).map_err(refuse)?;
    for file in &req.files {
        // Only what a project keeps of its own: nothing that walks elsewhere.
        let Some((folder, name)) = file.split_once('/') else {
            continue;
        };
        if !["elements", "imports"].contains(&folder)
            || name.contains(['/', '\\'])
            || name.contains("..")
        {
            continue;
        }
        fs::create_dir_all(dir.join(folder)).map_err(refuse)?;
        if !dir.join(file).is_file() {
            fs::copy(from.join(file), dir.join(file)).map_err(refuse)?;
        }
    }
    Ok(Json(json!({})))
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
    let (Ok(dir), Ok(place)) = (app.dir(), app.place()) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let Ok(s) = seq::load(&place) else {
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
        app.edit_place().map_err(|e| e.1)?;
        let mut ctx = app.ctx()?;
        let plan = crate::favorites::plan(&mut ctx)?;
        board_cmd::reverse(&app.home, &ctx, &plan, &req.id)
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
    match app.ctx() {
        Ok(ctx) => file(&seq::preview_path(&ctx), &headers),
        Err(_) => StatusCode::NOT_FOUND.into_response(),
    }
}

async fn final_file(State(app): State<Arc<App>>, headers: HeaderMap) -> Response {
    match app.ctx() {
        Ok(ctx) => file(&seq::out_path(&ctx), &headers),
        Err(_) => StatusCode::NOT_FOUND.into_response(),
    }
}
