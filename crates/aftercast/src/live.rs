//! Live session: startup, the controller loop, YouTube polling and README watching
//! (specs/01-architecture.md, specs/04-session-and-folders.md "Lifecycle").

mod captions;
mod capture;
mod chat;
mod fake;
mod latency;
mod obs;
pub mod page;

mod describe;
mod golive;
mod recording;
mod start;
mod title;

pub use start::*;

pub(crate) use obs::{has_obs, keeper, launch, obs_shown, open_obs, running, show_obs};

mod commands;
mod preflight;
mod rehearse;
mod youtube;

use rehearse::*;
use youtube::*;

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::fs;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use crate::view::{Check, CheckState, KeysStatus, View};
use ac_core::Home;
use ac_core::chat::ChatMessage;
use ac_core::command::Command;
use ac_core::config::Config;
use ac_core::event::EventLog;
use ac_core::event::{
    EndReason, Event, EventKind, OutputState, PushTrigger, QuestSource, ServiceStatus, Source,
    StreamStatus,
};
use ac_core::recordings::Recordings;
use ac_core::session::{NewSession, Session, Status};
use ac_core::session_state::SessionState;
use ac_core::state::State;
use ac_core::time::{Clock, Timestamp};
use ac_template::chapters::Chapter;
use ac_template::{ContextInput, Description, README_NAME, RenderError, Renderer};
use ac_youtube::auth::Auth;
use ac_youtube::quota::{QuotaGuard, Spent};
use ac_youtube::{Broadcast, Client, LiveContent};
use notify::{RecursiveMode, Watcher};
use tokio::sync::{broadcast, mpsc, oneshot, watch};
use tokio::time::{Instant, interval, sleep, sleep_until};

use crate::error::{AppError, Result};

/// Wait after the last README change before rendering (editors save in bursts).
const README_DEBOUNCE: Duration = Duration::from_millis(500);
/// Buffered events are written to disk at least this often.
const FLUSH_EVERY: Duration = Duration::from_millis(250);

/// Messages into the controller besides plain UI commands.
#[derive(Debug)]
pub enum Msg {
    /// A command whose caller waits until it has been handled (scripts).
    Command(Command, oneshot::Sender<()>),
    Spent(Spent),
    Broadcast(Result<Broadcast, String>),
    /// Where the broadcast stands on YouTube, and a note if a transition was refused.
    YtStatus(Result<ac_youtube::LiveStatus, String>, Option<String>),
    ReadmeChanged,
    /// A file in `<home>/overlays` changed (rehearse only).
    OverlaysChanged,
    Obs(ac_obs::Update),
    Chat(ac_youtube::chat::ChatUpdate),
    /// The external current-quest file changed.
    QuestFile,
    /// Answered once everything sent before it is handled and published (scripts).
    Barrier(oneshot::Sender<()>),
    /// A key press from the keyboard hook (or a script), not yet filtered.
    Key(ac_capture::keys::RawKey),
    /// The keyboard hook started, or why it failed.
    KeysHook(std::result::Result<(), String>),
    /// Read new lines from the shell spool.
    ShellPoll,
    /// A live caption line (partial or final).
    Caption(captions::Caption),
    /// The `:end` end screen has run its time.
    EndDue,
    /// Something to tell the streamer from a background task.
    Notice(String),
    /// Time to see whether an automatic latency measurement is due.
    LatencyTick,
    /// An automatic latency measurement finished.
    LatencyAuto(std::result::Result<f64, String>),
    /// A recording asks OBS for its disk space, dropped frames and file size.
    StatsTick,
}

/// Where OBS shows the facecam: scene, item, left/top/width/height, canvas size.
type FacecamPlace = (String, i64, [f32; 4], (f32, f32));

/// Everything a UI needs to drive and display a running session.
pub struct Handles {
    pub clock: Arc<Clock>,
    pub commands: mpsc::UnboundedSender<Command>,
    pub msgs: mpsc::UnboundedSender<Msg>,
    pub view: watch::Receiver<Arc<View>>,
    /// Subscribed before the first event, so no startup event is missed.
    pub events: broadcast::Receiver<Arc<Event>>,
    pub controller: tokio::task::JoinHandle<()>,
    /// Where the overlay server answers, or why it does not.
    pub server: std::result::Result<SocketAddr, String>,
}

