//! Newer versions of this program (docs/updates.md). It looks on GitHub after it starts and
//! once a day, brings a newer one down quietly, and puts it in only when it is told to. What
//! came down is checked against the key in `tauri.conf.json` before it is run.

use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use aftercast::editor::Desk;
use axum::Json;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use serde_json::{Value, json};
use tauri::{AppHandle, Manager};
use tauri_plugin_updater::{Update, UpdaterExt};
use tauri_plugin_window_state::AppHandleExt;

use crate::KEPT;
use crate::engine::Engine;

#[derive(Default)]
pub struct Updates(Mutex<Found>);

#[derive(Default)]
struct Found {
    /// Looking, or bringing it down.
    at_work: bool,
    update: Option<Update>,
    /// The checked installer, once all of it is here.
    file: Option<Vec<u8>>,
    got: usize,
    size: u64,
    /// Seconds since 1970 of the last look that got an answer.
    looked: Option<u64>,
    failed: Option<String>,
}

impl Updates {
    fn found(&self) -> MutexGuard<'_, Found> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Whether the installer put this program here. One built by hand is replaced by hand.
fn installed() -> bool {
    std::env::current_exe().is_ok_and(|exe| exe.with_file_name("uninstall.exe").is_file())
}

/// Looks a little after the start and then once a day, unless `[app] updates` is off.
pub fn watch(app: &AppHandle) {
    if !installed() {
        return;
    }
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(Duration::from_secs(8)).await;
        loop {
            // Read each time: it can be turned off while the app is open.
            if ac_core::Config::load(app.state::<Engine>().config()).is_ok_and(|c| c.app.updates) {
                look(&app).await;
            }
            tokio::time::sleep(Duration::from_secs(24 * 60 * 60)).await;
        }
    });
}

/// Asks for the newest version and brings it down when it is newer than this one.
async fn look(app: &AppHandle) {
    let updates = app.state::<Updates>();
    {
        let mut found = updates.found();
        if found.at_work {
            return;
        }
        found.at_work = true;
        found.failed = None;
    }
    let done = bring(app, &updates).await;
    let mut found = updates.found();
    found.at_work = false;
    if let Err(e) = done {
        tracing::warn!("looking for a newer version: {e}");
        found.failed = Some(e.to_string());
    }
}

async fn bring(app: &AppHandle, updates: &Updates) -> tauri_plugin_updater::Result<()> {
    let window = app.clone();
    let updater = app
        .updater_builder()
        // It ends this program without the usual goodbye.
        .on_before_exit(move || {
            let _ = window.save_window_state(KEPT);
        })
        .build()?;
    let update = updater.check().await?;
    {
        let mut found = updates.found();
        found.looked = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .ok()
            .map(|t| t.as_secs());
        let same = match (&found.update, &update) {
            (Some(had), Some(new)) => had.version == new.version,
            _ => false,
        };
        if same && found.file.is_some() {
            return Ok(());
        }
        (found.file, found.got, found.size) = (None, 0, 0);
        found.update.clone_from(&update);
    }
    let Some(update) = update else { return Ok(()) };
    let count = |more: usize, size: Option<u64>| {
        let mut found = updates.found();
        found.got += more;
        found.size = size.unwrap_or(0);
    };
    let file = update.download(count, || {}).await?;
    updates.found().file = Some(file);
    Ok(())
}

/// What the page shows: `ready` once it can be put in, `held` while something may not be
/// interrupted for it.
pub async fn stands(app: &AppHandle) -> Response {
    let held = held(app).await;
    let found = app.state::<Updates>();
    let found = found.found();
    Json(json!({
        "version": app.package_info().version.to_string(),
        "installed": installed(),
        "looking": found.at_work && found.update.is_none(),
        "next": found.update.as_ref().map(|u| &u.version),
        "notes": found.update.as_ref().and_then(|u| u.body.as_ref()),
        "ready": found.file.is_some(),
        "got": found.got,
        "size": found.size,
        "looked": found.looked,
        "failed": found.failed,
        "held": held,
    }))
    .into_response()
}

/// `do`: `look` for one now, or `install` the one that is here.
pub async fn act(app: &AppHandle, body: &Value) -> Response {
    let refuse = |why: String| (StatusCode::CONFLICT, why).into_response();
    match body["do"].as_str() {
        Some("look") if installed() => {
            let app = app.clone();
            tauri::async_runtime::spawn(async move { look(&app).await });
            Json(json!({})).into_response()
        }
        Some("look") => refuse("This one was built by hand, so it is updated by hand".into()),
        Some("install") => {
            if let Some(why) = held(app).await {
                return refuse(why);
            }
            // A session that is only waiting is let go first.
            app.state::<Engine>()
                .start(&json!({ "kind": "none" }))
                .await;
            let ready = {
                let updates = app.state::<Updates>();
                let found = updates.found();
                found.update.clone().zip(found.file.clone())
            };
            let Some((update, file)) = ready else {
                return refuse("It is not here yet".into());
            };
            // Ends this program; the installer opens the new one.
            match update.install(file) {
                Ok(()) => Json(json!({})).into_response(),
                Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
            }
        }
        _ => StatusCode::BAD_REQUEST.into_response(),
    }
}

/// Why this is no moment to end the program.
async fn held(app: &AppHandle) -> Option<String> {
    if let Some(what) = app.state::<Engine>().held().await {
        return Some(what.into());
    }
    let busy = app.state::<Desk>().busy();
    busy.first().map(|(_, what)| (*what).to_owned())
}
