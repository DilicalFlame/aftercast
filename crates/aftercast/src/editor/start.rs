//! Getting a computer ready the first time: OBS, the YouTube sign-in, the microphone and
//! camera, and the tools that write down what is said. Each can be left for later.

use std::io::{BufRead, BufReader};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::time::Duration;

use ac_core::config::Config;
use ac_youtube::auth::{self, Auth, ClientSecret};
use axum::extract::State;
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::json;

use super::{Api, App, Job, refuse};
use crate::secret;

pub(super) fn routes() -> Router<Arc<App>> {
    Router::new()
        .route("/api/start/obs", get(obs).post(open_obs))
        .route("/api/start/obs/window", get(window).post(show_window))
        .route("/api/start/obs/password", post(obs_password))
        .route("/api/start/youtube", get(youtube).post(sign_in))
        .route("/api/start/youtube/key", post(key))
        .route("/api/start/tools", get(tools).post(get_tools))
}

fn config(app: &App) -> Result<Config, (axum::http::StatusCode, String)> {
    Config::load(&app.config_path).map_err(refuse)
}

/// Whether OBS answers, and what it has.
async fn obs(State(app): State<Arc<App>>) -> Api {
    let config = config(&app)?;
    let password = secret::resolve(&config.obs.password).unwrap_or(None);
    let target = ac_obs::Target::parse(&config.obs.url, password).map_err(refuse)?;
    let asked = tokio::time::timeout(Duration::from_secs(3), ac_obs::probe(&target)).await;
    Ok(Json(
        match asked.unwrap_or_else(|_| Err("timed out".into())) {
            Ok(snap) => {
                let device = |video| {
                    let mut of = snap.media.devices.iter().filter(move |d| d.video == video);
                    of.next().map(|d| d.name.clone())
                };
                json!({
                    "ok": true,
                    "scenes": snap.scenes.len(),
                    "names": snap.scenes,
                    "overlays": snap.media.items.iter().any(|i| i.overlay.is_some()),
                    "mic": device(false),
                    "camera": device(true),
                })
            }
            Err(e) => json!({
                "ok": false,
                "installed": crate::live::has_obs(&config.obs),
                // It is there and may only be getting ready.
                "running": crate::live::running(),
                // Answered, but not to us.
                "password": e.to_lowercase().contains("auth"),
                "error": e,
            }),
        },
    ))
}

async fn open_obs(State(app): State<Arc<App>>) -> Api {
    crate::live::open_obs(&app.home, &app.config_path, &config(&app)?.obs).map_err(refuse)?;
    Ok(Json(json!({})))
}

/// The window of OBS, which runs unseen: whether it shows.
async fn window(State(app): State<Arc<App>>) -> Api {
    let config = config(&app)?;
    let shown = crate::live::obs_shown(&config.obs);
    Ok(Json(json!({
        "installed": crate::live::has_obs(&config.obs),
        "open": shown.is_some(),
        "shown": shown == Some(true),
    })))
}

#[derive(Deserialize)]
struct WindowReq {
    show: bool,
}

async fn show_window(State(app): State<Arc<App>>, Json(req): Json<WindowReq>) -> Api {
    if !crate::live::show_obs(&config(&app)?.obs, req.show) {
        return Err(refuse(
            "OBS has no window yet: it is closed or still opening",
        ));
    }
    Ok(Json(json!({})))
}

#[derive(Deserialize)]
struct PasswordReq {
    password: String,
}

/// Keeps OBS's password in the system's keyring, never in the config.
async fn obs_password(State(app): State<Arc<App>>, Json(req): Json<PasswordReq>) -> Api {
    let config = config(&app)?;
    let name = config
        .obs
        .password
        .strip_prefix("keyring:")
        .ok_or_else(|| {
            refuse("the config names another place for this password: see [obs] password")
        })?;
    secret::store(name, req.password.trim()).map_err(refuse)?;
    obs(State(app)).await
}

/// Whether there is a key file for Google and a sign-in made with it. Asks nobody.
async fn youtube(State(app): State<Arc<App>>) -> Api {
    let config = config(&app)?;
    let file = app.home.path(&config.youtube.client_secret_file);
    Ok(Json(json!({
        "key": ClientSecret::load(&file).is_ok(),
        "ok": Auth::load(&file, &config.youtube.token_profile).is_ok(),
    })))
}

#[derive(Deserialize)]
struct KeyReq {
    path: PathBuf,
}

/// Takes the key file downloaded from Google Cloud.
async fn key(State(app): State<Arc<App>>, Json(req): Json<KeyReq>) -> Api {
    ClientSecret::load(&req.path)
        .map_err(|_| refuse("this is not the key of a Google desktop app"))?;
    let to = app.home.path(&config(&app)?.youtube.client_secret_file);
    if let Some(dir) = to.parent() {
        std::fs::create_dir_all(dir).map_err(refuse)?;
    }
    std::fs::copy(&req.path, &to).map_err(refuse)?;
    youtube(State(app)).await
}

