//! Words looked for in all of a project and written another way, and how quick its captions
//! are to read.

use std::sync::Arc;

use ac_render::{find, reading};
use axum::extract::State;
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::json;

use super::{Api, App, refuse};

pub(super) fn routes() -> Router<Arc<App>> {
    Router::new()
        .route("/api/find", post(look))
        .route("/api/find/replace", post(replace))
        .route("/api/captions", get(captions))
        .route("/api/captions/shorter", post(shorter))
}

#[derive(Deserialize)]
struct FindReq {
    what: String,
    #[serde(default)]
    whole: bool,
    /// What is written in its place.
    #[serde(default)]
    to: String,
    /// The finds it is written over, by their keys; none: all.
    #[serde(default)]
    only: Option<Vec<String>>,
}

async fn look(State(app): State<Arc<App>>, Json(req): Json<FindReq>) -> Api {
    let ctx = app.ctx().map_err(refuse)?;
    let found = find::find(&ctx, &req.what, req.whole).map_err(refuse)?;
    Ok(Json(json!({ "found": found })))
}

/// One step of undo, whatever it changed.
async fn replace(State(app): State<Arc<App>>, Json(req): Json<FindReq>) -> Api {
    app.edit_dir()?;
    app.lines_free()?;
    let before = app.before();
    let mut ctx = app.ctx().map_err(refuse)?;
    let only = req.only.as_deref();
    let done = find::replace(&mut ctx, &req.what, &req.to, req.whole, only).map_err(refuse)?;
    if let Some(b) = before {
        let name = format!("Wrote {} for {}", req.to, req.what);
        app.changed_as(b, Some(name));
    }
    Ok(Json(json!({ "done": done.len() })))
}

/// The captions of the video that is open, and the limits of its series.
async fn captions(State(app): State<Arc<App>>) -> Api {
    let ctx = app.ctx().map_err(refuse)?;
    let all = reading::captions(&ctx).map_err(refuse)?;
    Ok(Json(
        json!({ "captions": all, "limits": reading::limits(ctx.config.post.reading) }),
    ))
}

#[derive(Deserialize)]
struct ShorterReq {
    text: String,
    /// How long it is seen.
    seconds: f64,
}

/// Three shorter ways to say a caption, by Claude: the owner takes one of them, or none.
async fn shorter(State(app): State<Arc<App>>, Json(req): Json<ShorterReq>) -> Api {
    if app.claude().is_none() {
        return Err(refuse("Claude is not on this computer: write it shorter"));
    }
    let limits = reading::limits(app.ctx().map_err(refuse)?.config.post.reading);
    // A few less than there is room for: the model counts letters badly.
    let most = ((limits[0] - 2.0).max(4.0) * req.seconds).floor();
    let ask = format!(
        "A caption of a video is too long to be read in the time it is seen. Write it in three \
         shorter ways, each with at most {} letters, in the language and the letters it is \
         written in, with what it says kept. Answer with the three lines alone: no numbers, no \
         quotes, nothing else.\n\nThe caption:\n{}",
        most, req.text
    );
    let done = tokio::task::spawn_blocking(move || {
        let args = ["--model", "haiku", "--safe-mode", "--tools", ""];
        std::process::Command::new("claude")
            .arg("-p")
            .arg(ask)
            .args(args)
            .stdin(std::process::Stdio::null())
            .output()
    });
    let out = done.await.map_err(refuse)?.map_err(refuse)?;
    if !out.status.success() {
        let why = String::from_utf8_lossy(&out.stderr).trim().to_owned();
        return Err(refuse(format!("Claude did not answer: {why}")));
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let ways: Vec<_> = (text.lines().map(str::trim))
        .filter(|l| !l.is_empty() && l.chars().count() < req.text.chars().count())
        .take(3)
        .map(|l| {
            let (pace, level) = reading::of(l, req.seconds, limits);
            json!({ "text": l, "pace": pace, "level": level })
        })
        .collect();
    Ok(Json(json!({ "ways": ways })))
}
