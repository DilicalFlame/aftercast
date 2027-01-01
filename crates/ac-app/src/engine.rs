//! The live session: a stream, a recording or a rehearsal. It runs in the command line program,
//! as a process of its own, so a stream goes on when this window closes or fails. The app talks
//! to it through its overlay server, and to one started in a terminal the same way.

use std::fs::{self, File};
use std::net::{Ipv4Addr, TcpListener};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use ac_core::Home;
use axum::Json;
use axum::extract::Request;
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};
use http_body_util::BodyExt;
use serde_json::{Value, json};

/// Canned YouTube and OBS in place of the real ones, for trying the pages.
pub const MOCK_ENV: &str = "AFTERCAST_APP_MOCK";
const TOKEN: &str = "x-aftercast-token";

pub struct Engine {
    home: Home,
    config: PathBuf,
    http: reqwest::Client,
    /// The session this app started, until it ended.
    child: Mutex<Option<Child>>,
}

impl Engine {
    pub fn new(home: &Home, config: &Path) -> Self {
        Self {
            home: home.clone(),
            config: config.to_path_buf(),
            // Longer than a request for news waits.
            http: reqwest::Client::builder()
                .no_proxy()
                .timeout(Duration::from_secs(40))
                .build()
                .unwrap_or_default(),
            child: Mutex::default(),
        }
    }

    pub fn config(&self) -> &Path {
        &self.config
    }

