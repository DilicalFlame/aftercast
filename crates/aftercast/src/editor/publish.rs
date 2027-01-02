//! What goes to YouTube: the title, the description and its chapters, the prompts that
//! write them.

use super::*;

#[derive(Deserialize)]
pub(super) struct LineReq {
    /// The line, counted from 1.
    pub(super) n: usize,
    pub(super) text: String,
}

/// A line written again by hand. Every transcript file follows.
pub(super) async fn set_line(State(app): State<Arc<App>>, Json(req): Json<LineReq>) -> Api {
    app.edit_dir()?;
    let mut ctx = app.ctx().map_err(refuse)?;
    edit::rewrite_line(&mut ctx, req.n, &req.text).map_err(refuse)?;
    project(State(app)).await
}

/// What a stream shows on YouTube: its chapters and its description.
pub(super) struct Published {
    pub(super) state: ac_core::session_state::SessionState,
    pub(super) chapters: Vec<ac_template::chapters::Chapter>,
    pub(super) readme: String,
    /// The description the README renders to, or why it does not.
    pub(super) description: std::result::Result<String, String>,
}

pub(super) fn published(ctx: &Ctx) -> std::result::Result<Published, String> {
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
pub(super) fn edit_plan(ctx: &Ctx) -> std::result::Result<Option<Vec<edit::Seg>>, String> {
    let (Ok(master), Ok(lines)) = (
        ctx.master(),
        ac_post::read_json::<edit::Chunks>(&ctx.derived("chunks.json")),
    ) else {
        return Ok(None);
    };
    let cuts = edit::load(&ctx.dir)?;
    Ok(Some(edit::plan(&cuts, &lines.chunks, master.duration_s)))
}

pub(super) fn pushed_file(ctx: &Ctx) -> PathBuf {
    ctx.session.render_dir().join("description.pushed.txt")
}

pub(super) async fn publish(State(app): State<Arc<App>>) -> Api {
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
pub(super) struct ChapterReq {
    /// The chapter to change; none: a new one.
    pub(super) cid: Option<String>,
    pub(super) title: Option<String>,
    /// Where it starts, in seconds of the video on YouTube.
    pub(super) vod_t: Option<f64>,
    #[serde(default)]
    pub(super) delete: bool,
}

pub(super) async fn set_chapter(State(app): State<Arc<App>>, Json(req): Json<ChapterReq>) -> Api {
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
pub(super) fn change_chapter(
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
pub(super) fn wall_of(ctx: &Ctx, t: f64) -> Option<ac_core::time::Timestamp> {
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
pub(super) const PROMPTS: &str = "state/prompts.json";

pub(super) const FIRST_PROMPTS: [(&str, &str); 7] = [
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
pub(super) struct Prompt {
    pub(super) id: String,
    pub(super) title: String,
    pub(super) text: String,
}

pub(super) fn load_prompts(home: &Home) -> Vec<Prompt> {
    ac_post::read_json(&home.join(PROMPTS)).unwrap_or_else(|_| {
        let first = |(n, (title, text)): (usize, &(&str, &str))| Prompt {
            id: format!("first{n}"),
            title: (*title).into(),
            text: (*text).into(),
        };
        FIRST_PROMPTS.iter().enumerate().map(first).collect()
    })
}

pub(super) async fn prompts(State(app): State<Arc<App>>) -> Json<Value> {
    Json(json!(load_prompts(&app.home)))
}

#[derive(Deserialize)]
pub(super) struct PromptReq {
    /// Kept: with the id of one that is there it takes its place, else it is new.
    pub(super) save: Option<Prompt>,
    pub(super) remove: Option<String>,
    /// The first ones again, in place of all that is kept.
    #[serde(default)]
    pub(super) reset: bool,
}

pub(super) async fn set_prompts(State(app): State<Arc<App>>, Json(req): Json<PromptReq>) -> Api {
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
pub(super) struct OffsetReq {
    pub(super) offset_ms: i64,
}

/// Every time on the video moved by the same amount: what calibrating against YouTube's
/// copy measures, set by hand.
pub(super) async fn set_offset(State(app): State<Arc<App>>, Json(req): Json<OffsetReq>) -> Api {
    app.idle()?;
    let mut ctx = app.ctx().map_err(refuse)?;
    ctx.session.meta.anchors.vod_offset_ms = req.offset_ms.clamp(-600_000, 600_000);
    ctx.session.save().map_err(refuse)?;
    publish(State(app)).await
}

#[derive(Deserialize)]
pub(super) struct ReadmeReq {
    pub(super) text: String,
}

pub(super) async fn set_readme(State(app): State<Arc<App>>, Json(req): Json<ReadmeReq>) -> Api {
    let ctx = app.ctx().map_err(refuse)?;
    let before = app.before();
    ac_core::write_atomic(&ctx.session.readme(), &req.text).map_err(refuse)?;
    if let Some(b) = before {
        app.changed(b);
    }
    publish(State(app)).await
}

/// Sends the description to the stream's video on YouTube.
pub(super) async fn push_description(State(app): State<Arc<App>>) -> Api {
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
