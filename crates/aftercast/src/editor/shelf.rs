//! What the desktop app does with projects and series from outside a project: names, moves
//! and copies them, searches in all of them, and shows what happened in one session.

use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use ac_core::config::{self, Config, SeriesPost};
use ac_core::session::Session;
use ac_core::session_state::SessionState;
use ac_core::state::State as Kept;
use ac_post::Ctx;
use axum::extract::{Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::{Value, json};

use super::stills::still;
use super::{Api, App, file, find_project, language_code, project_dir, projects, refuse};
use crate::search::{self, Mode, Search};
use crate::sessions_view::{dir_size, duration};

const COLOURS: [&str; 4] = ["sky", "rose", "moss", "marigold"];

pub(super) fn routes() -> Router<Arc<App>> {
    Router::new()
        .route("/api/projects/rename", post(rename))
        .route("/api/projects/move", post(move_project))
        .route("/api/projects/copy", post(copy))
        .route("/api/projects/show", post(show))
        .route("/api/projects/size", get(size))
        .route("/api/clips/here", post(add_here))
        .route("/api/series", get(series).post(set_series))
        .route("/api/series/new", post(new_series))
        .route("/api/series/remove", post(remove_series))
        .route("/api/find", get(find))
        .route("/api/session", get(session))
        .route("/api/clips/find", get(find_lost))
        .route("/api/clips/moved", post(moved))
        .route("/api/around", get(around))
        .route("/media/frame", get(frame))
}

type Refused = (StatusCode, String);

/// How many clips, shorts and videos were found in the session in `dir`.
pub(super) fn found(dir: &Path) -> usize {
    ac_post::read_json::<Value>(&dir.join("ai/suggestions.json"))
        .ok()
        .and_then(|v| Some(v["items"].as_array()?.len()))
        .unwrap_or(0)
}

/// What the series `slug` sets for itself.
pub(super) fn own(app: &App, config: &Config, slug: &str) -> SeriesPost {
    SeriesPost::of(&app.home, config, slug)
        .map(|(_, own)| own)
        .unwrap_or_default()
}

#[derive(Deserialize)]
struct Named {
    name: String,
}

#[derive(Deserialize)]
struct RenameReq {
    name: String,
    title: String,
}

async fn rename(State(app): State<Arc<App>>, Json(req): Json<RenameReq>) -> Api {
    let title = req.title.trim();
    if title.is_empty() {
        return Err(refuse("a project needs a name"));
    }
    let mut session = Session::open(&project_dir(&app, &req.name)?).map_err(refuse)?;
    session.meta.title_at_start = Some(title.to_owned());
    session.save().map_err(refuse)?;
    projects(State(app)).await
}

#[derive(Deserialize)]
struct MoveReq {
    name: String,
    series: String,
}

async fn move_project(State(app): State<Arc<App>>, Json(req): Json<MoveReq>) -> Api {
    let dir = project_dir(&app, &req.name)?;
    let config = Config::load(&app.config_path).map_err(refuse)?;
    app.let_go(&req.name, &dir)?;
    let moved = Session::open(&dir)
        .and_then(|s| s.move_to(&app.home, &config, &req.series))
        .map_err(refuse)?;
    Ok(Json(json!({ "name": moved.name() })))
}

async fn copy(State(app): State<Arc<App>>, Json(req): Json<Named>) -> Api {
    let dir = project_dir(&app, &req.name)?;
    let config = Config::load(&app.config_path).map_err(refuse)?;
    let home = app.home.clone();
    let made = tokio::task::spawn_blocking(move || Session::open(&dir)?.copy(&home, &config));
    let made = made.await.map_err(refuse)?.map_err(refuse)?;
    Ok(Json(json!({ "name": made.name() })))
}

/// Opens the project's folder in the file manager.
async fn show(State(app): State<Arc<App>>, Json(req): Json<Named>) -> Api {
    open::that_detached(project_dir(&app, &req.name)?).map_err(refuse)?;
    Ok(Json(json!({})))
}

async fn size(State(app): State<Arc<App>>, Query(req): Query<Named>) -> Api {
    let bytes = dir_size(&project_dir(&app, &req.name)?);
    Ok(Json(json!({ "bytes": bytes })))
}

#[derive(Deserialize)]
struct HereReq {
    paths: Vec<std::path::PathBuf>,
}

/// Adds recordings of this computer to the open project where they are: nothing is copied.
async fn add_here(State(app): State<Arc<App>>, Json(req): Json<HereReq>) -> Api {
    app.idle()?;
    let session = Session::open(&app.dir().map_err(refuse)?).map_err(refuse)?;
    if super::is_stream(&session) {
        return Err(refuse(super::STREAM_CLIPS));
    }
    crate::project_cmd::add(&session, &req.paths).map_err(refuse)?;
    super::project(State(app)).await
}

/// The recording that has to be there to play the project and is not: which clip it is, its
/// name, and the folder it was in. A project whose files were joined plays without them.
pub(super) fn lost(ctx: &Ctx) -> Option<Value> {
    let master = ctx.master().ok()?;
    let path = ctx.dir.join(&master.path);
    if path.is_file() {
        return None;
    }
    let index = ctx.recordings.iter().position(|r| r.path == master.path)?;
    Some(json!({
        "index": index,
        "name": path.file_name().map(|n| n.to_string_lossy()),
        "folder": path.parent(),
        "seconds": master.duration_s,
    }))
}

/// How far a file's length may be from the one it stands for.
const SAME_S: f64 = 0.5;

fn seconds(ctx: &Ctx, path: &Path) -> Option<f64> {
    let info = ac_post::tool::probe(ctx, path).ok()?;
    info["format"]["duration"].as_str()?.parse().ok()
}

/// Files called `name` in `dir` and the folders in it, at most `deep` levels down.
fn named(dir: &Path, name: &std::ffi::OsStr, deep: u8, out: &mut Vec<PathBuf>) {
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        // A link is not followed: it may lead back up.
        match e.file_type() {
            Ok(t) if t.is_dir() && deep > 0 => named(&e.path(), name, deep - 1, out),
            Ok(t) if t.is_file() && e.file_name().eq_ignore_ascii_case(name) => out.push(e.path()),
            _ => {}
        }
    }
}

