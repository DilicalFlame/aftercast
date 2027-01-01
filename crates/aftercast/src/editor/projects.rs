//! The projects on the shelf: listed, opened, made, deleted, and clips taken out of one.

use super::*;

/// The projects (every episode of every series, streams too, newest first) and the series,
/// the current one first.
pub(super) async fn projects(State(app): State<Arc<App>>) -> Api {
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
pub(super) fn touched(dir: &Path) -> u64 {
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
pub(super) fn shorts(dir: &Path) -> usize {
    fs::read_dir(dir.join("out/shorts")).map_or(0, |d| {
        d.flatten()
            .filter(|e| rendered(&e.path()).is_some())
            .count()
    })
}

/// A still picture that stands for the project in `dir`: the thumbnail of a video made from
/// it, or what was on screen in the middle of the recording.
pub(super) fn cover(dir: &Path) -> Option<PathBuf> {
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
pub(super) async fn cover_file(State(app): State<Arc<App>>, headers: HeaderMap) -> Response {
    match app.dir().ok().and_then(|d| cover(&d)) {
        Some(path) => file(&path, &headers),
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

#[derive(Deserialize)]
pub(super) struct NewReq {
    pub(super) title: String,
    pub(super) language: Option<String>,
    /// Slug of the series; none: the one used last.
    pub(super) series: Option<String>,
    /// Name of a series to make for it, instead of `series`.
    pub(super) new_series: Option<String>,
}

/// Makes an empty project and opens it.
pub(super) async fn new_project(State(app): State<Arc<App>>, Json(req): Json<NewReq>) -> Api {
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
pub(super) fn project_dir(
    app: &App,
    name: &str,
) -> std::result::Result<PathBuf, (StatusCode, String)> {
    find_project(&app.home, &app.config_path, name)
}

pub(super) fn find_project(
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
pub(super) fn recorded(ctx: &Ctx) -> bool {
    (ctx.session.meta.is_recording() || !is_stream(&ctx.session)) && !ctx.recordings.is_empty()
}

/// Chapters can be placed: on the recording, or on the VOD once YouTube said when it began.
pub(super) fn timed(ctx: &Ctx) -> bool {
    recorded(ctx) || ctx.session.meta.anchors.yt_actual_start.is_some()
}

/// Seconds into the video for wall time `t`: the recording's for a recording, else the VOD's.
pub(super) fn video_t(ctx: &Ctx, t: ac_core::time::Timestamp) -> Option<f64> {
    if recorded(ctx) {
        return ac_core::time::rec_t(&ctx.recordings, t);
    }
    let anchors = &ctx.session.meta.anchors;
    anchors
        .yt_actual_start
        .map(|start| ac_core::time::vod_t(t, start, anchors.vod_offset_ms))
}

/// A stream's session: its media are OBS recordings, not clips brought to a project.
pub(super) fn is_stream(session: &Session) -> bool {
    session.meta.platform != "local"
}

pub(super) const STREAM_CLIPS: &str =
    "a stream's recordings stay as they are: no clips to add or take out";

#[derive(Deserialize)]
pub(super) struct OpenReq {
    /// None goes back to the list.
    pub(super) name: Option<String>,
}

pub(super) async fn open_project(State(app): State<Arc<App>>, Json(req): Json<OpenReq>) -> Api {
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
pub(super) fn follow_lines(app: &App) {
    if let Ok(mut ctx) = app.ctx()
        && !edit::chunks_stale(&ctx)
    {
        let _ = edit::transcript(&mut ctx);
    }
}

#[derive(Deserialize)]
pub(super) struct DeleteReq {
    pub(super) name: String,
}

/// Deletes a project's folder: everything in it, the clips added through the page too.
pub(super) async fn delete_project(State(app): State<Arc<App>>, Json(req): Json<DeleteReq>) -> Api {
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
pub(super) struct ClipQuery {
    pub(super) name: String,
}

/// Adds the audio file in the body to the project, after the clips it has: kept in the
/// project's `media/clips`. It is in the audio after the next Prepare.
pub(super) async fn add_clip(
    State(app): State<Arc<App>>,
    Query(q): Query<ClipQuery>,
    body: Body,
) -> Api {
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
pub(super) struct ClipRemove {
    /// Position among the project's clips, from 0.
    pub(super) index: usize,
}

/// Takes a clip out of the project. Everything after it moves earlier, so it is refused
/// while the edit has anything in or after the clip.
pub(super) async fn remove_clip(State(app): State<Arc<App>>, Json(req): Json<ClipRemove>) -> Api {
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
pub(super) struct HearReq {
    /// Source seconds.
    pub(super) range: [f64; 2],
    /// For this once: another model, and where it runs.
    pub(super) model: Option<String>,
    pub(super) online: Option<bool>,
}

/// Hears a stretch again, as it is set up or with another model for this once.
pub(super) async fn hear_again(State(app): State<Arc<App>>, Json(req): Json<HearReq>) -> Api {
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
