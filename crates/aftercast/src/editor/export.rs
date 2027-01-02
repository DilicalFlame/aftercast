//! The Export panel: the presets, what an export will be, and its file when it is there.

use super::*;
use ac_render::export::{self, Ask, Preset};
use axum::extract::Path as UrlPath;

pub(super) fn routes() -> axum::Router<Arc<App>> {
    axum::Router::new()
        .route("/api/exports", get(presets))
        .route("/api/exports/guess", post(guess))
        .route("/api/exports/preset", post(preset))
        .route("/api/exports/places", get(places).post(put_up))
        .route("/media/guess/{which}", get(look))
}

#[derive(Deserialize)]
struct Of {
    id: String,
}

/// The presets, and what the file of video `id` says about itself.
async fn presets(State(app): State<Arc<App>>, Query(of): Query<Of>) -> Api {
    let ctx = app.ctx().map_err(refuse)?;
    Ok(Json(json!({
        "presets": export::presets(&app.home),
        "about": crate::export::about(&app.home, &ctx, &of.id).unwrap_or_default(),
        "chapters": of.id == ac_render::FULL && crate::export::has_chapters(&ctx),
        "cq": ctx.config.render.cq,
        "encoder": match ctx.config.render.encoder {
            config::Encoder::Auto => "auto",
            config::Encoder::Card => "card",
            config::Encoder::Processor => "processor",
        },
    })))
}

/// Where video `id` can go, what does not fit there, and its words for each.
async fn places(State(app): State<Arc<App>>, Query(of): Query<Of>) -> Api {
    let ctx = app.ctx().map_err(refuse)?;
    let all = crate::post_out::told(&app.home, &ctx, &of.id).map_err(refuse)?;
    Ok(Json(json!({ "places": all })))
}

#[derive(Deserialize)]
struct PutReq {
    id: String,
    place: String,
    /// The owner saw what goes up and said yes, to this one.
    #[serde(default)]
    yes: bool,
}

/// What putting it on YouTube means, or with a yes the sending, as a job.
async fn put_up(State(app): State<Arc<App>>, Json(req): Json<PutReq>) -> Api {
    let (about, file, cost, left) = {
        let ctx = app.ctx().map_err(refuse)?;
        let (about, file) =
            crate::post_out::what(&app.home, &ctx, &req.id, &req.place).map_err(refuse)?;
        let clock = Arc::new(ac_core::time::Clock::new());
        let yt = crate::live::client(&ctx.home, &ctx.config, None, clock).map_err(refuse)?;
        (about, file, yt.video_cost(), yt.units_left())
    };
    if !req.yes || i64::from(cost) > left {
        return Ok(Json(json!({
            "title": about.title, "words": about.description, "cost": cost, "left": left,
        })));
    }
    app.start("post", move |ctx| {
        crate::post_out::to_youtube(ctx, &about, &file).map(drop)
    })
}

#[derive(Deserialize)]
struct GuessReq {
    id: String,
    ask: Ask,
}

/// How large and how long, tried on a few seconds of it.
async fn guess(State(app): State<Arc<App>>, Json(req): Json<GuessReq>) -> Api {
    let work = move || {
        let mut ctx = app.ctx()?;
        let g = crate::export::guess(&app.home, &mut ctx, &req.id, req.ask)?;
        Ok::<_, String>(json!({
            "bytes": g.bytes,
            "took": g.took,
            "size": g.size,
            "encoder": g.encoder,
            "look": g.look.is_some(),
        }))
    };
    let done = tokio::task::spawn_blocking(work).await.map_err(refuse)?;
    done.map(Json).map_err(refuse)
}

/// The frame of the last guess: `as-it-is` or `as-exported`.
async fn look(
    State(app): State<Arc<App>>,
    UrlPath(which): UrlPath<String>,
    headers: HeaderMap,
) -> Response {
    let known = ["as-it-is", "as-exported"].contains(&which.as_str());
    match app.ctx() {
        Ok(ctx) if known => file(&ctx.derived(&format!("guess/{which}.jpg")), &headers),
        _ => StatusCode::NOT_FOUND.into_response(),
    }
}

#[derive(Deserialize)]
struct PresetReq {
    /// Kept as one of the owner's.
    keep: Option<Preset>,
    /// Or one of theirs taken away.
    drop: Option<String>,
}

async fn preset(State(app): State<Arc<App>>, Json(req): Json<PresetReq>) -> Api {
    let id = match (req.keep, req.drop) {
        (Some(p), _) => export::keep_preset(&app.home, &p).map_err(refuse)?,
        (_, Some(id)) => {
            export::drop_preset(&app.home, &id).map_err(refuse)?;
            String::new()
        }
        _ => return Err(refuse("Nothing to keep")),
    };
    Ok(Json(
        json!({ "id": id, "presets": export::presets(&app.home) }),
    ))
}
