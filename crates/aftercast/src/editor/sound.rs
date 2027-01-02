//! What the page asks about sound: how loud it all is, and whether one side of it is silent.

use super::*;
use ac_post::takes::Take;

pub(super) fn routes() -> axum::Router<Arc<App>> {
    use axum::routing::{get, post};
    axum::Router::new()
        .route("/api/loud", post(hear))
        .route("/api/sides", get(sides))
        .route("/api/sound", post(take_out))
        .route("/api/needs", get(needs))
        .route("/api/take", post(take))
        .route("/api/heard", get(listened))
        .route("/media/place", get(place))
        .route("/media/room", get(room))
        .route("/media/mended", get(mended))
        .route("/media/spectrum", get(spectrum))
}

const SOUND: &str = "sound.m4a";

/// What the page plays as the recording's sound.
pub(super) struct Heard {
    pub(super) file: PathBuf,
    /// Nothing better is to be made of it.
    whole: bool,
    /// The takes in it, two channels each; none: a sound like any other.
    takes: Option<Vec<&'static str>>,
}

/// A recording with a picture is gigabytes: its sound is taken out of it once ([`take_out`]),
/// until then the page plays the speech that was transcribed. With more than one take of the
/// voice they are made one file, to be mixed as it plays.
pub(super) fn heard(ctx: &Ctx) -> std::result::Result<Heard, String> {
    let several = edit::several(ctx)?;
    if let Some((file, takes)) = edit::side_by_side(ctx)? {
        return Ok(Heard {
            file,
            whole: true,
            takes: Some(takes),
        });
    }
    let plain = |file, whole| Heard {
        file,
        whole: whole && !several,
        takes: None,
    };
    let source = edit::foremost(ctx)?;
    if ctx.master()?.width == 0 || source != ctx.master_video()? {
        return Ok(plain(source, true));
    }
    let changed = |p: &Path| fs::metadata(p).and_then(|m| m.modified()).ok();
    let out = ctx.derived(SOUND);
    Ok(match out.exists() && changed(&out) >= changed(&source) {
        true => plain(out, true),
        false => plain(ctx.speech(), false),
    })
}

/// The same for the page: which file it is, by what it was made of, and the takes there are.
pub(super) fn told(ctx: &Ctx) -> Value {
    let made: Vec<&str> = (Take::ALL.iter().filter(|t| t.path(ctx).exists()))
        .map(|t| t.name())
        .collect();
    let Ok(h) = heard(ctx) else {
        return json!({ "whole": true, "made": made, "clean": false });
    };
    let when = fs::metadata(&h.file).and_then(|m| m.modified()).ok();
    let when = when.and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok());
    let name = h.file.file_name().unwrap_or_default().to_string_lossy();
    let v = format!("{name}{}", when.map_or(0, |d| d.as_millis()));
    json!({ "v": v, "whole": h.whole, "takes": h.takes, "made": made, "clean": ctx.config.post.clean })
}

/// Makes what the page is to play, unless it is there or on its way: the sound copied out of the
/// recording, or all takes of the voice side by side.
async fn take_out(State(app): State<Arc<App>>) -> Api {
    static MAKING: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());
    let mut ctx = app.ctx().map_err(refuse)?;
    if heard(&ctx).map_err(refuse)?.whole {
        return Ok(Json(told(&ctx)));
    }
    let dir = ctx.dir.clone();
    {
        let mut making = MAKING.lock().unwrap_or_else(PoisonError::into_inner);
        if making.contains(&dir) {
            return Ok(Json(json!({ "busy": true })));
        }
        making.push(dir.clone());
    }
    let made = tokio::task::spawn_blocking(move || -> std::result::Result<Value, String> {
        if edit::several(&ctx)? {
            edit::make_beside(&mut ctx)?;
            return Ok(told(&ctx));
        }
        let (part, out) = (ctx.derived("sound.part.m4a"), ctx.derived(SOUND));
        ctx.begin_task("sound", ctx.derived("logs/sound.log"));
        let mut args: Vec<std::ffi::OsString> = vec!["-i".into(), ctx.master_video()?.into()];
        args.extend(["-map", "0:a:0", "-c", "copy", "-movflags", "+faststart"].map(Into::into));
        args.push(part.clone().into());
        let made = tool::ffmpeg(&mut ctx, args, 0.0);
        ctx.end();
        made?;
        fs::rename(&part, &out).map_err(|e| e.to_string())?;
        Ok(told(&ctx))
    });
    let made = made.await;
    let mut making = MAKING.lock().unwrap_or_else(PoisonError::into_inner);
    making.retain(|d| *d != dir);
    made.map_err(refuse)?.map(Json).map_err(refuse)
}

