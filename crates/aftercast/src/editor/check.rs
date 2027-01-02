//! Check: what may be wrong with the video that is open.

use super::*;

pub(super) fn routes() -> axum::Router<Arc<App>> {
    axum::Router::new()
        .route("/api/check", get(faults).post(watch))
        .route("/api/check/meant", post(meant))
}

async fn faults(State(app): State<Arc<App>>) -> Api {
    let work = move || {
        let mut ctx = app.ctx()?;
        let (all, watched) = crate::check::faults(&app.home, &mut ctx)?;
        Ok::<_, String>(json!({ "faults": all, "watched": watched }))
    };
    let done = tokio::task::spawn_blocking(work).await.map_err(refuse)?;
    done.map(Json).map_err(refuse)
}

/// Looks through it, as a job.
async fn watch(State(app): State<Arc<App>>) -> Api {
    let home = app.home.clone();
    app.start("check", move |ctx| crate::check::watch(&home, ctx))
}

#[derive(Deserialize)]
struct MeantReq {
    key: String,
}

async fn meant(State(app): State<Arc<App>>, Json(req): Json<MeantReq>) -> Api {
    let ctx = app.ctx().map_err(refuse)?;
    ac_render::check::mean(&ctx, &req.key).map_err(refuse)?;
    faults(State(app)).await
}