#[derive(Deserialize)]
struct Which {
    index: usize,
}

/// The clip and how long it is.
fn clip(ctx: &Ctx, index: usize) -> Result<(PathBuf, f64), Refused> {
    let r = ctx.recordings.get(index).ok_or(refuse("no such clip"))?;
    let files = ctx.master().map_err(refuse)?.files;
    let known = files.iter().find(|f| f.path == r.path);
    let known = known.ok_or(refuse("this recording was never read: add it again"))?;
    Ok((PathBuf::from(&r.path), known.duration_s))
}

/// Looks for a recording that is not where it was: on the other drives, beside the other
/// projects' recordings, and in the folders people keep such files in.
async fn find_lost(State(app): State<Arc<App>>, Query(req): Query<Which>) -> Api {
    let ctx = app.ctx().map_err(refuse)?;
    let (path, length) = clip(&ctx, req.index)?;
    let found = tokio::task::spawn_blocking(move || {
        let name = path.file_name()?.to_owned();
        let mut all = Vec::new();
        let old = path.to_string_lossy().into_owned();
        if old.get(1..2) == Some(":") {
            let drives =
                (b'A'..=b'Z').map(|d| PathBuf::from(format!("{}{}", d as char, &old[1..])));
            all.extend(drives.filter(|p| p.is_file()));
        }
        let mut dirs = vec![(ctx.media("clips"), 0)];
        for s in Session::list(&ctx.home, &ctx.config) {
            let recs = ac_core::recordings::Recordings::load(&s.recordings_file());
            for r in recs.map(|r| r.files).unwrap_or_default() {
                dirs.extend(Path::new(&r.path).parent().map(|p| (p.to_owned(), 1)));
            }
        }
        if let Some(own) = std::env::home_dir() {
            for d in ["Downloads", "Videos", "Music", "Documents", "Desktop"] {
                dirs.push((own.join(d), 3));
            }
        }
        dirs.sort_by(|a, b| (&a.0, b.1).cmp(&(&b.0, a.1)));
        dirs.dedup_by(|a, b| a.0 == b.0);
        for (d, deep) in dirs {
            named(&d, &name, deep, &mut all);
        }
        all.into_iter()
            .find(|p| seconds(&ctx, p).is_some_and(|s| (s - length).abs() < SAME_S))
    });
    let found = found.await.map_err(refuse)?;
    Ok(Json(
        json!({ "path": found, "folder": found.as_deref().and_then(Path::parent) }),
    ))
}