#[derive(Deserialize)]
struct TakeReq {
    name: String,
    /// The model it needs may be fetched.
    #[serde(default)]
    fetch: bool,
}

/// Makes a take of the voice: a job. What it needs to fetch first is asked about.
async fn take(State(app): State<Arc<App>>, Json(req): Json<TakeReq>) -> Api {
    let take = Take::named(&req.name).ok_or_else(|| refuse("There is no such take"))?;
    let model = take.model();
    if !req.fetch && model.path(&app.home).is_none() {
        let need = json!({ "name": model.name, "size": model.size(), "licence": model.licence });
        return Ok(Json(json!({ "needs": need })));
    }
    app.start("take", move |ctx| ac_post::takes::make(ctx, take))
}

/// What the recording, or a clip's file, seems to need put right.
async fn needs(State(app): State<Arc<App>>, Query(req): Query<SidesReq>) -> Api {
    let mut ctx = app.ctx().map_err(refuse)?;
    let found = tokio::task::spawn_blocking(move || {
        let file = played(&ctx, req.id.as_deref())?;
        ac_render::seq::needs(&mut ctx, &file)
    });
    found
        .await
        .map_err(refuse)?
        .map(|n| Json(json!(n)))
        .map_err(refuse)
}

/// The file a clip plays, or with none the recording.
fn played(ctx: &Ctx, id: Option<&str>) -> std::result::Result<PathBuf, String> {
    let Some(id) = id else {
        return ctx.master_video();
    };
    let s = ac_render::seq::load(&ctx.place)?;
    let mut media = crate::board_cmd::media(&ctx.home, &ctx.dir, &s);
    Ok(media.remove(id).ok_or("Its file is not found")?.path)
}

#[derive(Deserialize)]
struct MendedReq {
    id: String,
    #[serde(default)]
    clicks: f64,
    #[serde(default)]
    crackle: f64,
}

/// A clip's sound with its clicks and crackle taken out, made when it is first asked for.
async fn mended(
    State(app): State<Arc<App>>,
    Query(req): Query<MendedReq>,
    headers: HeaderMap,
) -> Response {
    let made = tokio::task::spawn_blocking(move || {
        let mut ctx = app.ctx()?;
        let file = played(&ctx, Some(&req.id))?;
        let step = |name, amount: f64| {
            let values = serde_json::Map::from_iter([("amount".to_owned(), json!(amount))]);
            ac_render::seq::step(name, values)
        };
        let chain = [step("clicks", req.clicks), step("crackle", req.crackle)];
        ac_render::seq::mend(&mut ctx, &file, &chain)
    });
    match made.await.map_err(|e| e.to_string()).and_then(|r| r) {
        Ok(path) => file(&path, &headers),
        Err(e) => refuse(e).into_response(),
    }
}

/// Measures the open timeline's sound as it stands: a job. What it found is in the project.
async fn hear(State(app): State<Arc<App>>) -> Api {
    app.start("loud", |ctx| {
        let s = ac_render::seq::load(&ctx.place)?;
        let media = crate::board_cmd::media(&ctx.home, &ctx.dir, &s);
        ac_render::seq::hear(ctx, &|c| media.get(&c.id).cloned()).map(drop)
    })
}

#[derive(Deserialize)]
struct HeardReq {
    /// A clip's id.
    id: String,
}

