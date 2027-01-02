//! The aftercast desktop app: a window around the page in `app/`, and the page's way to the
//! engine. The page is served, and its requests are answered, through one scheme inside this
//! process: nothing listens on a port for it.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod engine;
#[cfg(windows)]
mod files;
mod update;

use std::path::PathBuf;
use std::sync::Mutex;

use aftercast::editor::Desk;
use aftercast::links;
use axum::Json;
use axum::body::Body;
use axum::extract::Request;
use axum::http::{Method, StatusCode, header};
use axum::response::{IntoResponse, Response};
use engine::Engine;
use http_body_util::BodyExt;
use serde_json::{Value, json};
use tauri::webview::NewWindowResponse;
use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder};
use tauri_plugin_autostart::ManagerExt;
use tauri_plugin_deep_link::DeepLinkExt;
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_window_state::{AppHandleExt, StateFlags};

/// The scheme the page lives on: `http://ac.localhost` in the WebView of Windows.
const SCHEME: &str = "ac";
/// Where the page is, as WebView2 names it.
#[cfg(windows)]
const ORIGIN: &str = "http://ac.localhost/";
/// A folder to serve the page from in place of the built-in one, read at every request (for
/// working on the page without rebuilding the app).
const PAGE_ENV: &str = "AFTERCAST_APP_PAGE";

/// What is kept of the window from one start to the next.
const KEPT: StateFlags = StateFlags::SIZE
    .union(StateFlags::POSITION)
    .union(StateFlags::MAXIMIZED);

/// The place a link asked for before the page was there to show it.
#[derive(Default)]
struct Asked(Mutex<Option<String>>);

/// The console every tool this app runs (ffmpeg, Python, the command line) shares, and which
/// nobody sees. Without it Windows opens a black window for each of them. It is taken over
/// from a program started for it: a console made by this one would show for a moment.
#[cfg(windows)]
fn share_hidden_console() -> std::io::Result<()> {
    use std::os::windows::process::CommandExt;
    use std::process::{Command, Stdio};
    use std::time::{Duration, Instant};
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    const ACCESS_DENIED: i32 = 5;
    // Waits for a line, so its console is there until we have it too.
    let mut other = Command::new("cmd")
        .args(["/D", "/C", "set /p wait="])
        .creation_flags(CREATE_NO_WINDOW)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    let since = Instant::now();
    // It has no console yet when it was only just started: asked at once, this always fails.
    let shared = loop {
        // SAFETY: takes a process id and touches no memory of ours.
        if unsafe { windows_sys::Win32::System::Console::AttachConsole(other.id()) } != 0 {
            break Ok(());
        }
        let e = std::io::Error::last_os_error();
        if e.raw_os_error() == Some(ACCESS_DENIED) {
            break Ok(()); // started in a terminal: the tools share that one
        }
        if since.elapsed() > Duration::from_secs(2) {
            break Err(e);
        }
        std::thread::sleep(Duration::from_millis(5));
    };
    drop(other.stdin.take());
    let _ = other.wait();
    shared
}