pub struct Options<'a> {
    pub link: Option<&'a str>,
    pub mock: Option<&'a Path>,
    pub allow_ended: bool,
    /// The series for a new session (none: the one used last).
    pub series: Option<&'a str>,
    /// `aftercast rehearse`: real OBS and overlays; simulated YouTube and chat; a throwaway
    /// session under `<home>/rehearse/`; overlay files reload in OBS when saved.
    pub rehearse: bool,
    /// `aftercast record`: OBS records into a session of the series; no YouTube at all. Such a
    /// session has no `video_id`.
    pub record: bool,
    /// `--serve overlay edit`: only for the app's overlay editor; OBS's overlay pages
    /// play their samples.
    pub samples: bool,
    /// Run for the desktop app, with no screen of its own.
    pub serve: bool,
    /// Start the session at once (headless, scripts). Otherwise the TUI's Home starts it;
    /// until then a new session is a draft that quitting deletes.
    pub begin: bool,
}

/// Overlay files are reloaded in OBS this long after the last change (editors write twice).
const OVERLAY_DEBOUNCE: Duration = Duration::from_millis(300);

/// Owns the session: turns commands and service messages into events, which it appends
/// to `events.jsonl` before broadcasting (so a slow subscriber can never lose them).
struct Controller {
    home: Home,
    config_path: PathBuf,
    /// Shared with the TUI's settings page through [`View`].
    config: Arc<Config>,
    clock: Arc<Clock>,
    yt: Arc<Client>,
    msg_tx: mpsc::UnboundedSender<Msg>,
    /// Set when the session starts (slows `watch_status`).
    begun_flag: Arc<std::sync::atomic::AtomicBool>,
    /// Last `live_status`, `None` until YouTube answered.
    yt_status: Option<ac_youtube::LiveStatus>,
    /// Go Live is running: the broadcast is being moved to live.
    going_live: bool,
    /// OBS streaming was started by itself (once, so a stream stopped by hand stays stopped).
    auto_streamed: bool,
    /// The sources of the scene the editor looks at, and until when it keeps asking.
    obs_items: Arc<ac_core::obs::SceneDetail>,
    /// The settings and filters of the source the editor looks at, and until when it asks.
    obs_source: Arc<ac_core::obs::SourceDetail>,
    watch_source: Option<(String, Instant)>,
    /// OBS's picture of the scene the editor shows, and until when it keeps asking.
    shot_slot: Arc<std::sync::Mutex<String>>,
    /// Whose picture, whether what is see-through in it stays so, and until when.
    watch_shot: Option<(String, bool, Instant)>,
    watch_scene: Option<(String, Instant)>,
    watch_tick: u8,
    /// The scene OBS was asked to run beside the one that is on.
    readied: Option<String>,
    /// `:end` is showing the end screen until then (`:end cancel` clears it).
    ending: Option<Timestamp>,
    /// Since when OBS shows the starting scene.
    starting_since: Option<Timestamp>,
    session: Session,
    state: SessionState,
    log: EventLog,
    renderer: Renderer,
    events: broadcast::Sender<Arc<Event>>,
    view: Option<watch::Sender<Arc<View>>>,
    /// The same view, for the desktop app.
    desk: Option<watch::Sender<Option<Arc<View>>>>,
    viewers: Option<u64>,
    most_viewers: u64,
    chapters: Vec<Chapter>,
    description: Option<Description>,
    render_error: Option<String>,
    notice: Option<String>,
    done: bool,
    obs: obs::ObsLink,
    /// Scenes in OBS while connected; `None` while OBS is unreachable.
    obs_scenes: Option<Vec<String>>,
    /// Audio inputs and scene sources as OBS last reported them (empty while down).
    obs_media: Arc<ac_core::obs::Media>,
    /// Live audio peaks, shared with the TUI (not part of the published view).
    obs_levels: ac_core::obs::Levels,
    /// Scene switches sent to OBS whose echo has not arrived yet.
    pending_scenes: VecDeque<String>,
    /// The facecam hides while the pointer is over it (`[obs.facecam]`).
    hover: ac_core::obs::Hover,
    /// The scene and item the facecam was hidden in, to show that very one again.
    facecam_hidden: Option<(String, i64)>,
    /// Where OBS says the facecam shows: scene, item, rect, canvas size; and when asked last.
    facecam_place: Option<FacecamPlace>,
    facecam_asked: Option<Instant>,
    /// What the facecam code last logged, so it logs when that changes.
    facecam_logged: String,
    /// What the on-air scene's display capture shows: scene, `monitor_id`, `monitor` index.
    facecam_screen: Option<(String, Option<String>, Option<usize>)>,
    /// The screens, listed again every few seconds (monitors come and go).
    screens: Option<(Instant, Vec<ac_capture::pointer::Screen>)>,
    recordings: Recordings,
    /// What OBS last said about the recording (`aftercast record`).
    rec_stats: Option<ac_core::obs::RecStats>,
    /// Scene to restore when privacy ends.
    privacy_return: Option<String>,
    /// `None` when `[bot].enabled = false`.
    bot: Option<ac_bot::Bot>,
    overlays: ac_server::Overlays,
    /// Overlay server address, or why it is not listening.
    server: std::result::Result<SocketAddr, String>,
    /// Session state for the local API.
    state_tx: watch::Sender<SessionState>,
    /// Last chat messages for the TUI.
    chat: Arc<VecDeque<ChatMessage>>,
    chat_log: Option<std::io::BufWriter<fs::File>>,
    /// Chat commands typed before this (history sent on connect) are not executed.
    started: Timestamp,
    latency_run: Option<chat::LatencyRun>,
    /// The automatic latency measurement (`stream.auto_latency`), while live.
    latency_auto: Option<latency::Auto>,
    /// Tells the chat reader a latency measurement runs (reopen chat without waiting).
    chat_fast: watch::Sender<bool>,
    /// The broadcast title (as set at start or by `!title`).
    title: String,
    /// The description as last pushed to YouTube.
    pushed_text: Option<String>,
    /// A `!title` waiting for confirmation in the TUI.
    pending_title: Option<String>,
    /// Overlays turned off with `:overlay <name> off`.
    overlays_off: BTreeSet<String>,
    /// Channels that have chatted on this stream (the `welcome` stream greets each one once).
    chatters: BTreeSet<String>,
    /// Channels seen on any stream so far (`<home>/state/chatters.txt`, one id per line), read
    /// when the first chatter arrives; tells a returning viewer from a new one.
    known_chatters: Option<BTreeSet<String>>,
    /// How many times each custom chat command ran on this run (the `tally` stream).
    command_counts: BTreeMap<String, u64>,
    /// Last message sent per stateful overlay.
    overlay_sent: BTreeMap<&'static str, ac_server::OverlayMsg>,
    capture: capture::Capture,
    /// The live captions helper, while `[captions] enabled`.
    captions: Option<captions::Running>,
    /// The session was started from Home (or at once, headless).
    begun: bool,
    /// What starts when the session does: in a rehearse, the broadcast poll and the demo
    /// chat (a real stream's run from the first moment).
    on_air: Vec<Box<dyn FnOnce() + Send>>,
    /// The rehearse's simulated broadcast, reported live when the session starts.
    rehearse_live: Option<ac_youtube::Broadcast>,
    /// Quitting is waiting (until then) for OBS to stop recording.
    quit_by: Option<Instant>,
    /// Where OBS records, once it confirmed the session's media folder.
    record_dir: Option<String>,
    /// The session existed before this run.
    resumed: bool,
    rehearse: bool,
    /// The overlay editor alone: nothing here is a rehearsal to begin.
    samples: bool,
    series: crate::view::SeriesInfo,
    /// The session's series for templates: names and `vars.toml`.
    series_ctx: ac_template::SeriesCtx,
    /// `:series` quit this run: the next one starts in this series.
    restart_series: Option<String>,
    /// Quit before a new session started: its folder is deleted.
    discard: bool,
}