    /// What goes on in a session that may not be interrupted.
    pub async fn held(&self) -> Option<&'static str> {
        if !self.answers() {
            return None;
        }
        let view = self.view().await?;
        let on = view["begun"] != false && view["state"]["ended"] != true;
        on.then_some("A stream or a recording is on")
    }

    fn port(&self) -> u16 {
        ac_core::Config::load(&self.config).map_or(7878, |c| c.overlay.port)
    }

    /// Whether a session (or another program) answers on the overlay server's port. One of
    /// ours says when it does; else it is asked by taking the port, as a refused connection
    /// takes Windows two seconds.
    fn answers(&self) -> bool {
        let mut child = self.child.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(c) = child.as_mut()
            && matches!(c.try_wait(), Ok(None))
        {
            return self.said().contains("session ready");
        }
        drop(child);
        TcpListener::bind((Ipv4Addr::LOCALHOST, self.port())).is_err()
    }

    fn said(&self) -> String {
        fs::read_to_string(self.log()).unwrap_or_default()
    }

    fn log(&self) -> PathBuf {
        self.home.logs_dir().join("session.log")
    }

    /// `up`: there is a session to ask. `starting`: one is on its way. `waiting`: YouTube has
    /// no stream to go live with yet (the page where one is made). `failed`: why none came.
    pub fn stands(&self) -> Json<Value> {
        let said = self.said();
        let mut child = self.child.lock().unwrap_or_else(PoisonError::into_inner);
        let (mut starting, mut failed) = (false, None);
        if let Some(c) = child.as_mut() {
            match c.try_wait() {
                Ok(None) => starting = true,
                // One that failed is kept, to say why for as long as nothing else is started.
                Ok(Some(code)) if !code.success() => failed = Some(reason(&said)),
                Ok(Some(_)) => *child = None,
                Err(e) => failed = Some(e.to_string()),
            }
        }
        drop(child);
        let up = self.answers();
        let studio = said
            .split_whitespace()
            .find(|w| w.starts_with("https://studio.youtube.com/"));
        Json(json!({
            "up": up,
            "starting": starting && !up,
            "waiting": studio.filter(|_| starting && !up),
            "failed": failed,
        }))
    }

    /// Starts a session (`kind`: live, record or rehearse, in `series`; or
    /// overlays, only to change those), after the one that is
    /// there ended if it never began. `kind: "none"` only ends it.
    pub async fn start(&self, ask: &Value) -> Response {
        let refuse = |why: &str| (StatusCode::CONFLICT, why.to_owned()).into_response();
        let kind = ask["kind"].as_str().unwrap_or("");
        if !["live", "record", "rehearse", "overlays", "none"].contains(&kind) {
            return StatusCode::BAD_REQUEST.into_response();
        }
        if self.answers() {
            let Some(view) = self.view().await else {
                return refuse(
                    "Another program uses the port of the overlays. Close it, or choose another port in Settings.",
                );
            };
            let over = over(&view);
            if !over && kind != "none" {
                return refuse("A session is still running");
            }
            self.command(json!({ "cmd": "quit" })).await;
        }
        if !self.gone().await {
            return refuse("The last session is still closing. Try again in a moment.");
        }
        if kind == "none" {
            return Json(json!({})).into_response();
        }
        match self.spawn(kind, ask) {
            Ok(child) => {
                *self.child.lock().unwrap_or_else(PoisonError::into_inner) = Some(child);
                Json(json!({})).into_response()
            }
            Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
        }
    }

    /// The app closes: what it started ends with it when nothing goes on in it (the overlay
    /// editor, a page before going live, one that is over). A stream, a recording or a rehearsal goes on.
    pub async fn leave(&self) {
        // One that only just started cannot be told yet.
        for _ in 0..15 {
            let ours = {
                let mut child = self.child.lock().unwrap_or_else(PoisonError::into_inner);
                child
                    .as_mut()
                    .is_some_and(|c| matches!(c.try_wait(), Ok(None)))
            };
            if !ours {
                return;
            }
            if self.answers() {
                if self.view().await.is_some_and(|v| over(&v)) {
                    self.command(json!({ "cmd": "quit" })).await;
                }
                return;
            }
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
    }

    /// Waits for the last session to be over; one still waiting for a stream is stopped.
    async fn gone(&self) -> bool {
        for _ in 0..60 {
            if self.log().is_file() && self.said().contains("Waiting for it") {
                let mut child = self.child.lock().unwrap_or_else(PoisonError::into_inner);
                if let Some(mut c) = child.take() {
                    let _ = c.kill();
                    let _ = c.wait();
                }
                let _ = File::create(self.log());
            }
            let running = {
                let mut child = self.child.lock().unwrap_or_else(PoisonError::into_inner);
                child
                    .as_mut()
                    .is_some_and(|c| matches!(c.try_wait(), Ok(None)))
            };
            if !running && !self.answers() {
                *self.child.lock().unwrap_or_else(PoisonError::into_inner) = None;
                return true;
            }
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
        false
    }

    fn spawn(&self, kind: &str, ask: &Value) -> std::io::Result<Child> {
        let program = std::env::current_exe()?
            .with_file_name(format!("aftercast{}", std::env::consts::EXE_SUFFIX));
        fs::create_dir_all(self.home.logs_dir())?;
        let log = File::create(self.log())?;
        let mut cmd = Command::new(program);
        cmd.arg("--home").arg(self.home.root());
        cmd.arg("--config").arg(&self.config).arg("--serve");
        if let Some(dir) = std::env::var_os(MOCK_ENV) {
            cmd.arg("--mock").arg(dir);
        }
        if let Some(series) = ask["series"].as_str().filter(|s| !s.is_empty()) {
            cmd.arg(format!("--series={series}"));
        }
        match kind {
            "live" => {
                if let Some(link) = ask["link"].as_str().filter(|l| !l.is_empty()) {
                    cmd.arg("--").arg(link);
                }
            }
            "overlays" => {
                cmd.args(["overlay", "edit"]);
            }
            kind => {
                cmd.arg(kind);
            }
        }
        cmd.stdin(Stdio::null())
            .stdout(log.try_clone()?)
            .stderr(log);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }
        cmd.spawn()
    }

    fn token(&self) -> String {
        fs::read_to_string(self.home.join("state/api-token"))
            .map(|t| t.trim().to_owned())
            .unwrap_or_default()
    }

    async fn view(&self) -> Option<Value> {
        let url = format!("http://127.0.0.1:{}/live/view", self.port());
        let got = self.http.get(url).header(TOKEN, self.token());
        let got = got.timeout(Duration::from_secs(5)).send().await.ok()?;
        serde_json::from_slice(&got.bytes().await.ok()?).ok()
    }

    async fn command(&self, cmd: Value) {
        let url = format!("http://127.0.0.1:{}/api/command", self.port());
        let sent = self.http.post(url).header(TOKEN, self.token());
        let sent = sent.header(header::CONTENT_TYPE, "application/json");
        if let Err(e) = sent.body(cmd.to_string()).send().await {
            tracing::warn!("telling the session: {e}");
        }
    }

    /// Hands a request of the page on to the session, with the token the page never sees.
    pub async fn pass(&self, req: Request) -> Response {
        if req.method() != axum::http::Method::GET && !req.headers().contains_key("x-aftercast") {
            return StatusCode::FORBIDDEN.into_response();
        }
        if !self.answers() {
            return (StatusCode::SERVICE_UNAVAILABLE, "no session is running").into_response();
        }
        let (parts, body) = req.into_parts();
        let path = parts.uri.path_and_query().map_or("", |p| p.as_str());
        let path = path.strip_prefix("/engine").unwrap_or(path);
        let url = format!("http://127.0.0.1:{}{path}", self.port());
        let mut out = self
            .http
            .request(parts.method, url)
            .header(TOKEN, self.token());
        for name in [header::CONTENT_TYPE, header::RANGE] {
            if let Some(v) = parts.headers.get(&name) {
                out = out.header(name, v);
            }
        }
        let body = body.collect().await.map(|b| b.to_bytes());
        match out.body(body.unwrap_or_default()).send().await {
            Ok(got) => {
                let mut answer = Response::builder().status(got.status());
                for name in [header::CONTENT_TYPE, header::CONTENT_RANGE] {
                    if let Some(v) = got.headers().get(&name) {
                        answer = answer.header(name, v);
                    }
                }
                let bytes = got.bytes().await.unwrap_or_default();
                answer
                    .body(bytes.into())
                    .unwrap_or_else(|e| (StatusCode::BAD_GATEWAY, e.to_string()).into_response())
            }
            Err(e) => (StatusCode::SERVICE_UNAVAILABLE, e.to_string()).into_response(),
        }
    }
}

/// Whether nothing would be lost if the session ended now.
fn over(view: &Value) -> bool {
    view["begun"] == false || view["state"]["ended"] == true
}

/// Why a session did not start, from what it said last.
fn reason(said: &str) -> String {
    let mut lines = said.lines().map(str::trim).filter(|l| !l.is_empty());
    let last = lines
        .next_back()
        .unwrap_or("The session ended without saying why");
    let text = last.strip_prefix("error: ").unwrap_or(last);
    let mut chars = text.chars();
    chars
        .next()
        .map_or_else(String::new, |c| c.to_uppercase().chain(chars).collect())
}

#[cfg(test)]
mod tests {
    use super::reason;

    #[test]
    fn the_last_line_says_why() {
        assert_eq!(reason("one\nerror: sign in first\n\n"), "Sign in first");
        assert_eq!(reason(""), "The session ended without saying why");
    }
}