/// Opens Google's page in the browser and waits until it comes back.
async fn sign_in(State(app): State<Arc<App>>) -> Api {
    let config = config(&app)?;
    let file = app.home.path(&config.youtube.client_secret_file);
    let login = auth::login(&file, &config.youtube.token_profile);
    tokio::time::timeout(Duration::from_secs(300), login)
        .await
        .map_err(|_| refuse("nobody signed in: try again"))?
        .map_err(refuse)?;
    youtube(State(app)).await
}

/// Whether the tools are there, and how far their download is.
async fn tools(State(app): State<Arc<App>>) -> Api {
    let config = config(&app)?;
    let model = &config.post.whisper_model;
    let job = app.job();
    let ours = job.kind == "setup";
    // The model comes last of what listening needs.
    let ok = app.home.whisper_python().exists()
        && std::fs::read_dir(app.home.models_dir()).is_ok_and(|d| {
            d.flatten()
                .any(|f| f.file_name().to_string_lossy().contains(model.as_str()))
        });
    Ok(Json(json!({
        "ok": ok && !(ours && job.running),
        "running": ours && job.running,
        "step": job.label,
        "done": job.done.len(),
        "error": job.error.as_ref().filter(|_| ours),
    })))
}

/// Runs `aftercast setup` in the background; its lines say how far it is.
async fn get_tools(State(app): State<Arc<App>>) -> Api {
    app.take("setup")?;
    let all = Arc::clone(&app);
    std::thread::spawn(move || {
        let ended = setup(&all);
        let mut job = all.job();
        job.running = false;
        job.error = ended.err();
    });
    tools(State(app)).await
}

fn setup(app: &App) -> Result<(), String> {
    let mut cmd = Command::new(crate::cli_exe().map_err(|e| e.to_string())?);
    cmd.arg("setup")
        .env("AFTERCAST_HOME", app.home.root())
        .env("AFTERCAST_CONFIG", &app.config_path)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = cmd.spawn().map_err(|e| e.to_string())?;
    let errors = child.stderr.take().expect("stderr is piped");
    let errors = std::thread::spawn(move || {
        let lines = BufReader::new(errors).lines().map_while(Result::ok);
        lines.filter(|l| !l.trim().is_empty()).last()
    });
    let said = BufReader::new(child.stdout.take().expect("stdout is piped"));
    for line in said.lines().map_while(Result::ok) {
        read_line(&mut app.job(), &line);
    }
    if child.wait().map_err(|e| e.to_string())?.success() {
        return Ok(());
    }
    let last = errors.join().ok().flatten();
    let last = last.unwrap_or_else(|| "it stopped: see logs/setup.log".into());
    Err(last.trim_start_matches("error: ").to_owned())
}

/// `now   <step>` starts one, `ok    <step> (12 s)` ends it.
fn read_line(job: &mut Job, line: &str) {
    if let Some(step) = line.strip_prefix("now   ") {
        step.clone_into(&mut job.label);
    } else if line.starts_with("ok    ") {
        let step = std::mem::take(&mut job.label);
        job.done.push(step);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_steps_of_the_setup_are_followed() {
        let mut job = Job::default();
        for line in [
            "installing into x",
            "now   uv",
            "ok    uv (0 s)",
            "now   model small",
        ] {
            read_line(&mut job, line);
        }
        assert_eq!(
            (job.label.as_str(), job.done),
            ("model small", vec!["uv".to_owned()])
        );
    }

    #[test]
    fn only_a_key_from_google_is_taken() {
        let dir = tempfile::tempdir().unwrap();
        let home = ac_core::Home::resolve(Some(dir.path().join("home"))).unwrap();
        home.init().unwrap();
        let app = App::new(
            &home,
            &home.config_file(),
            None,
            Default::default(),
            super::super::Open::default(),
        );
        let give = |text: &str| {
            let path = dir.path().join("down.json");
            std::fs::write(&path, text).unwrap();
            let rt = tokio::runtime::Runtime::new().unwrap();
            rt.block_on(key(State(Arc::clone(&app)), Json(KeyReq { path })))
        };
        assert!(give("{}").is_err());
        assert!(!home.join("state/client_secret.json").exists());
        let made = json!({ "installed": { "client_id": "a", "client_secret": "b",
            "auth_uri": "https://example.com/a", "token_uri": "https://example.com/t" } });
        assert_eq!(give(&made.to_string()).unwrap().0["key"], true);
    }
}