impl Controller {
    /// Runs until quit; returns the folder to delete when a new session was never started.
    async fn run(
        mut self,
        mut commands: mpsc::UnboundedReceiver<Command>,
        mut msgs: mpsc::UnboundedReceiver<Msg>,
    ) -> Option<PathBuf> {
        let mut flush = interval(FLUSH_EVERY);
        let mut pointer = interval(Duration::from_millis(100));
        let mut render_at: Option<Instant> = None;
        let mut refresh_at: Option<Instant> = None;
        while !self.done {
            // Quitting waits for OBS to stop recording, but not forever.
            let quit_due = async {
                match self.quit_by {
                    Some(at) => sleep_until(at).await,
                    None => std::future::pending().await,
                }
            };
            let render_due = async {
                match render_at {
                    Some(at) => sleep_until(at).await,
                    None => std::future::pending().await,
                }
            };
            let refresh_due = async {
                match refresh_at {
                    Some(at) => sleep_until(at).await,
                    None => std::future::pending().await,
                }
            };
            tokio::select! {
                Some(cmd) = commands.recv() => self.command(cmd).await,
                Some(msg) = msgs.recv() => match msg {
                    Msg::Command(cmd, ack) => {
                        self.command(cmd).await;
                        let _ = ack.send(());
                    }
                    Msg::Spent(s) => self.emit("youtube", EventKind::QuotaSpent {
                        method: s.method.to_owned(),
                        units: s.units,
                        remaining: s.remaining,
                    }),
                    Msg::Broadcast(result) => self.on_broadcast(result),
                    Msg::YtStatus(result, note) => self.on_yt_status(result, note),
                    Msg::ReadmeChanged => render_at = Some(Instant::now() + README_DEBOUNCE),
                    Msg::OverlaysChanged => refresh_at = Some(Instant::now() + OVERLAY_DEBOUNCE),
                    Msg::Obs(update) => self.on_obs(update),
                    Msg::Chat(update) => self.on_chat(update),
                    Msg::QuestFile => self.quest_file(),
                    Msg::Barrier(ack) => {
                        self.publish();
                        let _ = ack.send(());
                    }
                    Msg::Key(raw) => {
                        self.on_key(raw);
                        continue; // as with the pointer
                    }
                    Msg::KeysHook(result) => self.keys_hook(result),
                    Msg::ShellPoll => self.shell_poll(),
                    Msg::Caption(c) => self.on_caption(c),
                    Msg::EndDue => self.end_due(),
                    Msg::Notice(text) => self.notice = Some(text),
                    Msg::LatencyTick => self.latency_tick(),
                    Msg::LatencyAuto(r) => self.latency_auto_done(r),
                    Msg::StatsTick if self.obs_scenes.is_some() => {
                        self.obs_request(ac_obs::Request::Stats);
                    }
                    Msg::StatsTick => {}
                },
                () = quit_due => self.done = true,
                () = render_due => {
                    render_at = None;
                    self.render();
                }
                () = refresh_due => {
                    refresh_at = None;
                    self.refresh_overlays();
                    self.notice = Some("overlays reloaded in OBS".into());
                }
                _ = pointer.tick() => {
                    self.pointer_tick();
                    // Ten times a second all day: what it changes shows with the next flush.
                    continue;
                }
                _ = flush.tick() => {
                    self.flush();
                    self.write_keys(false);
                }
                else => break,
            }
            self.publish();
        }
        self.facecam_release();
        self.write_keys(true);
        self.flush();
        self.discard.then(|| self.session.dir.clone())
    }

