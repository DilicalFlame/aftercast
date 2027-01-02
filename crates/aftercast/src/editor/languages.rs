//! The words of a project in other languages, and their captions on YouTube.

use super::*;
use ac_render::languages;

pub(super) fn routes() -> Router<Arc<App>> {
    Router::new()
        .route("/api/languages", get(all).post(make))
        .route("/api/languages/line", post(line))
        .route("/api/languages/remove", post(remove))
        .route("/api/languages/youtube", post(youtube))
}

/// The languages there can be, and what the words are in now.
async fn all(State(app): State<Arc<App>>) -> Api {
    let ctx = app.ctx().map_err(refuse)?;
    let lines: edit::Chunks = ac_post::read_json(&ctx.derived("chunks.json")).unwrap_or_default();
    let of = |l: &(&str, &str, &str)| json!([l.0, l.1]);
    Ok(Json(json!({
        "all": languages::LANGUAGES.iter().map(of).collect::<Vec<_>>(),
        "said": lines.language,
        "made": languages::shown(&ctx, &lines.chunks).map_err(refuse)?,
        "video": !ctx.session.meta.video_id.is_empty(),
    })))
}

#[derive(Deserialize)]
struct MakeReq {
    code: String,
    /// By Claude, in place of the model that reads the transcript.
    #[serde(default)]
    claude: bool,
}

async fn make(State(app): State<Arc<App>>, Json(req): Json<MakeReq>) -> Api {
    if req.claude && app.claude().is_none() {
        return Err(refuse("Claude Code is not on this computer"));
    }
    app.start("translate", move |ctx| {
        let ask = req.claude.then_some(&crate::claude::translate as _);
        languages::translate(ctx, &req.code, ask).map(drop)
    })
}

#[derive(Deserialize)]
struct LineReq {
    code: String,
    n: usize,
    text: String,
}

async fn line(State(app): State<Arc<App>>, Json(req): Json<LineReq>) -> Api {
    app.edit_dir()?;
    let ctx = app.ctx().map_err(refuse)?;
    languages::write(&ctx, &req.code, req.n, &req.text).map_err(refuse)?;
    all(State(app)).await
}

#[derive(Deserialize)]
struct RemoveReq {
    code: String,
}

async fn remove(State(app): State<Arc<App>>, Json(req): Json<RemoveReq>) -> Api {
    app.edit_dir()?;
    let ctx = app.ctx().map_err(refuse)?;
    languages::remove(&ctx, &req.code).map_err(refuse)?;
    all(State(app)).await
}

#[derive(Deserialize)]
struct YoutubeReq {
    codes: Vec<String>,
    /// The owner saw which video gets which languages and said yes.
    #[serde(default)]
    yes: bool,
}

/// What sending captions to YouTube means, or with a yes the sending.
async fn youtube(State(app): State<Arc<App>>, Json(req): Json<YoutubeReq>) -> Api {
    let (files, video, title, yt) = {
        let ctx = app.ctx().map_err(refuse)?;
        let meta = &ctx.session.meta;
        if meta.video_id.is_empty() {
            return Err(refuse("this project has no video on YouTube"));
        }
        if !timed(&ctx) {
            return Err(refuse("YouTube has not said yet when this video began"));
        }
        let files = files(&ctx, &req.codes).map_err(refuse)?;
        let clock = Arc::new(ac_core::time::Clock::new());
        let yt = crate::live::client(&ctx.home, &ctx.config, None, clock).map_err(refuse)?;
        (
            files,
            meta.video_id.clone(),
            meta.title_at_start.clone().unwrap_or_default(),
            yt,
        )
    };
    let (cost, left) = (yt.caption_cost(files.len()), yt.units_left());
    if !req.yes || i64::from(cost) > left {
        return Ok(Json(json!({
            "video": title, "id": video, "cost": cost, "left": left,
            "languages": files.iter().map(|f| languages::name(&f.0)).collect::<Vec<_>>(),
        })));
    }
    let there = yt.caption_tracks(&video).await.map_err(refuse)?;
    let mut sent: Vec<&str> = Vec::new();
    for (code, srt) in &files {
        let track = there.get(code).map(String::as_str);
        let done = yt.put_captions(&video, code, srt, track).await;
        done.map_err(|e| match sent.is_empty() {
            true => refuse(e),
            false => refuse(format!("{} went up, then: {e}", sent.join(", "))),
        })?;
        sent.push(languages::name(code));
    }
    Ok(Json(json!({ "sent": sent })))
}

/// The captions in each language, in the seconds of the video on YouTube: a stream as it was
/// recorded, a project as it is edited.
fn files(ctx: &Ctx, codes: &[String]) -> std::result::Result<Vec<(String, String)>, String> {
    let lines: edit::Chunks = ac_post::read_json(&ctx.derived("chunks.json")).unwrap_or_default();
    let stream = is_stream(&ctx.session);
    let cuts = match stream {
        false => ac_render::checked(ctx, ac_render::FULL)?.cuts,
        true => {
            let end = ctx.master()?.duration_s;
            vec![ac_render::Cut {
                start: 0.0,
                end,
                speed: 1.0,
                suggested: [0.0, end],
                label: None,
            }]
        }
    };
    let at = |t: f64| match stream {
        true => video_t(ctx, wall_of(ctx, t)?),
        false => Some(t),
    };
    let of = |code: &String| {
        let other = (*code != lines.language).then_some(code.as_str());
        let srt = languages::srt(ctx, other, &cuts, &at)?;
        match srt.is_empty() {
            true => Err(format!("there is nothing in {} yet", languages::name(code))),
            false => Ok((code.clone(), srt)),
        }
    };
    codes.iter().map(of).collect()
}
