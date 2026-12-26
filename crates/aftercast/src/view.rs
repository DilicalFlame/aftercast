//! What a live session shows and is asked, whichever program draws it: the terminal app
//! (`ac-tui`) in this process, or the desktop app over the local API.

use std::collections::VecDeque;
use std::sync::Arc;

use ac_core::chat::ChatMessage;
use ac_core::session::SessionMeta;
use ac_core::session_state::SessionState;
use ac_core::time::Timestamp;
use ac_template::Description;
use ac_template::chapters::Chapter;

/// Snapshot of a live session published by the controller after every change.
#[derive(Debug, Clone)]
pub struct View {
    /// Session folder name, e.g. `2026-11-19_ep042`.
    pub session: String,
    /// The session's `README.md` (`r` opens it in Neovim).
    pub readme: std::path::PathBuf,
    /// The config in effect; the settings page (`,`) shows and edits it.
    pub config: Arc<ac_core::config::Config>,
    /// `aftercast.toml`, written by the settings page, then reloaded.
    pub config_path: std::path::PathBuf,
    /// The session was started from Home. Before that nothing lasting or public happens.
    pub begun: bool,
    /// A new session (a draft until started; quitting before that keeps nothing).
    pub fresh: bool,
    /// OBS scenes, audio inputs and scene sources (empty while OBS is down).
    pub obs: Arc<ac_core::obs::Media>,
    /// The sources of the scene the app edits, with their places, and the one looked at.
    pub obs_scene: Arc<ac_core::obs::SceneDetail>,
    pub obs_source: Arc<ac_core::obs::SourceDetail>,
    /// The overlay editor alone (`aftercast --serve overlay edit`), not a rehearsal.
    pub samples: bool,
    /// Live audio peaks per input, filled while a page with meters is open.
    pub levels: ac_core::obs::Levels,
    pub meta: SessionMeta,
    pub state: SessionState,
    pub chapters: Vec<Chapter>,
    /// Last successful render (kept while the README has errors).
    pub description: Option<Description>,
    pub render_error: Option<String>,
    pub quota_remaining: i64,
    /// One-line feedback for the last action, e.g. "description unchanged".
    pub notice: Option<String>,
    pub preflight: Vec<Check>,
    /// The broadcast and its stream as YouTube reports them; `None` until it answered.
    pub youtube: Option<ac_core::youtube::LiveStatus>,
    /// Last chat messages, oldest first.
    pub chat: Arc<VecDeque<ChatMessage>>,
    /// A `!title` from chat waiting for `y`/`n`.
    pub pending_title: Option<String>,
    pub latency_running: bool,
    /// When OBS put the starting scene on air: the clock the overlay counts from too.
    pub starting_since: Option<Timestamp>,
    /// When the end screen runs out and the stream ends (`:end`), while it shows.
    pub ending_at: Option<Timestamp>,
    /// Measured latency, else the configured default.
    pub latency_s: f64,
    pub keys: KeysStatus,
    /// Stored keys per minute, last minutes, oldest first.
    pub keys_per_min: Vec<u32>,
    /// The series this session belongs to.
    pub series: SeriesInfo,
    /// Set when `:series` quit this run so that a new one starts in that series.
    pub restart_series: Option<String>,
    /// A recording: disk space, dropped frames and file size as OBS last said.
    pub rec: Option<ac_core::obs::RecStats>,
    /// Seconds recorded so far, pauses left out.
    pub rec_s: f64,
    /// A rehearsal: YouTube and its viewers are pretend.
    pub rehearse: bool,
    /// The session's title, on YouTube too for a stream.
    pub title: String,
    /// Watching now, and the most there were (YouTube tells them once a minute).
    pub viewers: Option<u64>,
    pub most_viewers: u64,
    /// Overlays turned off with `:overlay <name> off`.
    pub overlays_off: std::collections::BTreeSet<String>,
}

/// What Home shows about the session's series.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SeriesInfo {
    pub slug: String,
    pub name: String,
    pub short: String,
    /// Every series, for switching on Home (`c`).
    pub all: Vec<SeriesChoice>,
    /// Episodes in the series, this one included.
    pub episodes: usize,
    /// Total length of the recorded episodes, in seconds.
    pub aired_s: f64,
}

/// A series Home can switch to.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SeriesChoice {
    pub slug: String,
    pub name: String,
    pub short: String,
}

/// Key capture as shown in the status bar (privacy is shown from the session state).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeysStatus {
    /// `capture.keys = false`.
    Off,
    /// Waiting for the keyboard hook (or no hook: headless).
    Starting,
    On,
    Error,
}

/// One pre-flight checklist item.
#[derive(Debug, Clone, PartialEq)]
pub struct Check {
    pub label: String,
    pub state: CheckState,
    pub detail: String,
    /// How to fix it, while it is not fine (Home shows it under the check).
    pub fix: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CheckState {
    Ok,
    Fail,
    /// Not known yet (e.g. OBS not connected).
    Pending,
}

/// Input that arrives from outside the terminal, e.g. global hotkeys.
#[derive(Debug, Clone, PartialEq)]
pub enum External {
    /// Checkpoint hotkey: time captured at the press, title asked in the TUI.
    Checkpoint(Timestamp),
    Message(String),
}

/// What the end prompt asked for, done by the caller once the terminal is back to normal.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Then {
    #[default]
    Nothing,
    /// `p`: post-process.
    Post,
    /// `e` (a recording): open the editor.
    Editor,
}