#[derive(Deserialize)]
struct MovedReq {
    index: usize,
    path: PathBuf,
}

/// The recording is somewhere else now. The edit stays: only the same recording is taken.
async fn moved(State(app): State<Arc<App>>, Json(req): Json<MovedReq>) -> Api {
    app.idle()?;
    let ctx = app.ctx().map_err(refuse)?;
    let (old, length) = clip(&ctx, req.index)?;
    let new = std::path::absolute(&req.path).map_err(refuse)?;
    let is = seconds(&ctx, &new).ok_or(refuse("this file cannot be played"))?;
    if (is - length).abs() >= SAME_S {
        let say = ac_core::time::hms;
        return Err(refuse(format!(
            "This is another recording: it lasts {}, the one missing {}",
            say(is),
            say(length)
        )));
    }
    let (old, new) = (old.to_string_lossy(), new.to_string_lossy().into_owned());
    let file = ctx.session.recordings_file();
    let mut all = ac_core::recordings::Recordings::load(&file).map_err(refuse)?;
    for r in all.files.iter_mut().filter(|r| r.path == old) {
        r.path.clone_from(&new);
    }
    let mut master = ctx.master().map_err(refuse)?;
    for path in
        std::iter::once(&mut master.path).chain(master.files.iter_mut().map(|f| &mut f.path))
    {
        if *path == old {
            path.clone_from(&new);
        }
    }
    ac_post::write_json(&ctx.media("master.json"), &master).map_err(refuse)?;
    all.save(&file).map_err(refuse)?;
    super::project(State(app)).await
}

#[derive(Deserialize)]
struct SeriesQuery {
    slug: String,
}

/// One series: what it sets for itself, what it gets when it does not, and its size.
async fn series(State(app): State<Arc<App>>, Query(req): Query<SeriesQuery>) -> Api {
    one_series(&app, &req.slug).map(Json)
}

fn load(app: &App) -> Result<(Config, Kept), Refused> {
    let config = Config::load(&app.config_path).map_err(refuse)?;
    let kept = Kept::load(&app.home.state_file()).map_err(refuse)?;
    Ok((config, kept))
}

fn find_series(
    config: &Config,
    kept: &Kept,
    slug: &str,
) -> Result<ac_core::series::Series, Refused> {
    kept.series_list(config)
        .into_iter()
        .find(|s| s.slug == slug)
        .ok_or_else(|| refuse(format!("no series {slug}")))
}

fn one_series(app: &App, slug: &str) -> Result<Value, Refused> {
    let (config, kept) = load(app)?;
    let s = find_series(&config, &kept, slug)?;
    let episodes = Session::of_series(&app.home, &config, &kept, slug);
    let own = own(app, &config, slug);
    let templates = app.home.path(&config.paths.templates);
    Ok(json!({
        "slug": s.slug,
        "name": s.name,
        "next": s.next_episode,
        "main": slug == ac_core::series::default_slug(&config),
        "episodes": episodes.len(),
        "bytes": episodes.iter().map(|e| dir_size(&e.dir)).sum::<u64>(),
        "seconds": episodes.iter().filter_map(|e| duration(&e.dir)).sum::<f64>(),
        "since": episodes.first().map(|e| e.meta.created_at),
        "colour": own.colour,
        "language": own.language.unwrap_or(config.post.language),
        "words": own.words.unwrap_or_default(),
        "pause_max_s": own.pause_max_s,
        // Its own text for descriptions, or another template of the usual ones.
        "description": fs::read_dir(templates.join(slug))
            .is_ok_and(|d| d.flatten().any(|f| f.file_name() != "post.toml")),
    }))
}

