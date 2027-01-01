//! Overlay and local API server (specs/09-streambot.md, "Overlay server"): axum on
//! `127.0.0.1` only. Overlay pages for OBS browser sources, a WebSocket that pushes
//! [`OverlayMsg`]s, `GET /api/state` and token-protected `POST /api/command`.

pub mod dvr;
mod edit;
mod media;
pub mod plugins;

mod pages;
mod socket;
mod theme;

pub use pages::*;
use socket::*;
pub use theme::*;

pub use edit::Edit;

use std::collections::BTreeMap;
use std::fs;
use std::net::{Ipv4Addr, SocketAddr};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use ac_core::command::Command;
use ac_core::config;
use ac_core::session_state::SessionState;
use ac_core::time::Clock;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{Path as UrlPath, Request, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tokio::sync::{broadcast, mpsc, watch};
use tokio::time::Instant;

/// Built-in overlays.
pub const OVERLAYS: [&str; 11] = [
    "now", "question", "toast", "brb", "latency", "chapters", "keys", "captions", "starting",
    "status", "alert",
];
const SFX: &str = include_str!("../overlays/sfx.js");
const SDK: &str = include_str!("../overlays/sdk.js");
const AUDIO: &str = include_str!("../overlays/audio.js");
const UI: &str = include_str!("../overlays/ui.js");
pub const TOKEN_HEADER: &str = "x-aftercast-token";

/// `{ "overlay": "question", "action": "show", "data": {...} }`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OverlayMsg {
    pub overlay: String,
    pub action: Action,
    #[serde(default)]
    pub data: Value,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Action {
    Show,
    Hide,
    Update,
}

/// Sends overlay messages to every connected page. Cheap to clone.
#[derive(Clone)]
pub struct Overlays {
    tx: broadcast::Sender<OverlayMsg>,
    /// Last show/hide per overlay, replayed to pages that (re)connect.
    last: Arc<Mutex<BTreeMap<String, OverlayMsg>>>,
    /// `[stream] delay_ms`: OBS shows its sources this late, so every overlay but the
    /// captions waits as long to stay with the picture. Changes live.
    delay_ms: Arc<AtomicU64>,
    /// Delayed messages, in order; `None` sends at once (no runtime, as in tests).
    queue: Option<mpsc::UnboundedSender<(Instant, OverlayMsg)>>,
    /// `:root { --bg: ... }` and every overlay's place, from `[overlay]` (see [`theme`]).
    theme: Arc<Mutex<String>>,
    /// `{ plugin id: { params, skin, enabled } }`, sent with the theme.
    theme_extra: Arc<Mutex<Value>>,
    /// `[overlay.<name>] hide_when`: overlay -> the overlays it hides for.
    rules: Arc<Mutex<BTreeMap<String, Vec<String>>>>,
    /// Overlays on screen: until a hide (`None`), or until a time for the ones that never hide.
    active: Arc<Mutex<BTreeMap<String, Option<std::time::Instant>>>>,
    /// The overlays hidden right now, as last sent.
    suppressed: Arc<Mutex<Vec<String>>>,
}

impl Default for Overlays {
    fn default() -> Self {
        Self {
            tx: broadcast::channel(256).0,
            last: Arc::default(),
            delay_ms: Arc::default(),
            queue: None,
            theme: Arc::new(Mutex::new(theme(&config::Overlay::default()))),
            theme_extra: Arc::new(Mutex::new(Value::Object(Default::default()))),
            rules: Arc::default(),
            active: Arc::default(),
            suppressed: Arc::default(),
        }
    }
}

impl Overlays {
    /// Overlays that can trail the picture (captions excepted), in order. Needs a tokio
    /// runtime.
    pub fn delayed(ms: u64) -> Self {
        let mut overlays = Self::default();
        overlays.set_delay(ms);
        let (tx, mut rx) = mpsc::unbounded_channel::<(Instant, OverlayMsg)>();
        let out = overlays.clone();
        tokio::spawn(async move {
            while let Some((at, msg)) = rx.recv().await {
                tokio::time::sleep_until(at).await;
                out.emit(msg);
            }
        });
        overlays.queue = Some(tx);
        overlays
    }

    pub fn set_delay(&self, ms: u64) {
        self.delay_ms.store(ms, Ordering::Relaxed);
    }

    /// New colors and places (and plugin settings): open pages restyle at once (not delayed),
    /// new pages load with them.
    pub fn set_theme(&self, css: String, plugins: Value) {
        *self.theme.lock().expect("overlay theme lock") = css.clone();
        *self.theme_extra.lock().expect("overlay theme lock") = plugins.clone();
        self.emit(OverlayMsg {
            overlay: "theme".into(),
            action: Action::Show,
            data: serde_json::json!({ "css": css, "plugins": plugins }),
        });
    }

    pub fn theme(&self) -> String {
        self.theme.lock().expect("overlay theme lock").clone()
    }

    pub fn send(&self, msg: OverlayMsg) {
        match &self.queue {
            // Through the queue even at 0 ms, so nothing overtakes what still waits there.
            Some(tx) if msg.overlay != "captions" => {
                let delay = Duration::from_millis(self.delay_ms.load(Ordering::Relaxed));
                let _ = tx.send((Instant::now() + delay, msg));
            }
            _ => self.emit(msg),
        }
    }

    /// How long overlays that never send a hide count as on screen.
    fn lately(name: &str) -> Option<Duration> {
        match name {
            "toast" => Some(Duration::from_millis(5500)),
            "captions" => Some(Duration::from_millis(4500)),
            "keys" => Some(Duration::from_millis(3000)),
            "alert" => Some(Duration::from_millis(7000)),
            _ => None,
        }
    }

    /// Which overlays are hidden because one they are set to hide for is on screen. Sent to the
    /// pages as the `__suppress` message whenever the set changes.
    pub fn suppress_tick(&self) {
        let now = std::time::Instant::now();
        let on: Vec<String> = {
            let active = self.active.lock().expect("overlay active lock");
            active
                .iter()
                .filter(|(_, until)| until.is_none_or(|t| t > now))
                .map(|(n, _)| n.clone())
                .collect()
        };
        let mut hidden: Vec<String> = self
            .rules
            .lock()
            .expect("overlay rules lock")
            .iter()
            .filter(|(_, by)| by.iter().any(|b| on.contains(b)))
            .map(|(n, _)| n.clone())
            .collect();
        hidden.sort();
        let mut last = self.suppressed.lock().expect("overlay suppressed lock");
        if *last != hidden {
            *last = hidden.clone();
            drop(last);
            self.emit(OverlayMsg {
                overlay: "__suppress".into(),
                action: Action::Show,
                data: serde_json::json!({ "names": hidden }),
            });
        }
    }

    pub fn set_rules(&self, rules: BTreeMap<String, Vec<String>>) {
        *self.rules.lock().expect("overlay rules lock") = rules;
    }

    fn emit(&self, msg: OverlayMsg) {
        if !msg.overlay.starts_with("__") && msg.overlay != "theme" {
            let mut active = self.active.lock().expect("overlay active lock");
            if msg.action == Action::Hide {
                active.remove(&msg.overlay);
            } else {
                let until = Self::lately(&msg.overlay).map(|d| std::time::Instant::now() + d);
                active.insert(msg.overlay.clone(), until);
            }
        }
        // Toasts are moments, not state: never replayed.
        if msg.action != Action::Update {
            let mut last = self.last.lock().expect("overlay state lock");
            last.insert(msg.overlay.clone(), msg.clone());
        }
        let _ = self.tx.send(msg);
    }
}

/// Everything the server needs from the session.
pub struct Shared {
    pub overlays: Overlays,
    pub state: watch::Receiver<SessionState>,
    pub commands: mpsc::UnboundedSender<Command>,
    pub clock: Arc<Clock>,
    pub token: String,
    /// `<home>/overlays`: files here override the built-in page, script and style.
    pub dir: PathBuf,
    /// `<home>/plugins`: one folder per installed overlay plugin.
    pub plugins: PathBuf,
    /// `aftercast.toml`: the desktop app saves overlay places into it.
    pub config: PathBuf,
    pub edit: Edit,
    /// More routes, of whoever runs the session (the desktop app's view of it).
    pub more: Router,
}

/// Binds `127.0.0.1:port` (0 picks a free port) and returns the address and the server
/// future to spawn.
pub async fn bind(
    port: u16,
    shared: Shared,
) -> std::io::Result<(SocketAddr, impl Future<Output = std::io::Result<()>>)> {
    let shared = Arc::new(shared);
    let (plugins_dir, config_file, rehearsing) = (
        shared.plugins.clone(),
        shared.config.clone(),
        shared.edit.samples || shared.edit.chat.is_some(),
    );
    let watch_overlays = shared.overlays.clone();
    let more = shared.more.clone();
    let listener = tokio::net::TcpListener::bind((Ipv4Addr::LOCALHOST, port)).await?;
    let addr = listener.local_addr()?;
    // The desktop app's: it hands them on with the token its page never sees.
    let edits = Router::new()
        .route("/rehearse/chat", post(edit::chat))
        .route("/edit/frames", get(edit::frames).post(edit::frame))
        .route("/edit/order", post(edit::order))
        .route("/edit/layers", get(edit::layers).post(edit::save_layers))
        .route("/edit/pack", post(edit::pack))
        .route("/edit/options", post(edit::options))
        .route("/edit/plugin", post(edit::plugin_param))
        .route("/edit/plugin-parts", post(edit::plugin_parts))
        .layer(axum::middleware::from_fn_with_state(shared.clone(), known));
    let app = Router::new()
        .route("/sdk/{file}", get(sdk))
        .route("/plugin/{id}/{*path}", get(plugin_file))
        .route("/api/plugins", get(plugins_json))
        .route("/overlay/assets/{file}", get(asset))
        .route("/overlay/{name}", get(page))
        .route("/overlay/skins/{overlay}/{file}", get(skin_css))
        .route("/overlay/sounds/{skin}/{file}", get(sound_file))
        .route("/overlay/music/{playlist}/{file}", get(media::music_index))
        .route("/overlay/cover/{playlist}/{file}", get(media::music_cover))
        .route("/overlay/upi.svg", get(media::upi_svg))
        .route("/overlay/brb.json", get(media::brb_json))
        .route("/ws", get(ws))
        .route("/api/state", get(state))
        .route("/api/command", post(command))
        .merge(edits)
        .with_state(shared)
        .merge(more)
        .layer(axum::middleware::from_fn(read_cors));
    let tick_overlays = shared_overlays_for_tick(&watch_overlays);
    tokio::spawn(async move {
        loop {
            tokio::time::sleep(Duration::from_millis(200)).await;
            tick_overlays.suppress_tick();
        }
    });
    // Plugins come and go while the server runs: the theme (their frames and settings) is
    // sent again when the set changes, and while rehearsing a saved file of a plugin reloads
    // its pages.
    tokio::spawn(async move {
        let overlays = watch_overlays;
        let mut seen: BTreeMap<String, u128> = BTreeMap::new();
        let mut first = true;
        loop {
            tokio::time::sleep(Duration::from_millis(900)).await;
            let found = plugins::scan(&plugins_dir);
            let before: Vec<String> = seen.keys().cloned().collect();
            let ids: Vec<String> = found.iter().map(|p| p.id.clone()).collect();
            seen.retain(|k, _| ids.contains(k));
            for p in &found {
                // Only a rehearsal reloads a saved file: on air every file need not be looked at.
                let at = if rehearsing {
                    plugins::newest(&p.dir)
                } else {
                    0
                };
                let was = seen.insert(p.id.clone(), at);
                if rehearsing && !first && was.is_some_and(|w| w != at) {
                    overlays.emit(OverlayMsg {
                        overlay: "__plugin".into(),
                        action: Action::Update,
                        data: serde_json::json!({ "id": p.id }),
                    });
                }
            }
            if !first
                && ids != before
                && let Ok(config) = config::Config::load(&config_file)
            {
                apply_theme(&overlays, &config, &plugins_dir);
            }
            first = false;
        }
    });
    Ok((addr, async move { axum::serve(listener, app).await }))
}

/// Reads the API token from `path`, creating a random one first if missing.
pub fn token(path: &Path) -> std::io::Result<String> {
    if let Ok(token) = fs::read_to_string(path)
        && !token.trim().is_empty()
    {
        return Ok(token.trim().to_owned());
    }
    let mut bytes = [0u8; 24];
    getrandom::fill(&mut bytes).map_err(std::io::Error::other)?;
    let token: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    fs::write(path, &token)?;
    Ok(token)
}

/// The `Host` a page was fetched from (127.0.0.1:port), for its Content-Security-Policy.
fn host_of(headers: &HeaderMap) -> &str {
    headers
        .get(header::HOST)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("127.0.0.1")
}

/// The read only services a plugin page may fetch from its opaque origin carry CORS headers; the
/// host's write endpoints, the editor and the session state never do.
async fn read_cors(req: Request, next: Next) -> Response {
    let read = req.method() == axum::http::Method::GET
        && [
            "/plugin/",
            "/sdk/",
            "/overlay/assets/",
            "/overlay/skins/",
            "/overlay/music/",
            "/overlay/cover/",
            "/overlay/sounds/",
            "/overlay/upi.svg",
        ]
        .iter()
        .any(|p| req.uri().path().starts_with(p));
    let mut res = next.run(req).await;
    if read {
        let h = res.headers_mut();
        h.insert(
            header::ACCESS_CONTROL_ALLOW_ORIGIN,
            header::HeaderValue::from_static("*"),
        );
        h.insert(
            header::ACCESS_CONTROL_EXPOSE_HEADERS,
            header::HeaderValue::from_static("Content-Range, Accept-Ranges, Content-Length"),
        );
    }
    res
}

async fn state(State(s): State<Arc<Shared>>) -> Json<SessionState> {
    Json(s.state.borrow().clone())
}

/// Only who can read the token file may change things.
async fn known(State(s): State<Arc<Shared>>, req: Request, next: Next) -> Response {
    let given = req.headers().get(TOKEN_HEADER).map(|v| v.as_bytes());
    if s.token.is_empty() || given != Some(s.token.as_bytes()) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    next.run(req).await
}

async fn command(
    State(s): State<Arc<Shared>>,
    headers: HeaderMap,
    Json(mut body): Json<Value>,
) -> Response {
    let token = headers.get(TOKEN_HEADER).and_then(|v| v.to_str().ok());
    if token != Some(s.token.as_str()) {
        return (
            StatusCode::UNAUTHORIZED,
            "missing or wrong X-Aftercast-Token",
        )
            .into_response();
    }
    // Time-stamped commands without a time happened now.
    if let Some(obj) = body.as_object_mut()
        && matches!(
            obj.get("cmd").and_then(Value::as_str),
            Some("checkpoint" | "mark" | "note")
        )
        && !obj.contains_key("pressed_at")
    {
        obj.insert("pressed_at".into(), s.clock.now_ts().to_string().into());
    }
    match serde_json::from_value::<Command>(body) {
        Ok(cmd) => match s.commands.send(cmd) {
            Ok(()) => StatusCode::ACCEPTED.into_response(),
            Err(_) => (StatusCode::SERVICE_UNAVAILABLE, "session ended").into_response(),
        },
        Err(e) => (StatusCode::BAD_REQUEST, e.to_string()).into_response(),
    }
}

#[cfg(test)]
mod tests;