    /// Appends, applies and broadcasts one event.
    fn emit(&mut self, src: &str, kind: EventKind) {
        let event = Event::new(&self.clock, src, kind);
        if let Err(e) = self.log.append(&event) {
            tracing::error!("writing event: {e}");
        }
        self.state.apply(&event);
        let _ = self.events.send(Arc::new(event));
    }

    /// Emits an event that changes chapters or quest, then re-renders.
    fn emit_render(&mut self, src: &str, kind: EventKind) {
        self.emit(src, kind);
        self.render();
    }

    fn flush(&mut self) {
        if let Err(e) = self.log.flush() {
            tracing::error!("flushing events: {e}");
        }
        if let Some(Err(e)) = self.chat_log.as_mut().map(std::io::Write::flush) {
            tracing::error!("flushing chat.jsonl: {e}");
        }
    }

    async fn finalize(&mut self) {
        if self.config.youtube.push_on_end {
            self.push(PushTrigger::End, true).await;
        }
        self.set_status(Status::Finalized);
        self.emit(
            "core",
            EventKind::SessionEnd {
                reason: Some(EndReason::Finalized),
            },
        );
        self.leave();
    }

    /// `:reload`: re-read config and templates; an invalid config keeps the old one.
    fn reload(&mut self) {
        match Config::load(&self.config_path) {
            Ok(config) => {
                self.series_ctx =
                    ac_template::series_ctx(&self.home, &config, &self.session.meta.series);
                self.renderer = Renderer::for_series(
                    &self.home.path(&config.paths.templates),
                    Some(&self.series_ctx.slug),
                );
                let delay = stream_delay_ms(&self.config);
                let order = self.config.overlay.order() != config.overlay.order();
                self.config = Arc::new(config);
                if order {
                    self.stack_overlays();
                }
                self.notice = Some("config and templates reloaded".into());
                ac_server::apply_theme(&self.overlays, &self.config, &self.home.join("plugins"));
                self.captions_reload();
                let ms = stream_delay_ms(&self.config);
                if ms != delay {
                    self.overlays.set_delay(ms);
                    if let obs::ObsLink::Real(tx) = &self.obs {
                        let _ =
                            tx.send(ac_obs::Request::Delay(obs_delay(&self.home, &self.config)));
                    }
                }
            }
            Err(e) => self.notice = Some(format!("reload failed, keeping old config: {e}")),
        }
        self.render();
    }