#[derive(Default, Deserialize)]
struct SeriesReq {
    slug: String,
    name: Option<String>,
    #[serde(flatten)]
    set: SeriesSet,
}

/// What a series keeps for its episodes; what is left out stays as it is.
#[derive(Default, Deserialize)]
#[serde(default)]
struct SeriesSet {
    colour: Option<String>,
    language: Option<String>,
    words: Option<Vec<String>>,
    /// The longest pause a new edit leaves; 0 leaves them all.
    pause_max_s: Option<f64>,
}

impl SeriesSet {
    fn save(self, app: &App, config: &Config, slug: &str) -> Result<(), Refused> {
        use config::Value::{Float, List, Text};
        let mut values = Vec::new();
        if let Some(colour) = self.colour {
            if !COLOURS.contains(&colour.as_str()) {
                return Err(refuse(format!("no colour {colour}")));
            }
            values.push(("colour", Some(Text(colour))));
        }
        if let Some(language) = self.language {
            values.push(("language", Some(Text(language_code(&language)?))));
        }
        if let Some(words) = self.words {
            let words: Vec<String> = words
                .iter()
                .map(|w| w.trim().to_owned())
                .filter(|w| !w.is_empty())
                .collect();
            values.push(("words", (!words.is_empty()).then_some(List(words))));
        }
        if let Some(max) = self.pause_max_s {
            if !(0.0..=60.0).contains(&max) {
                return Err(refuse("a pause is 0 to 60 seconds"));
            }
            values.push(("pause_max_s", (max > 0.0).then_some(Float(max))));
        }
        if values.is_empty() {
            return Ok(());
        }
        let (path, _) = SeriesPost::of(&app.home, config, slug).map_err(refuse)?;
        SeriesPost::save(&path, values).map_err(refuse)
    }
}

async fn set_series(State(app): State<Arc<App>>, Json(req): Json<SeriesReq>) -> Api {
    let (config, mut kept) = load(&app)?;
    let mut s = find_series(&config, &kept, &req.slug)?;
    if let Some(name) = req.name.as_deref().map(str::trim) {
        if name.is_empty() {
            return Err(refuse("a series needs a name"));
        }
        if kept
            .series_find(&config, name)
            .is_some_and(|o| o.slug != s.slug)
        {
            return Err(refuse(format!("there is already a series {name}")));
        }
        // The slug stays: folders, templates and links go by it.
        if req.slug == ac_core::series::default_slug(&config) {
            let name = config::Value::Text(name.to_owned());
            config::set_value(&app.config_path, "channel.series", Some(name)).map_err(refuse)?;
        } else {
            name.clone_into(&mut s.name);
            kept.series_put(&config, &s);
            kept.save(&app.home.state_file()).map_err(refuse)?;
        }
    }
    req.set.save(&app, &config, &req.slug)?;
    one_series(&app, &req.slug).map(Json)
}

#[derive(Deserialize)]
struct NewSeriesReq {
    name: String,
    /// The number of its first episode.
    first: Option<u32>,
    /// A series whose templates (description, overlays) this one starts with.
    like: Option<String>,
    #[serde(flatten)]
    set: SeriesSet,
}

