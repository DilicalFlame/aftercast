//! The models on this computer, for Settings: how big each is, what uses it, fetched and removed.

use super::*;
use ac_post::models;

pub(super) fn routes() -> axum::Router<Arc<App>> {
    axum::Router::new().route("/api/models", axum::routing::get(list).post(change))
}

async fn list(State(app): State<Arc<App>>) -> Api {
    let job = app.job().clone();
    let ours = job.kind == "model";
    let all: Vec<Value> = models::all()
        .iter()
        .map(|m| {
            json!({
                "id": m.id,
                "name": m.name,
                "use": m.does,
                "licence": m.licence,
                "size": m.size(),
                "here": m.path(&app.home).is_some(),
                "coming": (ours && job.running && job.label == m.id).then_some(job.fraction),
            })
        })
        .collect();
    let error = job.error.as_ref().filter(|_| ours);
    Ok(Json(
        json!({ "models": all, "busy": job.running, "error": error }),
    ))
}

#[derive(Deserialize)]
struct ChangeReq {
    id: String,
    /// Off this computer; else it is fetched.
    #[serde(default)]
    remove: bool,
}

async fn change(State(app): State<Arc<App>>, Json(req): Json<ChangeReq>) -> Api {
    let model = models::named(&req.id).map_err(refuse)?;
    if req.remove {
        // Not while something may be reading it.
        let job = app.take("model")?;
        drop(job);
        let (all, gone) = (Arc::clone(&app), model.clone());
        let r = tokio::task::spawn_blocking(move || gone.remove(&all.home)).await;
        app.job().running = false;
        r.map_err(refuse)?.map_err(refuse)?;
        return list(State(app)).await;
    }
    app.take("model")?;
    app.job().label = model.id.clone();
    let all = Arc::clone(&app);
    std::thread::spawn(move || {
        let stop = Arc::clone(all.work("model").1);
        let ended = model.get(&all.home, Some(stop), |f| all.job().fraction = f);
        let mut job = all.job();
        job.running = false;
        job.error = ended.err();
    });
    list(State(app)).await
}