    /// A session resumed while YouTube still has the broadcast live only ended on this side
    /// (`:end`, OBS stopping, a finalize): YouTube decides, so it goes back to live.
    fn revive(&mut self, broadcast: &Broadcast) {
        if !self.resumed
            || !self.state.ended
            || broadcast.content != LiveContent::Live
            || broadcast.actual_end.is_some()
        {
            return;
        }
        self.emit(
            "youtube",
            EventKind::StreamStatus {
                status: StreamStatus::Live,
                source: Source::Youtube,
            },
        );
        self.session.meta.status = Status::Live;
        self.save_session();
    }

    /// Moves the lifecycle forward only (created, live, ended, finalized).
    fn set_status(&mut self, status: Status) {
        if self.session.meta.status < status {
            self.session.meta.status = status;
            self.save_session();
        }
    }

    fn save_session(&self) {
        if let Err(e) = self.session.save() {
            tracing::error!("saving session.toml: {e}");
        }
    }

    fn snapshot(&self) -> View {
        View {
            session: self.session.name(),
            readme: self.session.readme(),
            config: self.config.clone(),
            config_path: self.config_path.clone(),
            begun: self.begun,
            fresh: !self.resumed,
            obs: self.obs_media.clone(),
            obs_scene: self.obs_items.clone(),
            obs_source: self.obs_source.clone(),
            samples: self.samples,
            levels: self.obs_levels.clone(),
            meta: self.session.meta.clone(),
            state: self.state.clone(),
            chapters: self.chapters.clone(),
            description: self.description.clone(),
            render_error: self.render_error.clone(),
            quota_remaining: self.yt.quota().remaining(self.clock.now_ts()),
            notice: self.notice.clone(),
            preflight: self.preflight(),
            youtube: self.yt_status.clone(),
            chat: self.chat_pane(),
            pending_title: self.pending_title.clone(),
            latency_running: self.latency_run.is_some(),
            starting_since: self.starting_since,
            ending_at: self.ending,
            latency_s: self.latency(),
            keys: match (&self.capture.hook, self.config.capture.keys) {
                (_, false) => KeysStatus::Off,
                (None, true) => KeysStatus::Starting,
                (Some(Ok(())), true) => KeysStatus::On,
                (Some(Err(_)), true) => KeysStatus::Error,
            },
            keys_per_min: self.keys_per_min(),
            series: self.series.clone(),
            restart_series: self.restart_series.clone(),
            rec: self.rec_stats,
            rec_s: self.recordings.recorded(self.clock.now_ts()),
            rehearse: self.rehearse,
            title: self.title.clone(),
            viewers: self.viewers,
            most_viewers: self.most_viewers,
            overlays_off: self.overlays_off.clone(),
        }
    }

    fn publish(&mut self) {
        let measuring = self.latency_run.is_some();
        self.chat_fast.send_if_modified(|fast| {
            let changed = *fast != measuring;
            *fast = measuring;
            changed
        });
        self.sync_overlays();
        self.state_tx.send_replace(self.state.clone());
        let now = Arc::new(self.snapshot());
        if let Some(desk) = &self.desk {
            desk.send_replace(Some(now.clone()));
        }
        if let Some(view) = &self.view {
            view.send_replace(now);
        }
    }
}

/// Event `src` for an action's origin.
fn by_src(by: ac_core::event::By) -> &'static str {
    use ac_core::event::By;
    match by {
        By::Tui => "tui",
        By::Hotkey => "hotkey",
        By::Palette => "palette",
        By::Mod | By::OwnerChat => "bot",
        By::ObsScene => "obs",
    }
}