async fn new_series(State(app): State<Arc<App>>, Json(req): Json<NewSeriesReq>) -> Api {
    let (config, mut kept) = load(&app)?;
    let from = req.like.as_deref().map(|l| find_series(&config, &kept, l));
    let from = from.transpose()?;
    let mut s = kept
        .series_add(&config, &req.name, None, None)
        .map_err(refuse)?;
    s.next_episode = req.first.unwrap_or(1).max(1);
    kept.series_put(&config, &s);
    let templates = app.home.path(&config.paths.templates);
    if let Some(from) = from {
        let from = templates.join(from.slug);
        if from.is_dir() {
            copy_dir(&from, &templates.join(&s.slug)).map_err(refuse)?;
        }
    }
    kept.save(&app.home.state_file()).map_err(refuse)?;
    req.set.save(&app, &config, &s.slug)?;
    one_series(&app, &s.slug).map(Json)
}

fn copy_dir(from: &Path, to: &Path) -> std::io::Result<()> {
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from)?.flatten() {
        let dest = to.join(entry.file_name());
        if entry.path().is_dir() {
            copy_dir(&entry.path(), &dest)?;
        } else {
            fs::copy(entry.path(), dest)?;
        }
    }
    Ok(())
}

#[derive(Deserialize)]
struct RemoveSeriesReq {
    slug: String,
    /// How many episodes the page said would go: more since, and nothing is deleted.
    episodes: usize,
}

/// Forgets a series and deletes its episodes.
async fn remove_series(State(app): State<Arc<App>>, Json(req): Json<RemoveSeriesReq>) -> Api {
    let (config, kept) = load(&app)?;
    let s = find_series(&config, &kept, &req.slug)?;
    if s.slug == ac_core::series::default_slug(&config) {
        return Err(refuse("the channel's own series stays; rename it instead"));
    }
    let doomed = Session::of_series(&app.home, &config, &kept, &s.slug);
    if doomed.len() != req.episodes {
        return Err(refuse("the series has changed since: look again"));
    }
    for e in &doomed {
        // Refuses a live one too.
        app.let_go(&e.name(), &project_dir(&app, &e.name())?)?;
    }
    Session::prune(&app.home, &config, &s.slug, true).map_err(refuse)?;
    projects(State(app)).await
}

#[derive(Deserialize)]
struct FindQuery {
    q: String,
    #[serde(default)]
    series: String,
    /// `7d`, `30d`, a day: only sessions from then on.
    #[serde(default)]
    since: String,
    #[serde(default)]
    meaning: bool,
}

/// How many of each search there can be in the list.
const MOST: usize = 300;

/// `/api/find`: what was said, typed, chatted or shown, in every session.
async fn find(State(app): State<Arc<App>>, Query(req): Query<FindQuery>) -> Api {
    let some = |s: String| Some(s).filter(|s| !s.is_empty());
    let look = Search {
        query: req.q,
        series: some(req.series),
        since: some(req.since),
        mode: if req.meaning { Mode::All } else { Mode::Fast },
        limit: MOST,
        ..Search::default()
    };
    // Reading what changed since the last search, and the model of meaning, take a while.
    let got = tokio::task::spawn_blocking(move || {
        let config = Config::load(&app.config_path).map_err(|e| e.to_string())?;
        let mut got = search::search(&app.home, &config, &look).map_err(|e| e.to_string())?;
        // What was said is found in passages of some lines: the line itself is shown.
        let words = look.query.to_lowercase();
        let words: Vec<&str> = words.split_whitespace().collect();
        let mut said: HashMap<String, Vec<Line>> = HashMap::new();
        for p in got.passages.iter_mut().filter(|p| p.kind == "spoken") {
            let all = said.entry(p.session.clone()).or_insert_with(|| {
                find_project(&app.home, &app.config_path, &p.session)
                    .map(|dir| lines(&dir))
                    .unwrap_or_default()
            });
            let has = |l: &Line| {
                let text = l.text.to_lowercase();
                words.iter().filter(|w| text.contains(**w)).count()
            };
            let near = all
                .iter()
                .filter(|l| l.start >= p.start && l.start <= p.end);
            // The first of the best: `max_by_key` gives the last.
            if let Some(l) = near.rev().max_by_key(|l| has(l)).filter(|l| has(l) > 0) {
                (p.start, p.text) = (l.start, l.text.trim().to_owned());
            }
        }
        Ok::<_, String>(got)
    });
    let got = got.await.map_err(refuse)?.map_err(refuse)?;
    let sessions: Vec<_> = got.sessions.iter().map(|s| &s.name).collect();
    let hits: Vec<Value> = got.passages.iter().map(|p| {
        json!({ "name": p.session, "kind": p.kind, "who": p.who, "at": p.start, "text": p.text })
    }).collect();
    Ok(Json(
        json!({ "sessions": sessions, "hits": hits, "notes": got.notes }),
    ))
}

