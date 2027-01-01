//! What the page asks about sound: how loud it all is, and whether one side of it is silent.

use super::*;

pub(super) fn routes() -> axum::Router<Arc<App>> {
    use axum::routing::{get, post};
    axum::Router::new()
        .route("/api/loud", post(hear))
        .route("/api/sides", get(sides))
        .route("/api/sound", post(take_out))
        .route("/media/room", get(room))
}

const SOUND: &str = "sound.m4a";

/// What the page plays as the recording's sound, and whether that is all of it. A recording
/// with a picture is gigabytes: its sound is taken out of it once ([`take_out`]), until then the
/// page plays the speech that was transcribed.
pub(super) fn heard(ctx: &Ctx) -> std::result::Result<(PathBuf, bool), String> {
    let source = edit::source(ctx)?;
    if ctx.master()?.width == 0 || source != ctx.master_video()? {
        return Ok((source, true));
    }
    let changed = |p: &Path| fs::metadata(p).and_then(|m| m.modified()).ok();
    let out = ctx.derived(SOUND);
    Ok(match out.exists() && changed(&out) >= changed(&source) {
        true => (out, true),
        false => (ctx.speech(), false),
    })
}

/// Copies the sound out of the recording, unless it is there or on its way.
async fn take_out(State(app): State<Arc<App>>) -> Api {
    static MAKING: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());
    let mut ctx = app.ctx().map_err(refuse)?;
    if heard(&ctx).map_err(refuse)?.1 {
        return Ok(Json(json!({ "ok": true })));
    }
    let dir = ctx.dir.clone();
    {
        let mut making = MAKING.lock().unwrap_or_else(PoisonError::into_inner);
        if making.contains(&dir) {
            return Ok(Json(json!({ "ok": false })));
        }
        making.push(dir.clone());
    }
    let made = tokio::task::spawn_blocking(move || -> std::result::Result<(), String> {
        let (part, out) = (ctx.derived("sound.part.m4a"), ctx.derived(SOUND));
        ctx.begin_task("sound", ctx.derived("logs/sound.log"));
        let mut args: Vec<std::ffi::OsString> = vec!["-i".into(), ctx.master_video()?.into()];
        args.extend(["-map", "0:a:0", "-c", "copy", "-movflags", "+faststart"].map(Into::into));
        args.push(part.clone().into());
        let made = tool::ffmpeg(&mut ctx, args, 0.0);
        ctx.end();
        made?;
        fs::rename(&part, &out).map_err(|e| e.to_string())
    });
    let made = made.await;
    let mut making = MAKING.lock().unwrap_or_else(PoisonError::into_inner);
    making.retain(|d| *d != dir);
    made.map_err(refuse)?.map_err(refuse)?;
    Ok(Json(json!({ "ok": true })))
}

/// Measures the open timeline's sound as it stands: a job. What it found is in the project.
async fn hear(State(app): State<Arc<App>>) -> Api {
    app.start("loud", |ctx| {
        let s = ac_render::seq::load(&ctx.place)?;
        let media = crate::board_cmd::media(&ctx.home, &ctx.dir, &s);
        ac_render::seq::hear(ctx, &|c| media.get(&c.id).cloned()).map(drop)
    })
}

/// The room's sound, looked for when it is asked for the first time.
async fn room(State(app): State<Arc<App>>, headers: HeaderMap) -> Response {
    let made = tokio::task::spawn_blocking(move || {
        let mut ctx = app.ctx()?;
        ac_render::seq::room(&mut ctx)?
            .ok_or_else(|| "There is no quiet moment in the recording to take it from.".into())
    });
    match made.await.map_err(|e| e.to_string()).and_then(|r| r) {
        Ok(path) => file(&path, &headers),
        Err(e) => refuse(e).into_response(),
    }
}

#[derive(Deserialize)]
struct SidesReq {
    /// A clip's id; none: the recording.
    id: Option<String>,
}

/// The one side that has all the sound, when the other is silent.
async fn sides(State(app): State<Arc<App>>, Query(req): Query<SidesReq>) -> Api {
    let mut ctx = app.ctx().map_err(refuse)?;
    let found = tokio::task::spawn_blocking(move || -> std::result::Result<Value, String> {
        let file = match &req.id {
            None => edit::source(&ctx)?,
            Some(id) => {
                let s = ac_render::seq::load(&ctx.place)?;
                let mut media = crate::board_cmd::media(&ctx.home, &ctx.dir, &s);
                media.remove(id).ok_or("Its file is not found")?.path
            }
        };
        Ok(json!({ "only": ac_render::seq::one_side(&mut ctx, &file)? }))
    });
    found.await.map_err(refuse)?.map(Json).map_err(refuse)
}
