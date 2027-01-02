//! Who speaks, and the sounds written down between the words.

use super::*;

pub(super) fn routes() -> Router<Arc<App>> {
    Router::new()
        .route("/api/who", post(find))
        .route("/api/who/name", post(name))
        .route("/api/who/lines", post(lines))
        .route("/api/who/remember", post(remember))
        .route("/api/who/forget", post(forget))
        .route("/api/sounds", post(listen))
        .route("/api/sounds/take", post(take))
}

/// The people and the sounds of the lines, for the page.
pub(super) fn told(ctx: &Ctx, all: &edit::Chunks) -> Value {
    json!({
        "people": edit::people(ctx, all),
        "voices": edit::known_who(ctx),
        "sounds": edit::offered(ctx, all),
        "sound_words": edit::sound_language(ctx, all),
    })
}

#[derive(Deserialize)]
struct FindReq {
    /// How many people there are; 0: it finds out.
    #[serde(default)]
    people: usize,
}

async fn find(State(app): State<Arc<App>>, Json(req): Json<FindReq>) -> Api {
    app.start("who", move |ctx| {
        edit::find_who(ctx, req.people.min(20)).map(drop)
    })
}

#[derive(Deserialize)]
struct NameReq {
    n: u32,
    name: String,
}

/// Changes the lines, off the threads that answer, and says what the project is then.
async fn change(
    app: Arc<App>,
    work: impl FnOnce(&mut Ctx) -> std::result::Result<(), String> + Send + 'static,
) -> Api {
    app.lines_free()?;
    app.edit_dir()?;
    let mut ctx = app.ctx().map_err(refuse)?;
    let done = tokio::task::spawn_blocking(move || work(&mut ctx));
    done.await.map_err(refuse)?.map_err(refuse)?;
    project(State(app)).await
}

async fn name(State(app): State<Arc<App>>, Json(req): Json<NameReq>) -> Api {
    change(app, move |ctx| edit::name_who(ctx, req.n, &req.name)).await
}

#[derive(Deserialize)]
struct LinesReq {
    lines: Vec<usize>,
    /// Whose they are; one past the last person is somebody new.
    n: u32,
}

async fn lines(State(app): State<Arc<App>>, Json(req): Json<LinesReq>) -> Api {
    change(app, move |ctx| edit::lines_who(ctx, &req.lines, req.n)).await
}

#[derive(Deserialize)]
struct RememberReq {
    n: u32,
}

async fn remember(State(app): State<Arc<App>>, Json(req): Json<RememberReq>) -> Api {
    change(app, move |ctx| edit::remember_who(ctx, req.n).map(drop)).await
}

#[derive(Deserialize)]
struct ForgetReq {
    name: String,
}

async fn forget(State(app): State<Arc<App>>, Json(req): Json<ForgetReq>) -> Api {
    change(app, move |ctx| edit::forget_who(ctx, &req.name)).await
}

async fn listen(State(app): State<Arc<App>>) -> Api {
    app.start("sounds", |ctx| edit::find_sounds(ctx).map(drop))
}

#[derive(Deserialize)]
struct TakeReq {
    /// Where the sounds begin.
    at: Vec<f64>,
    /// They are not to be written down.
    #[serde(default)]
    leave: bool,
}

async fn take(State(app): State<Arc<App>>, Json(req): Json<TakeReq>) -> Api {
    change(app, move |ctx| match req.leave {
        true => edit::leave_sounds(ctx, &req.at),
        false => edit::write_sounds(ctx, &req.at).map(drop),
    })
    .await
}