/// A line of the transcript.
#[derive(Deserialize)]
struct Line {
    start: f64,
    text: String,
}

#[derive(Default, Deserialize)]
struct Lines {
    segments: Vec<Line>,
}

fn lines(dir: &Path) -> Vec<Line> {
    ac_post::read_json::<Lines>(&dir.join("derived/words.json"))
        .unwrap_or_default()
        .segments
}

#[derive(Deserialize)]
struct At {
    t: f64,
}

/// What was said around a moment of the open project: the line there, between those near it.
async fn around(State(app): State<Arc<App>>, Query(req): Query<At>) -> Api {
    let all = lines(&app.dir().map_err(refuse)?);
    let at = all
        .iter()
        .rposition(|l| l.start <= req.t + 0.05)
        .unwrap_or(0);
    let near: Vec<Value> = all
        .iter()
        .enumerate()
        .skip(at.saturating_sub(1))
        .take(if at == 0 { 2 } else { 3 })
        .map(|(i, l)| json!({ "at": l.start, "text": l.text.trim(), "here": i == at }))
        .collect();
    Ok(Json(json!({ "lines": near })))
}

/// What happened in the open project, for looking back at it.
async fn session(State(app): State<Arc<App>>) -> Api {
    let ctx = app.ctx().map_err(refuse)?;
    let dir = &ctx.dir;
    // What was said is read by line, not by the longer passages the search has.
    let said = lines(dir)
        .into_iter()
        .map(|l| json!({ "kind": "spoken", "at": l.start, "text": l.text.trim() }));
    let rest = ac_library::passages(dir)
        .into_iter()
        .filter(|p| p.kind != "spoken")
        .map(|p| json!({ "kind": p.kind, "at": p.start, "who": p.who, "text": p.text }));
    let happened: Vec<Value> = said.chain(rest).collect();
    let steps: BTreeMap<&str, &str> = ac_post::steps(&ctx)
        .into_iter()
        .map(|(stage, state)| (stage.name(), state))
        .collect();
    let events = ac_core::event::read_events(&ctx.session.events_file()).unwrap_or_default();
    let state = SessionState::from_events(&events);
    let anchors = &ctx.session.meta.anchors;
    let live = anchors
        .yt_actual_start
        .zip(anchors.yt_actual_end)
        .map(|(from, to)| to.secs_since(from));
    let secrets = ac_post::read_json::<Vec<Value>>(&ctx.derived("secrets.json")).ok();
    let frames = ac_post::read_json::<Value>(&ctx.derived("frames.json")).ok();
    Ok(Json(json!({
        "name": ctx.session.name(),
        "title": ctx.session.meta.title_at_start,
        "episode": ctx.session.meta.episode,
        "created": ctx.session.meta.created_at,
        "stream": ctx.session.meta.platform != "local" && !ctx.session.meta.is_recording(),
        "seconds": duration(dir),
        "live": live,
        "happened": happened,
        "notes": state.notes.len() + state.marks.len(),
        "steps": steps,
        "frames": frames.and_then(|f| Some(f["frames"].as_array()?.len())),
        "secrets": secrets.map(|s| s.len()),
        "found": found(dir),
        "shorts": super::shorts(dir),
        "bytes": dir_size(dir),
    })))
}

#[derive(Deserialize)]
struct FrameReq {
    #[serde(default)]
    t: f64,
    clip: Option<String>,
    at: Option<f64>,
}

