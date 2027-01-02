//! The timeline for another editor, and one of theirs in place of it.

use super::*;
use ac_render::exchange::To;

pub(super) fn routes() -> Router<Arc<App>> {
    Router::new()
        .route("/api/exchange", post(write))
        .route("/api/exchange/read", post(read))
}

#[derive(Deserialize)]
struct WriteReq {
    to: To,
    /// Only shows the folder that was made.
    #[serde(default)]
    open: bool,
}

// ponytail: answered when it is written; a job if files on another disk, which are copied, get
// large enough to wait for.
async fn write(State(app): State<Arc<App>>, Json(req): Json<WriteReq>) -> Api {
    let out = tokio::task::block_in_place(|| {
        let mut ctx = app.ctx()?;
        if req.open {
            let folder = ac_render::exchange::folder(&ctx, req.to)?;
            open::that_detached(&folder).map_err(|e| e.to_string())?;
            return Ok(json!({}));
        }
        let out = crate::clip_cmd::exchange::write(&app.home, &mut ctx, req.to)?;
        Ok::<_, String>(json!(out))
    });
    out.map(Json).map_err(refuse)
}

#[derive(Deserialize)]
struct ReadReq {
    file: PathBuf,
}

/// One step of undo.
async fn read(State(app): State<Arc<App>>, Json(req): Json<ReadReq>) -> Api {
    app.lines_free()?;
    app.edit_dir()?;
    let before = app.before();
    app.edit_place()?;
    let lost = tokio::task::block_in_place(|| {
        let mut ctx = app.ctx()?;
        crate::clip_cmd::exchange::read(&mut ctx, &req.file)
    })
    .map_err(refuse)?;
    if let Some(b) = before {
        app.changed_as(b, Some("Timeline of another editor".into()));
    }
    Ok(Json(json!({ "lost": lost })))
}