/// What kind of sound a clip plays, and where its beats are, in seconds of its source.
async fn listened(State(app): State<Arc<App>>, Query(req): Query<HeardReq>) -> Api {
    let mut ctx = app.ctx().map_err(refuse)?;
    let found = tokio::task::spawn_blocking(move || -> std::result::Result<Value, String> {
        let home = ctx.home.clone();
        let (h, m) = crate::clip_cmd::heard(&home, &mut ctx, &req.id)?;
        let at = |t: f64| (((t - m.from) / m.read.pace) * 1000.0).round() / 1000.0;
        let beats: Vec<f64> = h.beats.iter().map(|t| at(*t)).collect();
        Ok(json!({
            "kind": h.kind, "sure": h.sure, "bpm": h.bpm, "length": at(h.length),
            "beats": beats, "first": h.first, "meter": h.meter,
        }))
    });
    let found = found.await.map_err(|e| refuse(e.to_string()))?;
    found.map(Json).map_err(refuse)
}

#[derive(Deserialize)]
struct PlaceReq {
    name: String,
}

/// What a place makes of a clap, for the page to put its sounds there.
async fn place(
    State(app): State<Arc<App>>,
    Query(req): Query<PlaceReq>,
    headers: HeaderMap,
) -> Response {
    let made = tokio::task::spawn_blocking(move || {
        let ctx = app.ctx()?;
        ac_render::seq::place(&ctx.home, &req.name)
    });
    match made.await.map_err(|e| e.to_string()).and_then(|r| r) {
        Ok(path) => file(&path, &headers),
        Err(e) => refuse(e).into_response(),
    }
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
            None => edit::foremost(&ctx)?,
            id => played(&ctx, id.as_deref())?,
        };
        Ok(json!({ "only": ac_render::seq::one_side(&mut ctx, &file)? }))
    });
    found.await.map_err(refuse)?.map(Json).map_err(refuse)
}

/// How many seconds of a sound one picture of it shows; the page counts with the same.
const TILE_S: u32 = 20;

#[derive(Deserialize)]
struct TileReq {
    #[serde(default)]
    id: Option<String>,
    n: u32,
}

/// The sound as a picture, a tile of it: time along, 0 to 12 kHz up. Made when it is looked at.
async fn spectrum(
    State(app): State<Arc<App>>,
    Query(req): Query<TileReq>,
    headers: HeaderMap,
) -> Response {
    let made = tokio::task::spawn_blocking(move || {
        let mut ctx = app.ctx()?;
        let file = played(&ctx, req.id.as_deref())?;
        let len = fs::metadata(&file).map_or(0, |m| m.len());
        let name =
            ac_core::series::slugify(&file.file_name().unwrap_or_default().to_string_lossy());
        let out = ctx.derived(&format!("spectrum/{name}-{len}-{}.png", req.n));
        if out.exists() {
            return Ok(out);
        }
        fs::create_dir_all(out.parent().expect("has a parent")).map_err(|e| e.to_string())?;
        let part = out.with_extension("part.png");
        let mut args: Vec<std::ffi::OsString> =
            vec!["-ss".into(), (req.n * TILE_S).to_string().into()];
        args.extend([
            "-t".into(),
            TILE_S.to_string().into(),
            "-i".into(),
            file.into(),
        ]);
        args.extend(["-vn", "-sn", "-filter_complex"].map(Into::into));
        let look = format!(
            "aformat=channel_layouts=mono,aresample=24000,apad=whole_dur={TILE_S},showspectrumpic=s=1000x512:legend=0:color=magma:scale=log:drange=90"
        );
        args.extend([look.into(), part.clone().into()]);
        ctx.begin_task("spectrum", ctx.derived("logs/sound.log"));
        let r = tool::ffmpeg(&mut ctx, args, 0.0);
        ctx.end();
        r?;
        fs::rename(&part, &out).map_err(|e| e.to_string())?;
        Ok(out)
    });
    match made.await.map_err(|e| e.to_string()).and_then(|r| r) {
        Ok(path) => file(&path, &headers),
        Err(e) => refuse(e).into_response(),
    }
}