/// `/media/frame?t=`: what was on screen then, of the pictures taken after the stream.
/// With `?clip=&at=` the exact frame that clip shows there.
async fn frame(
    State(app): State<Arc<App>>,
    Query(req): Query<FrameReq>,
    headers: HeaderMap,
) -> Response {
    if let (Some(clip), Some(at)) = (req.clip, req.at) {
        let made = tokio::task::spawn_blocking(move || still(&app, &clip, at)).await;
        return match made.map_err(|e| e.to_string()).and_then(|m| m) {
            Ok(path) => file(&path, &headers),
            Err(e) => refuse(e).into_response(),
        };
    }
    #[derive(Deserialize)]
    struct Frame {
        t: f64,
        file: String,
    }
    #[derive(Deserialize)]
    struct Frames {
        frames: Vec<Frame>,
    }
    let near = app.dir().ok().and_then(|dir| {
        let all: Frames = ac_post::read_json(&dir.join("derived/frames.json")).ok()?;
        let best = all
            .frames
            .into_iter()
            .min_by(|a, b| (a.t - req.t).abs().total_cmp(&(b.t - req.t).abs()))?;
        let path = dir.join("derived/frames").join(best.file);
        path.is_file().then_some(path)
    });
    match near {
        Some(path) => file(&path, &headers),
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

#[cfg(test)]
mod tests {
    use super::super::Desk;
    use super::*;
    use ac_core::Home;
    use axum::body::Body;
    use axum::extract::Request;
    use http_body_util::BodyExt;

    #[test]
    fn projects_are_named_copied_and_moved_between_series() {
        let dir = tempfile::tempdir().unwrap();
        let home = Home::resolve(Some(dir.path().join("home"))).unwrap();
        home.init().unwrap();
        let desk = Desk::new(&home, &home.config_file());
        let ask = async |uri: &str, body: Option<Value>| {
            let req = Request::builder()
                .method(if body.is_some() { "POST" } else { "GET" })
                .uri(uri)
                .header("content-type", "application/json")
                .header("x-aftercast", "1");
            let body = Body::from(body.unwrap_or_default().to_string());
            let res = desk.call(req.body(body).unwrap()).await;
            let ok = res.status().is_success();
            let bytes = res.into_body().collect().await.unwrap().to_bytes();
            let text = || json!(String::from_utf8_lossy(&bytes));
            let value = serde_json::from_slice(&bytes).unwrap_or_else(|_| text());
            if ok { Ok(value) } else { Err(value) }
        };
        tokio::runtime::Runtime::new().unwrap().block_on(async {
            let new = json!({ "name": "Late Night Builds", "first": 7, "colour": "moss",
                "language": "en", "words": ["tokio", " "], "pause_max_s": 0.6 });
            let made = ask("/api/series/new", Some(new.clone())).await.unwrap();
            assert_eq!((&made["next"], &made["colour"]), (&json!(7), &json!("moss")));
            assert_eq!(made["words"], json!(["tokio"]));
            assert!(ask("/api/series/new", Some(new)).await.is_err());
            let slug = made["slug"].as_str().unwrap();

            let new = json!({ "title": "One", "series": slug });
            let one = ask("/api/projects", Some(new)).await.unwrap();
            let one = one["name"].as_str().unwrap().to_owned();
            assert!(one.ends_with("ep007"), "{one}");
            let folder = project_dir_of(&home, &one);
            fs::create_dir_all(folder.join("media/clips")).unwrap();
            fs::write(folder.join("media/clips/a.wav"), "sound").unwrap();
            fs::create_dir_all(folder.join("out")).unwrap();
            let clip = json!([{ "path": folder.join("media/clips/a.wav"), "start": "2026-12-26T00:00:00Z" }]);
            fs::write(folder.join("media/recordings.json"), clip.to_string()).unwrap();

            // The copy stands on its own: its clip is in its own folder.
            let two = ask("/api/projects/copy", Some(json!({ "name": one }))).await.unwrap();
            let two = two["name"].as_str().unwrap().to_owned();
            let copied = project_dir_of(&home, &two);
            assert!(two.ends_with("ep008") && !copied.join("out").exists());
            assert_eq!(fs::read(copied.join("media/clips/a.wav")).unwrap(), b"sound");
            let clips = fs::read_to_string(copied.join("media/recordings.json")).unwrap();
            assert!(clips.contains(&two) && !clips.contains(&one), "{clips}");

            let named = json!({ "name": two, "title": " Two " });
            let list = ask("/api/projects/rename", Some(named)).await.unwrap();
            assert_eq!(list["projects"][0]["title"], "Two");
            let to = json!({ "name": two, "series": "idd" });
            let moved = ask("/api/projects/move", Some(to)).await.unwrap();
            assert!(!copied.exists() && moved["name"] != json!(two));

            let set = json!({ "slug": slug, "name": "Night Builds", "colour": "sky" });
            let set = ask("/api/series", Some(set)).await.unwrap();
            assert_eq!((&set["name"], &set["episodes"]), (&json!("Night Builds"), &json!(1)));
            assert!(ask("/api/series", Some(json!({ "slug": slug, "colour": "teal" }))).await.is_err());

            // Removed only as it was shown, and never the channel's own.
            let remove = async |slug: &str, episodes: usize| {
                let body = json!({ "slug": slug, "episodes": episodes });
                ask("/api/series/remove", Some(body)).await
            };
            assert!(remove(slug, 0).await.is_err() && remove("idd", 1).await.is_err());
            assert!(folder.exists());
            let left = remove(slug, 1).await.unwrap();
            assert!(!folder.exists());
            assert_eq!(left["projects"].as_array().unwrap().len(), 1);
        });
    }

    fn project_dir_of(home: &Home, name: &str) -> std::path::PathBuf {
        super::super::find_project(home, &home.config_file(), name).unwrap()
    }

    #[test]
    fn a_search_finds_what_was_said_and_the_lines_around_it() {
        let dir = tempfile::tempdir().unwrap();
        let home = Home::resolve(Some(dir.path().join("home"))).unwrap();
        home.init().unwrap();
        let made = crate::project_cmd::new(
            &home,
            &home.config_file(),
            None,
            crate::project_cmd::Meta::default(),
            &[],
        )
        .unwrap();
        let line = |t: f64, text: &str| json!({ "start": t, "end": t + 2.0, "text": text });
        fs::create_dir_all(made.dir.join("derived")).unwrap();
        let words = json!({ "segments": [line(0.0, "so I pass it in"),
            line(5.0, "the borrow checker says no"), line(10.0, "who owns it now")] });
        fs::write(made.dir.join("derived/words.json"), words.to_string()).unwrap();
        let app = App::new(
            &home,
            &home.config_file(),
            Some(made.dir.clone()),
            Default::default(),
            super::super::Open::default(),
        );
        tokio::runtime::Runtime::new().unwrap().block_on(async {
            let q = FindQuery {
                q: "borrow checker".into(),
                series: String::new(),
                since: String::new(),
                meaning: false,
            };
            let got = find(State(Arc::clone(&app)), Query(q)).await.unwrap().0;
            assert_eq!(got["hits"][0]["kind"], "spoken");
            assert_eq!(got["hits"][0]["name"], json!(made.name()));
            assert_eq!(
                got["hits"][0]["at"], 5.0,
                "the line, not the passage it is in"
            );
            let near = around(State(Arc::clone(&app)), Query(At { t: 6.0 }))
                .await
                .unwrap()
                .0;
            let here: Vec<_> = near["lines"]
                .as_array()
                .unwrap()
                .iter()
                .map(|l| l["here"] == true)
                .collect();
            assert_eq!(here, [false, true, false]);
            let all = session(State(app)).await.unwrap().0;
            assert_eq!(all["happened"].as_array().unwrap().len(), 3);
        });
    }
}
