//! The app's page in a browser, for looking at it and for driving it without a window:
//! `cargo run -p aftercast --example page -- 7990`. It serves `app/dist` and what the
//! engine answers, for the home of `AFTERCAST_HOME`, to this computer alone. Never point it
//! at a home with real recordings: see AGENTS.md.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use ac_core::home::Home;
use aftercast::editor::Desk;
use axum::extract::{Request, State};
use axum::http::header;
use axum::response::{IntoResponse, Response};
use axum::{Json, Router};

#[tokio::main]
async fn main() {
    let port = std::env::args().nth(1).unwrap_or_else(|| "7990".into());
    let home = Home::resolve(None).expect("a home");
    let config = std::env::var_os("AFTERCAST_CONFIG").map_or(home.config_file(), PathBuf::from);
    println!("{} at http://127.0.0.1:{port}", home.root().display());
    let desk = Desk::new(&home, &config);
    desk.work();
    let app = Router::new().fallback(answer).with_state(Arc::new(desk));
    let listener = tokio::net::TcpListener::bind(format!("127.0.0.1:{port}")).await;
    axum::serve(listener.expect("a free port"), app)
        .await
        .expect("it goes on");
}

async fn answer(State(desk): State<Arc<Desk>>, req: Request) -> Response {
    let path = req.uri().path().trim_start_matches('/').to_owned();
    match path.split('/').next().unwrap_or("") {
        "api" | "asset" | "media" | "font" | "p" => desk.call(req).await,
        // The window, updates and live sessions are the app's own: nothing of them here.
        "app" => Json(serde_json::json!({})).into_response(),
        _ => page(&path),
    }
}

fn page(path: &str) -> Response {
    let file = if path.is_empty() { "index.html" } else { path };
    let dist = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../app/dist");
    let kind = match file.rsplit_once('.').map_or("", |(_, x)| x) {
        "html" => "text/html; charset=utf-8",
        "js" => "text/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "svg" => "image/svg+xml",
        "woff2" => "font/woff2",
        _ => "application/octet-stream",
    };
    match std::fs::read(dist.join(file)).ok() {
        Some(bytes) if !file.contains("..") => {
            ([(header::CONTENT_TYPE, kind)], bytes).into_response()
        }
        _ => axum::http::StatusCode::NOT_FOUND.into_response(),
    }
}