fn main() {
    #[cfg(windows)]
    let console = std::thread::spawn(share_hidden_console); // it takes a moment: beside the rest
    let home = match ac_core::Home::resolve(None) {
        Ok(home) => home,
        Err(e) => {
            eprintln!("error: {e}");
            std::process::exit(1);
        }
    };
    let config =
        std::env::var_os("AFTERCAST_CONFIG").map_or_else(|| home.config_file(), PathBuf::from);
    // The first start on this computer: a home, and the page that gets everything ready.
    let first = !config.is_file();
    if first && let Err(e) = home.init() {
        eprintln!("error: {e}");
    }
    ac_core::logging::init(&home.logs_dir(), 0, false);
    tauri::Builder::default()
        // First, so a second start only hands its link over and ends.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _dir| {
            show(app);
        }))
        .plugin(tauri_plugin_deep_link::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_autostart::Builder::new().build())
        // Where the window was, its size and whether it filled the screen: as it was left.
        .plugin(
            tauri_plugin_window_state::Builder::default()
                .with_state_flags(KEPT)
                .build(),
        )
        .manage(Asked::default())
        .manage(update::Updates::default())
        .register_asynchronous_uri_scheme_protocol(SCHEME, |ctx, request, responder| {
            let app = ctx.app_handle().clone();
            tauri::async_runtime::spawn(async move {
                let answer = answer(&app, request.map(Body::from)).await;
                let (parts, body) = answer.into_parts();
                let bytes = body.collect().await.map(|b| b.to_bytes().to_vec());
                responder.respond(axum::http::Response::from_parts(
                    parts,
                    bytes.unwrap_or_default(),
                ));
            });
        })
        .setup(move |app| {
            // Before the first tool is started.
            #[cfg(windows)]
            if let Ok(Err(e)) = console.join() {
                tracing::warn!("no hidden console, tools will open windows: {e}");
            }
            let desk = Desk::new(&home, &config);
            // The first time the welcome page asks about OBS.
            if !first && std::env::var_os(engine::MOCK_ENV).is_none() {
                desk.start_obs();
            }
            desk.work();
            app.manage(desk);
            app.manage(Engine::new(&home, &config));
            let handle = app.handle().clone();
            if first {
                go(&handle, "welcome");
            }
            for url in app.deep_link().get_current()?.unwrap_or_default() {
                go(&handle, url.as_str());
            }
            app.deep_link().on_open_url(move |event| {
                for url in event.urls() {
                    go(&handle, url.as_str());
                }
            });
            let url = format!("{SCHEME}://localhost/").parse()?;
            let window = WebviewWindowBuilder::new(app, "main", WebviewUrl::CustomProtocol(url))
                .title("Aftercast")
                // The size it goes to when it stops filling the screen.
                .inner_size(1360.0, 800.0)
                .min_inner_size(960.0, 600.0)
                .center()
                .decorations(false)
                // Shown once it is where it was left, so it is not seen moving there.
                .visible(false)
                .background_color(tauri::window::Color(0x1a, 0x1a, 0x1c, 0xff))
                // Files are dropped on the page itself, which knows where they landed.
                .disable_drag_drop_handler()
                // A link out of the app belongs in the browser.
                .on_new_window(|url, _| {
                    if matches!(url.scheme(), "http" | "https") {
                        let _ = open::that_detached(url.as_str());
                    }
                    NewWindowResponse::Deny
                })
                .build()?;
            #[cfg(windows)]
            files::tell_paths(&window)?;
            #[cfg(windows)]
            files::allow_camera(&window)?;
            // The first time there is nothing to go back to: it fills the screen.
            let kept = app.path().app_config_dir()?.join(app.handle().filename());
            if !kept.is_file() {
                window.maximize()?;
            }
            window.show()?;
            update::watch(app.handle());
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("the app to start")
        .run(|app, event| {
            if matches!(event, tauri::RunEvent::Exit) {
                tauri::async_runtime::block_on(app.state::<Engine>().leave());
            }
        });
}

/// Brings the window to the front.
fn show(app: &AppHandle) -> Option<WebviewWindow> {
    let window = app.get_webview_window("main")?;
    let _ = window.unminimize();
    let _ = window.set_focus();
    Some(window)
}

/// Shows the place a link names. One that names none opens Home, which says so.
fn go(app: &AppHandle, link: &str) {
    let place = links::place(link).unwrap_or_else(|| "home?unknown=1".into());
    *app.state::<Asked>().0.lock().expect("link lock") = Some(place);
    if let Some(window) = show(app) {
        // The page asks for it; before it is loaded there is nothing to tell.
        let _ = window.eval("window.asked?.()");
    }
}

/// One request of the page: the app's own, the engine's, or a file of the page.
async fn answer(app: &AppHandle, req: Request) -> Response {
    let path = req.uri().path().to_owned();
    let first = path.split('/').nth(1).unwrap_or("");
    match first {
        "app" => own(app, req).await,
        "engine" => app.state::<Engine>().pass(req).await,
        "api" | "asset" | "media" | "font" | "p" => app.state::<Desk>().call(req).await,
        _ => page(app, &path),
    }
}

fn page(app: &AppHandle, path: &str) -> Response {
    let file = match path.trim_start_matches('/') {
        "" => "index.html",
        file => file,
    };
    let found = match std::env::var_os(PAGE_ENV) {
        Some(dir) if !file.contains("..") => std::fs::read(PathBuf::from(dir).join(file)).ok(),
        _ => app.asset_resolver().get(file.into()).map(|a| a.bytes),
    };
    let kind = match file.rsplit_once('.').map_or("", |(_, x)| x) {
        "html" => "text/html; charset=utf-8",
        "js" => "text/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "svg" => "image/svg+xml",
        "woff2" => "font/woff2",
        "png" => "image/png",
        "jpg" => "image/jpeg",
        "txt" => "text/plain; charset=utf-8",
        _ => "application/octet-stream",
    };
    match found {
        Some(bytes) => ([(header::CONTENT_TYPE, kind)], bytes).into_response(),
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

/// What the page asks of the app itself.
async fn own(app: &AppHandle, req: Request) -> Response {
    let path = req.uri().path().to_owned();
    if req.method() == Method::GET {
        return match path.as_str() {
            "/app/asked" => {
                let place = app.state::<Asked>().0.lock().expect("link lock").take();
                Json(json!({ "place": place })).into_response()
            }
            "/app/session" => app.state::<Engine>().stands().into_response(),
            // Whether it opens when Windows starts.
            "/app/starts" => {
                let on = app.autolaunch().is_enabled().unwrap_or(false);
                Json(json!({ "on": on })).into_response()
            }
            "/app/update" => update::stands(app).await,
            _ => StatusCode::NOT_FOUND.into_response(),
        };
    }
    // As for the engine: a header no page from another site can send.
    if !req.headers().contains_key("x-aftercast") {
        return StatusCode::FORBIDDEN.into_response();
    }
    let body = req.into_body().collect().await.map(|b| b.to_bytes());
    let body: Value = serde_json::from_slice(&body.unwrap_or_default()).unwrap_or_default();
    if path == "/app/session" {
        return app.state::<Engine>().start(&body).await;
    }
    if path == "/app/update" {
        return update::act(app, &body).await;
    }
    if path == "/app/starts" {
        let on = body["on"].as_bool().unwrap_or(false);
        let auto = app.autolaunch();
        return match if on { auto.enable() } else { auto.disable() } {
            Ok(()) => Json(json!({ "on": on })).into_response(),
            Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
        };
    }
    let Some(window) = app.get_webview_window("main") else {
        return StatusCode::GONE.into_response();
    };
    // A folder of this computer, chosen in the system's own window; none when it is closed.
    if path == "/app/folder" {
        let (tell, told) = tokio::sync::oneshot::channel();
        let ask = app.dialog().file().set_parent(&window);
        ask.pick_folder(|folder| {
            let _ = tell.send(folder);
        });
        let folder = told.await.ok().flatten().map(|f| f.to_string());
        return Json(json!({ "path": folder })).into_response();
    }
    // Where a picture is saved; none when the window is closed.
    if path == "/app/save" {
        let (tell, told) = tokio::sync::oneshot::channel();
        let name = body["name"].as_str().unwrap_or("Picture.png");
        let ask = app.dialog().file().set_parent(&window);
        let ask = ask.set_file_name(name).add_filter("PNG", &["png"]);
        ask.save_file(|file| {
            let _ = tell.send(file);
        });
        let file = told.await.ok().flatten().map(|f| f.to_string());
        return Json(json!({ "path": file })).into_response();
    }
    let done = match (path.as_str(), body["do"].as_str().unwrap_or("")) {
        ("/app/window", "minimize") => window.minimize(),
        ("/app/window", "maximize") => match window.is_maximized() {
            Ok(true) => window.unmaximize(),
            _ => window.maximize(),
        },
        // For the button that says what a press of it does.
        ("/app/window", "look") => Ok(()),
        ("/app/window", "close") => window.close(),
        _ => return StatusCode::NOT_FOUND.into_response(),
    };
    match done {
        Ok(()) => {
            Json(json!({ "maximized": window.is_maximized().unwrap_or(false) })).into_response()
        }
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}

#[cfg(all(test, windows))]
mod tests {
    use std::os::windows::process::CommandExt;
    use std::process::Command;

    use windows_sys::Win32::System::Console::GetConsoleCP;

    /// Runs itself again without a console, as the installed app starts.
    #[test]
    fn tools_get_a_hidden_console() {
        const DETACHED_PROCESS: u32 = 0x0000_0008;
        const AGAIN: &str = "AFTERCAST_TEST_NO_CONSOLE";
        // 0 without a console.
        let has_console = || unsafe { GetConsoleCP() } != 0;
        if std::env::var_os(AGAIN).is_some() {
            assert!(!has_console());
            super::share_hidden_console().unwrap();
            assert!(has_console());
            return;
        }
        let out = Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "tests::tools_get_a_hidden_console"])
            .env(AGAIN, "1")
            .creation_flags(DETACHED_PROCESS)
            .output()
            .unwrap();
        let said = String::from_utf8_lossy(&out.stdout);
        assert!(out.status.success() && said.contains("1 passed"), "{said}");
    }
}
