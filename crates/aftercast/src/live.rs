//! Live session: startup, the controller loop, YouTube polling and README watching
//! (specs/01-architecture.md, specs/04-session-and-folders.md "Lifecycle").

mod captions;
mod capture;
mod chat;
mod fake;
mod latency;
mod obs;
pub mod page;

pub(crate) use obs::{has_obs, launch, obs_shown, open_obs, running, show_obs};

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

/// What OBS needs to apply `[stream] delay_ms`.
fn obs_delay(home: &Home, config: &Config) -> ac_obs::Delay {
    let port = config.overlay.port;
    ac_obs::Delay {
        ms: stream_delay_ms(config) as u32,
        overlays: ["127.0.0.1", "localhost"]
            .map(|host| format!("http://{host}:{port}/overlay/"))
            .to_vec(),
        instant_scenes: vec![config.obs.scenes.privacy.clone()],
        ledger: home.join("state/obs-delay.json"),
    }
}

/// `[stream] delay_ms`, at most the 500 ms OBS's Render Delay filter allows.
fn stream_delay_ms(config: &Config) -> u64 {
    config.stream.delay_ms.min(500).into()
}

/// Overlay files are reloaded in OBS this long after the last change (editors write twice).
const OVERLAY_DEBOUNCE: Duration = Duration::from_millis(300);

/// `.render/description.pushed.txt`: the description as last pushed.
fn session_render_pushed(session: &Session) -> PathBuf {
    session.render_dir().join("description.pushed.txt")
}

/// Resolves the broadcast, opens or creates its session and starts the controller.
pub async fn start(home: &Home, config_path: &Path, opts: Options<'_>) -> Result<Handles> {
    let mut config = Config::load(config_path)?;
    // In the app OBS is opened when the streamer says so.
    config.obs.launch &= !opts.serve;
    let config = config;
    let clock = Arc::new(Clock::new());
    let (msg_tx, msg_rx) = mpsc::unbounded_channel();
    let rehearse_dir = home.join("rehearse");
    if opts.rehearse {
        prepare_rehearse(home, &config, &rehearse_dir)?;
    }

    let video_id = match opts.link {
        _ if opts.record => String::new(),
        _ if opts.rehearse => REHEARSE_VIDEO.to_owned(),
        Some(link) => ac_youtube::video_id(link)
            .ok_or_else(|| AppError::Usage(format!("not a YouTube link or video id: {link}")))?,
        None => String::new(), // found below, once the client exists
    };

    let mut yt = if opts.record {
        // Never called: every use of it is off while the session has no video.
        let quota = QuotaGuard::open(
            &home.join("state/quota.json"),
            config.youtube.daily_quota_reserve,
            config.youtube.costs.clone(),
        )?;
        let none = home.join("state/no-youtube");
        Client::mock(&none, &none, quota, clock.clone())
    } else if opts.rehearse {
        // Its own quota file: a rehearse never touches today's real quota.
        let quota = QuotaGuard::open(
            &rehearse_dir.join("quota.json"),
            config.youtube.daily_quota_reserve,
            config.youtube.costs.clone(),
        )?;
        Client::mock(
            &rehearse_dir,
            &rehearse_dir.join("requests"),
            quota,
            clock.clone(),
        )
    } else {
        client(home, &config, opts.mock, clock.clone())?
    };
    let spent_tx = msg_tx.clone();
    yt.on_spent(move |spent| {
        let _ = spent_tx.send(Msg::Spent(spent));
    });

    let broadcast = if opts.record {
        Broadcast {
            video_id: String::new(),
            title: String::new(),
            channel_id: String::new(),
            content: LiveContent::None,
            chat_id: None,
            actual_start: None,
            actual_end: None,
            viewers: None,
        }
    } else {
        let video_id = if video_id.is_empty() {
            find_stream(&yt, home, !opts.serve).await?
        } else {
            video_id.clone()
        };
        let broadcast = yt.video(&video_id).await?;
        if broadcast.content == LiveContent::None && !opts.allow_ended {
            return Err(AppError::Usage(format!(
                "{video_id} is not a live or upcoming broadcast (pass --allow-ended to finalize an ended stream)"
            )));
        }
        let channel = yt.my_channel().await?;
        if channel.id != broadcast.channel_id {
            return Err(AppError::Usage(format!(
                "{video_id} belongs to another channel; signed in as {} ({})",
                channel.title, channel.id
            )));
        }
        broadcast
    };
    // The link's id, the one found, or none for a recording.
    let video_id = broadcast.video_id.clone();

    // A rehearse always starts a new episode of the rehearse series (its demo broadcast has
    // one fixed id).
    let existing = if opts.rehearse || opts.record {
        None
    } else {
        Session::find(home, &config, &video_id)?
    };
    let (session, resumed) = match existing {
        Some(session) => (session, true),
        None => {
            let new = NewSession {
                video_id: video_id.clone(),
                live_chat_id: broadcast.chat_id.clone(),
                title: Some(broadcast.title.clone()).filter(|t| !t.is_empty()),
                series: opts.series.map(str::to_owned),
            };
            // A draft until the session starts: no episode number used, not the last session.
            let session = if opts.rehearse {
                Session::create_rehearse(home, &config, new, clock.now_ts())?
            } else {
                Session::create_draft(home, &config, new, clock.now_ts())?
            };
            let series = ac_template::series_ctx(home, &config, &session.meta.series);
            if let Err(e) =
                ac_template::series::seed_files(home, &config, &session.dir, &session.meta, &series)
            {
                tracing::warn!("seeding the session folder: {e}");
            }
            (session, false)
        }
    };
    yt.quota_mut().set_session(Some(session.name()));

    let (session_state, log) = session.replay()?;
    // Keep event times monotonic across restarts, even if the system clock stepped back.
    if let Some(last) = session_state.log.back() {
        let behind = last.t.secs_since(clock.now_ts());
        if behind > 0.0 {
            clock.advance(Duration::from_secs_f64(behind));
        }
    }
    let recordings = Recordings::load(&session.recordings_file())?;
    let series_ctx = ac_template::series_ctx(home, &config, &session.meta.series);
    let renderer =
        Renderer::for_series(&home.path(&config.paths.templates), Some(&series_ctx.slug));
    let (events_tx, events_rx) = broadcast::channel(4096);
    let (cmd_tx, cmd_rx) = mpsc::unbounded_channel();
    // A rehearsal's chat box feeds the simulated chat.
    let injector = if opts.rehearse {
        yt.chat_injector()
    } else {
        None
    };
    let edit = ac_server::Edit::new(injector, opts.samples);
    // The latest picture OBS gave of a scene, for whoever watches one.
    let shot_slot: Arc<std::sync::Mutex<String>> = Arc::default();
    let yt = Arc::new(yt);
    let begun_flag = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let started = clock.now_ts();

    let watcher = watch_readme(&session.dir, msg_tx.clone())
        .inspect_err(|e| tracing::warn!("README watcher unavailable: {e}"))
        .ok();
    // A rehearse goes "live" only when the session starts: until then its simulated
    // broadcast is upcoming and its demo chat waits. A real stream is watched at once.
    let mut broadcast = broadcast;
    let rehearse_live = opts.rehearse.then(|| broadcast.clone());
    if opts.rehearse {
        broadcast.content = LiveContent::Upcoming;
        broadcast.actual_start = None;
    }
    let mut on_air: Vec<Box<dyn FnOnce() + Send>> = Vec::new();
    if broadcast.actual_end.is_none() && !opts.record {
        let (yt, id, tx) = (yt.clone(), video_id.clone(), msg_tx.clone());
        let content = rehearse_live
            .as_ref()
            .map_or(broadcast.content, |b| b.content);
        on_air.push(Box::new(move || {
            tokio::spawn(poll(yt, id, content, tx));
        }));
    }

    let (obs, obs_task) = connect_obs(&config, opts.mock, &msg_tx);
    // Sent even when 0: it undoes a delay a crashed run left in OBS.
    if let obs::ObsLink::Real(tx) = &obs {
        let _ = tx.send(ac_obs::Request::Delay(obs_delay(home, &config)));
    }
    // The master recording lives with the session: OBS records into its media folder.
    let record_dir = session.dir.join("media");
    if config.obs.record_into_session
        && let obs::ObsLink::Real(tx) = &obs
    {
        match fs::create_dir_all(&record_dir) {
            Ok(()) => {
                let dir = record_dir.to_string_lossy().replace('\\', "/");
                let _ = tx.send(ac_obs::Request::RecordDirectory(dir));
            }
            Err(e) => tracing::warn!("{}: {e}", record_dir.display()),
        }
    }

    let chat_id = session
        .meta
        .live_chat_id
        .clone()
        .or(broadcast.chat_id.clone());
    // True while a latency measurement runs, so chat reopens without waiting.
    let (chat_fast, chat_fast_rx) = watch::channel(false);
    if let Some(chat_id) = chat_id.filter(|_| broadcast.actual_end.is_none()) {
        let (yt, tx) = (yt.clone(), msg_tx.clone());
        let idle_max = std::time::Duration::from_secs(config.youtube.chat_idle_max_s);
        on_air.push(Box::new(move || {
            tokio::spawn(async move {
                yt.run_chat(&chat_id, idle_max, chat_fast_rx, |u| {
                    let _ = tx.send(Msg::Chat(u));
                })
                .await;
            });
        }));
    }
    if opts.rehearse {
        let _ = msg_tx.send(Msg::YtStatus(
            Ok(fake_status(started, "ready", "inactive", None)),
            None,
        ));
    } else if !opts.record {
        on_air.drain(..).for_each(|start| start());
        // The pre-flight shows YouTube's side from the start.
        tokio::spawn(watch_status(
            yt.clone(),
            video_id.clone(),
            begun_flag.clone(),
            msg_tx.clone(),
        ));
    }
    let quest_watcher = watch_quest_file(home, &config, msg_tx.clone());
    let overlay_watcher = opts
        .rehearse
        .then(|| {
            watch_overlays(&home.join("overlays"), msg_tx.clone())
                .inspect_err(|e| tracing::warn!("overlay watcher unavailable: {e}"))
                .ok()
        })
        .flatten();
    let chat_log = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(session.dir.join("chat.jsonl"))
        .map(std::io::BufWriter::new)
        .inspect_err(|e| tracing::error!("chat.jsonl: {e}"))
        .ok();

    let overlays = ac_server::Overlays::delayed(stream_delay_ms(&config));
    ac_server::apply_theme(&overlays, &config, &home.join("plugins"));
    let (state_tx, state_rx) = watch::channel(session_state.clone());
    let (view_tx, view_rx) = watch::channel(None);
    let desk = page::router(
        home,
        page::Desk::new(
            view_rx,
            cmd_tx.clone(),
            clock.clone(),
            shot_slot.clone(),
            session.dir.join("media"),
        ),
    );
    let server = serve(
        home,
        (&config, config_path),
        &overlays,
        state_rx,
        &cmd_tx,
        &clock,
        (edit, desk),
    )
    .await;

    let served = server.clone();
    let bot = config.bot.enabled.then(|| ac_bot::Bot::new(&config.bot));
    let capture = capture::Capture::new(home, &config, &session);
    if config.capture.shell {
        let tx = msg_tx.clone();
        tokio::spawn(async move {
            let mut every = interval(Duration::from_secs(1));
            while tx.send(Msg::ShellPoll).is_ok() {
                every.tick().await;
            }
        });
    }
    if opts.record {
        let tx = msg_tx.clone();
        tokio::spawn(async move {
            let mut every = interval(Duration::from_secs(2));
            while tx.send(Msg::StatsTick).is_ok() {
                every.tick().await;
            }
        });
    } else if !opts.rehearse {
        let tx = msg_tx.clone();
        tokio::spawn(async move {
            let mut every = interval(Duration::from_secs(5));
            while tx.send(Msg::LatencyTick).is_ok() {
                every.tick().await;
            }
        });
    }
    let captions = captions::spawn(home, &config, clock.clone(), msg_tx.clone());
    let pushed_text = fs::read_to_string(session_render_pushed(&session)).ok();
    let series = {
        let state = State::load(&home.state_file()).unwrap_or_default();
        let of = state.series_of(&config, &session.meta.series);
        let mut eps = Session::of_series(home, &config, &state, &of.slug);
        if !eps.iter().any(|s| s.dir == session.dir) {
            eps.push(Session::open(&session.dir)?); // a draft counts too
        }
        let aired_s = eps
            .iter()
            .filter_map(|s| fs::read_to_string(s.dir.join("media/master.json")).ok())
            .filter_map(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
            .filter_map(|m| m["duration_s"].as_f64())
            .sum();
        crate::view::SeriesInfo {
            slug: of.slug.clone(),
            all: state
                .series_list(&config)
                .into_iter()
                .map(|s| crate::view::SeriesChoice {
                    slug: s.slug,
                    name: s.name,
                    short: s.short,
                })
                .collect(),
            name: of.name,
            short: of.short,
            episodes: eps.len(),
            aired_s,
        }
    };
    let mut controller = Controller {
        home: home.clone(),
        config_path: config_path.to_path_buf(),
        config: Arc::new(config),
        clock: clock.clone(),
        yt,
        msg_tx: msg_tx.clone(),
        begun_flag,
        yt_status: None,
        going_live: false,
        // The app's Go live starts the stream too.
        auto_streamed: opts.serve,
        obs_items: Arc::default(),
        obs_source: Arc::default(),
        shot_slot,
        watch_shot: None,
        watch_source: None,
        watch_scene: None,
        watch_tick: 0,
        ending: None,
        starting_since: None,
        session,
        state: session_state,
        log,
        renderer,
        events: events_tx.clone(),
        view: None,
        desk: None,
        viewers: None,
        most_viewers: 0,
        chapters: Vec::new(),
        description: None,
        render_error: None,
        notice: None,
        done: false,
        obs,
        obs_scenes: None,
        obs_media: Arc::default(),
        obs_levels: ac_core::obs::Levels::default(),
        pending_scenes: VecDeque::new(),
        hover: ac_core::obs::Hover::default(),
        facecam_hidden: None,
        facecam_place: None,
        facecam_asked: None,
        facecam_logged: String::new(),
        facecam_screen: None,
        screens: None,
        recordings,
        rec_stats: None,
        privacy_return: None,
        bot,
        overlays,
        server,
        state_tx,
        chat: Arc::default(),
        chat_log,
        started,
        latency_run: None,
        latency_auto: None,
        chat_fast,
        on_air,
        rehearse_live,
        title: broadcast.title.clone(),
        pushed_text,
        pending_title: None,
        overlays_off: BTreeSet::new(),
        chatters: BTreeSet::new(),
        known_chatters: None,
        command_counts: BTreeMap::new(),
        overlay_sent: BTreeMap::new(),
        capture,
        captions,
        begun: false,
        quit_by: None,
        record_dir: None,
        resumed,
        rehearse: opts.rehearse,
        samples: opts.samples,
        series,
        series_ctx,
        restart_series: None,
        discard: false,
    };
    let (ui_tx, ui_rx) = watch::channel(Arc::new(controller.snapshot()));
    controller.view = Some(ui_tx);
    controller.desk = Some(view_tx);

    if !opts.record {
        controller.revive(&broadcast);
        controller.on_broadcast(Ok(broadcast));
    }
    controller.render();
    let begin = opts.begin;
    let handle = tokio::spawn(async move {
        // Dropping a watcher stops it.
        let watchers = (watcher, quest_watcher, overlay_watcher);
        if begin {
            controller.begin().await;
        }
        let discard = controller.run(cmd_rx, msg_rx).await;
        // The OBS link sees its channel close and puts OBS's record folder back.
        if let Some(task) = obs_task {
            let _ = tokio::time::timeout(Duration::from_secs(3), task).await;
        }
        // A draft quit before it started: remove it once every file in it is closed (OBS
        // may need a moment after stopping to let go of its recording).
        drop(watchers);
        if let Some(dir) = discard {
            remove_draft(&dir).await;
        }
    });

    Ok(Handles {
        clock,
        commands: cmd_tx,
        msgs: msg_tx,
        view: ui_rx,
        server: served,
        events: events_rx,
        controller: handle,
    })
}

/// Deletes a draft session folder, retrying while a file in it is still held open.
async fn remove_draft(dir: &Path) {
    for attempt in 0..20 {
        match fs::remove_dir_all(dir) {
            Ok(()) => return,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return,
            Err(e) if attempt == 19 => {
                tracing::warn!("removing the unstarted session {}: {e}", dir.display());
            }
            Err(_) => tokio::time::sleep(Duration::from_millis(250)).await,
        }
    }
}

/// The YouTube client: mock fixtures, or the signed-in profile.
pub(crate) fn client(
    home: &Home,
    config: &Config,
    mock: Option<&Path>,
    clock: Arc<Clock>,
) -> Result<Client> {
    let quota = QuotaGuard::open(
        &home.join("state/quota.json"),
        config.youtube.daily_quota_reserve,
        config.youtube.costs.clone(),
    )?;
    Ok(match mock {
        Some(fixture) => Client::mock(fixture, &home.join("mock/requests"), quota, clock),
        None => {
            let secret = home.path(&config.youtube.client_secret_file);
            Client::rest(
                Auth::load(&secret, &config.youtube.token_profile)?,
                quota,
                clock,
            )
        }
    })
}

/// Starts the OBS service (or, with `--mock`, a fake OBS that has the configured scenes).
/// Starts the OBS service (and returns its task, awaited on exit so OBS gets its record
/// folder back), or with `--mock` a fake OBS.
fn connect_obs(
    config: &Config,
    mock: Option<&Path>,
    msgs: &mpsc::UnboundedSender<Msg>,
) -> (obs::ObsLink, Option<tokio::task::JoinHandle<()>>) {
    if let Some(dir) = mock {
        let fake = Box::new(fake::Fake::new(&config.obs.scenes, dir.to_path_buf()));
        let media = fake.media();
        let _ = msgs.send(Msg::Obs(ac_obs::Update::Connected(ac_obs::Snapshot {
            scene: Some(config.obs.scenes.main.clone()),
            scenes: media.scenes.clone(),
            media,
            ..Default::default()
        })));
        return (
            obs::ObsLink::Fake {
                obs: fake,
                msgs: msgs.clone(),
            },
            None,
        );
    }
    obs::launch(&config.obs);
    let (tx, rx) = mpsc::unbounded_channel();
    let password = crate::secret::resolve(&config.obs.password)
        .inspect_err(|e| tracing::warn!("OBS password: {e}"))
        .ok()
        .flatten();
    match ac_obs::Target::parse(&config.obs.url, password) {
        Ok(target) => {
            let msgs = msgs.clone();
            let task = tokio::spawn(ac_obs::run(target, rx, move |u| {
                let _ = msgs.send(Msg::Obs(u));
            }));
            return (obs::ObsLink::Real(tx), Some(task));
        }
        Err(error) => {
            let _ = msgs.send(Msg::Obs(ac_obs::Update::Down {
                error,
                retry_in: Duration::ZERO,
            }));
        }
    }
    (obs::ObsLink::Real(tx), None)
}

/// Starts the overlay and local API server on `127.0.0.1:[overlay].port`. A failure
/// (port taken) leaves the session running and shows in the pre-flight checklist.
async fn serve(
    home: &Home,
    (config, config_path): (&Config, &Path),
    overlays: &ac_server::Overlays,
    state: watch::Receiver<SessionState>,
    commands: &mpsc::UnboundedSender<Command>,
    clock: &Arc<Clock>,
    (edit, more): (ac_server::Edit, axum::Router),
) -> std::result::Result<SocketAddr, String> {
    let token_file = home.join("state/api-token");
    let token =
        ac_server::token(&token_file).map_err(|e| format!("{}: {e}", token_file.display()))?;
    let shared = ac_server::Shared {
        overlays: overlays.clone(),
        state,
        commands: commands.clone(),
        clock: clock.clone(),
        token,
        dir: home.join("overlays"),
        plugins: home.join("plugins"),
        config: config_path.to_path_buf(),
        edit,
        more,
    };
    let port = config.overlay.port;
    let (addr, server) = ac_server::bind(port, shared)
        .await
        .map_err(|e| format!("127.0.0.1:{port}: {e}"))?;
    tokio::spawn(async move {
        if let Err(e) = server.await {
            tracing::error!("overlay server: {e}");
        }
    });
    Ok(addr)
}

/// Watches `[external].current_quest_file` (its folder, so replace-saves are seen) and
/// reads it once now.
fn watch_quest_file(
    home: &Home,
    config: &Config,
    tx: mpsc::UnboundedSender<Msg>,
) -> Option<notify::RecommendedWatcher> {
    let rel = &config.external.current_quest_file;
    if rel.as_os_str().is_empty() {
        return None;
    }
    let path = home.path(rel);
    let name = path.file_name()?.to_owned();
    let _ = tx.send(Msg::QuestFile);
    let mut watcher = notify::recommended_watcher(move |res: notify::Result<notify::Event>| {
        let Ok(event) = res else { return };
        let ours = event.paths.iter().any(|p| p.file_name() == Some(&name));
        if ours && (event.kind.is_modify() || event.kind.is_create()) {
            let _ = tx.send(Msg::QuestFile);
        }
    })
    .inspect_err(|e| tracing::warn!("quest file watcher: {e}"))
    .ok()?;
    let dir = path.parent()?;
    watcher
        .watch(dir, RecursiveMode::NonRecursive)
        .inspect_err(|e| tracing::warn!("watching {}: {e}", dir.display()))
        .ok()?;
    Some(watcher)
}

/// Puts `text` on the system clipboard with the platform's own tool; false if there is none.
fn copy_to_clipboard(text: &str) -> bool {
    use std::io::Write;
    use std::process::{Command, Stdio};
    let tools: &[(&str, &[&str])] = if cfg!(windows) {
        &[("clip", &[])]
    } else if cfg!(target_os = "macos") {
        &[("pbcopy", &[])]
    } else {
        &[("wl-copy", &[]), ("xclip", &["-selection", "clipboard"])]
    };
    tools.iter().any(|(tool, args)| {
        let Ok(mut child) = Command::new(tool).args(*args).stdin(Stdio::piped()).spawn() else {
            return false;
        };
        let wrote = child
            .stdin
            .take()
            .is_some_and(|mut stdin| stdin.write_all(text.as_bytes()).is_ok());
        wrote && child.wait().is_ok_and(|s| s.success())
    })
}

/// No link given: resume the last session.
fn last_session_video(home: &Home) -> Result<String> {
    let state = State::load(&home.state_file())?;
    let rel = state
        .last_session
        .ok_or_else(|| AppError::Usage("no previous session; pass the stream link".into()))?;
    Some(Session::open(&home.root().join(rel))?.meta.video_id)
        .filter(|id| !id.is_empty())
        .ok_or_else(|| AppError::Usage("the last session is not a stream; pass the link".into()))
}

/// Watches the session folder (not the file, so rename-saves are seen) for README writes.
fn watch_readme(
    dir: &Path,
    tx: mpsc::UnboundedSender<Msg>,
) -> notify::Result<notify::RecommendedWatcher> {
    let mut watcher = notify::recommended_watcher(move |res: notify::Result<notify::Event>| {
        let Ok(event) = res else { return };
        let is_write = event.kind.is_modify() || event.kind.is_create();
        let is_readme = event
            .paths
            .iter()
            .any(|p| p.file_name().is_some_and(|n| n == README_NAME));
        if is_write && is_readme {
            let _ = tx.send(Msg::ReadmeChanged);
        }
    })?;
    watcher.watch(dir, RecursiveMode::NonRecursive)?;
    Ok(watcher)
}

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
    /// A recording (`aftercast record`): no video on YouTube.
    fn local(&self) -> bool {
        self.session.meta.video_id.is_empty()
    }

    fn recording(&self) -> bool {
        matches!(
            self.state.obs_record,
            Some(OutputState::Started | OutputState::Resumed | OutputState::Paused)
        )
    }

    /// The labels of the checks that keep the session from starting.
    fn blockers(&self) -> Vec<String> {
        self.preflight()
            .into_iter()
            .filter(|c| c.state == CheckState::Fail && c.label != "OBS streaming")
            // A recording is made without the overlays too (their port may be taken).
            .filter(|c| !(self.local() && c.label == "Overlay server listening"))
            .map(|c| c.label)
            .collect()
    }

    /// Start on a recording's Home: the session and the OBS recording together.
    async fn start_recording(&mut self) {
        if self.begun {
            return;
        }
        let blockers = self.blockers();
        if !blockers.is_empty() {
            self.notice = Some(format!("not ready to record: {}", blockers.join(", ")));
            return;
        }
        self.begin().await;
        if !self.recording() {
            self.record(ac_core::command::OutputAction::Start);
        }
    }

    /// Marks the last take as bad: from the last mark, chapter or retake (or the
    /// recording's start) with `since_mark`, else the last `[record] retake_s` seconds.
    /// Never from before the file being recorded began.
    fn retake(&mut self, since_mark: bool, to: Timestamp, by: ac_core::event::By) {
        let Some(start) = self.recordings.open().map(|r| r.start) else {
            self.notice = Some("not recording: nothing to retake".into());
            return;
        };
        let s = &self.state;
        let from = if since_mark {
            s.checkpoints
                .iter()
                .map(|c| c.pressed_at)
                .chain(s.marks.iter().map(|m| m.0))
                .chain(s.retakes.iter().map(|r| r.1))
                .filter(|t| *t < to)
                .max()
                .unwrap_or(start)
        } else {
            to.add_secs(-f64::from(self.config.record.retake_s))
        }
        .max(start);
        let secs = to.secs_since(from);
        if secs < 0.5 {
            self.notice = Some("nothing recorded since the last mark".into());
            return;
        }
        self.emit(by_src(by), EventKind::Retake { from, to, by });
        self.notice = Some(format!("retake: the last {secs:.0} s are cut in the edit"));
    }

    /// Ends the run. A recording is stopped first and waited for: nothing else would end it.
    fn leave(&mut self) {
        if self.config.obs.privacy_cut {
            self.obs_request(ac_obs::Request::PrivacyCut { on: false }); // your transition back
        }
        if self.local() {
            self.set_status(Status::Ended);
            if self.recording() {
                self.obs_request(ac_obs::Request::Record(
                    ac_core::command::OutputAction::Stop,
                ));
                self.quit_by = Some(Instant::now() + Duration::from_secs(8));
                self.notice = Some("stopping OBS, then quitting".into());
                return;
            }
        }
        self.done = true;
    }

    /// Starts the session prepared on Home: the episode number is used up and it becomes
    /// the last session, `session.start` is logged, key capture starts, the bot answers and
    /// the description is pushed if `push_on_start`.
    async fn begin(&mut self) {
        if self.begun {
            return;
        }
        self.begun = true;
        self.begun_flag
            .store(true, std::sync::atomic::Ordering::Relaxed);
        // A rehearse goes live now: its broadcast starts and its demo chat plays.
        for start in self.on_air.drain(..) {
            start();
        }
        if let Some(mut live) = self.rehearse_live.take() {
            live.actual_start = Some(self.clock.now_ts());
            self.on_broadcast(Ok(live));
        }
        if !self.rehearse
            && let Err(e) = self.session.commit(&self.home, &self.config)
        {
            tracing::error!("saving state.toml: {e}");
        }
        if !self.rehearse && !self.resumed && !self.local() {
            self.apply_title_format().await;
        }
        self.emit(
            "core",
            EventKind::SessionStart {
                episode: self.session.meta.episode,
                video_id: self.session.meta.video_id.clone(),
                resumed: self.resumed,
            },
        );
        self.capture_start();
        if self.config.youtube.push_on_start {
            self.push(PushTrigger::Start, false).await;
        }
        self.notice = Some(format!(
            "session {} started",
            if self.resumed {
                "resumed and"
            } else {
                "created and"
            }
        ));
    }

    /// Go Live: the session, the OBS recording and the OBS stream start together, then the
    /// broadcast is taken live as soon as YouTube receives the video. Anything not ready
    /// stops it before anything starts.
    async fn go_live(&mut self) {
        if self.begun || self.going_live {
            return;
        }
        let blockers = self.blockers();
        if !blockers.is_empty() {
            self.notice = Some(format!("not ready to go live: {}", blockers.join(", ")));
            return;
        }
        self.begin().await;
        // Viewers arrive on the starting screen; Enter in the TUI moves on to the main scene.
        let starting = self.config.obs.scenes.starting.clone();
        if self.config.stream.starting_screen
            && self
                .obs_scenes
                .as_ref()
                .is_some_and(|s| s.contains(&starting))
        {
            self.switch_scene(starting);
        }
        let recording = matches!(
            self.state.obs_record,
            Some(OutputState::Started | OutputState::Resumed | OutputState::Paused)
        );
        if !recording {
            self.record(ac_core::command::OutputAction::Start);
        }
        self.going_live = true;
        if self.rehearse {
            // Rehearse is all pretend on YouTube: OBS records, nothing is streamed.
            tokio::spawn(fake_take_live(self.clock.now_ts(), self.msg_tx.clone()));
            self.notice = Some("rehearse: recording starts, YouTube goes live (pretend)".into());
            return;
        }
        if self.state.obs_stream != Some(OutputState::Started) {
            self.stream(true);
        }
        let (yt, id, tx) = (
            self.yt.clone(),
            self.session.meta.video_id.clone(),
            self.msg_tx.clone(),
        );
        tokio::spawn(take_live(yt, id, tx));
        self.notice = Some("going live: recording and streaming start, then YouTube".into());
    }

    fn on_yt_status(
        &mut self,
        result: Result<ac_youtube::LiveStatus, String>,
        note: Option<String>,
    ) {
        // A failed read keeps the last known status.
        if let Ok(status) = result {
            if self.going_live && status.life_cycle == "live" {
                self.going_live = false;
                self.notice = Some("you are live".into());
            }
            self.yt_status = Some(status);
        }
        if let Some(note) = note {
            self.notice = Some(note);
        }
        self.auto_stream();
    }

    /// Until the session begins, OBS streams as soon as it is connected (once per run): YouTube
    /// receives the video before Go Live, which only has to take the broadcast live. Going
    /// live is then the one step left.
    fn auto_stream(&mut self) {
        if !self.config.obs.auto_stream
            || self.auto_streamed
            || self.begun
            || self.local()
            || self.obs_scenes.is_none()
        {
            return;
        }
        self.auto_streamed = true;
        if self.state.obs_stream != Some(OutputState::Started) {
            self.stream(true);
            self.notice = Some("OBS streaming started; Go Live takes the broadcast live".into());
        }
    }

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

    /// `:series`: a session's series fixes its folder, so before the session starts the
    /// draft is dropped (as on quit) and the run starts over in the other series.
    async fn switch_series(&mut self, name: &str) {
        let state = State::load(&self.home.state_file()).unwrap_or_default();
        let list = state.series_list(&self.config);
        if name.trim().is_empty() {
            let current = state
                .series_of(&self.config, &self.session.meta.series)
                .slug;
            let names: Vec<String> = list
                .iter()
                .map(|s| {
                    if s.slug == current {
                        format!("{} (here)", s.slug)
                    } else {
                        s.slug.clone()
                    }
                })
                .collect();
            self.notice = Some(format!("series: {}", names.join(", ")));
            return;
        }
        if self.begun || self.resumed || self.rehearse {
            self.notice =
                Some("the series can only be changed on Home, before a new session starts".into());
            return;
        }
        match state.series_find(&self.config, name) {
            Some(s) => {
                self.notice = Some(format!("restarting in {}...", s.name));
                self.restart_series = Some(s.slug);
                Box::pin(self.command(Command::Quit)).await;
            }
            None => self.notice = Some(format!("no series {name:?}; :series lists them")),
        }
    }

    /// `channel.title_mode = "format"`: sets the broadcast title from `title_format` when a new
    /// session starts (one `videos.update`).
    async fn apply_title_format(&mut self) {
        if self.config.channel.title_mode != ac_core::config::TitleMode::Format {
            return;
        }
        let (ctx, _) = ac_template::context(&ContextInput {
            config: &self.config,
            meta: &self.session.meta,
            state: &self.state,
            now: self.clock.now_ts(),
            series: Some(&self.series_ctx),
        });
        let title = match self.renderer.render_str(
            "channel.title_format",
            &self.config.channel.title_format,
            &ctx,
        ) {
            Ok(t) => t
                .trim()
                .replace('\n', " ")
                .chars()
                .take(100)
                .collect::<String>(),
            Err(e) => {
                self.notice = Some(format!("title_format: {e}"));
                return;
            }
        };
        if title.is_empty() || title == self.title {
            return;
        }
        let id = self.session.meta.video_id.clone();
        match self.yt.update_title(&id, &title).await {
            Ok(()) => {
                self.title = title.clone();
                self.emit("youtube", EventKind::TitlePushed { title });
            }
            Err(e) => self.notice = Some(format!("title not set: {e}")),
        }
    }

    /// `:find`: the best matches by words in the sessions before this one, as a notice.
    fn find_earlier(&mut self, query: &str) {
        let hits = crate::search::search(
            &self.home,
            &self.config,
            &crate::search::Search {
                query: query.to_owned(),
                series: None,
                since: None,
                until: None,
                kinds: Vec::new(),
                mode: crate::search::Mode::Words,
                limit: 30,
                ..Default::default()
            },
        );
        self.notice = Some(match hits {
            Err(e) => format!("find: {e}"),
            Ok(r) => {
                let here = self.session.name();
                let hits: Vec<String> = r
                    .passages
                    .iter()
                    .filter(|p| p.session != here)
                    .take(3)
                    .map(|p| {
                        format!(
                            "{} {} {} {}",
                            p.kind,
                            p.session.get(5..).unwrap_or(&p.session),
                            ac_core::time::hms(p.start),
                            crate::search::one_line(&p.text, 40)
                        )
                    })
                    .collect();
                if hits.is_empty() {
                    format!("find: nothing about {query:?} in earlier sessions")
                } else {
                    format!("find: {}", hits.join(" | "))
                }
            }
        });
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

    /// Renders README.md into `.render/`; keeps the last good render on errors.
    fn render(&mut self) -> Option<Description> {
        let (ctx, chapters) = ac_template::context(&ContextInput {
            config: &self.config,
            meta: &self.session.meta,
            state: &self.state,
            now: self.clock.now_ts(),
            series: Some(&self.series_ctx),
        });
        let published = if ac_template::chapters::block(&chapters).is_empty() {
            0
        } else {
            chapters.len()
        };
        self.chapters = chapters;
        let result = fs::read_to_string(self.session.readme())
            .map_err(|e| RenderError::Template {
                name: README_NAME.into(),
                line: 1,
                col: 1,
                message: e.to_string(),
            })
            .and_then(|src| self.renderer.render(&src, &ctx, &self.config.readme));
        match result {
            Ok(desc) => {
                let dir = self.session.render_dir();
                let written = fs::create_dir_all(&dir)
                    .and_then(|()| fs::write(dir.join("README.rendered.md"), &desc.markdown))
                    .and_then(|()| fs::write(dir.join("description.txt"), &desc.text));
                if let Err(e) = written {
                    tracing::error!("writing render output: {e}");
                }
                self.emit(
                    "core",
                    EventKind::DescRendered {
                        chars: desc.chars(),
                        chapters: published,
                        ok: true,
                        error: None,
                    },
                );
                self.render_error = None;
                self.description = Some(desc.clone());
                Some(desc)
            }
            Err(e) => {
                self.emit(
                    "core",
                    EventKind::DescRendered {
                        chars: 0,
                        chapters: published,
                        ok: false,
                        error: Some(e.to_string()),
                    },
                );
                self.render_error = Some(e.to_string());
                None
            }
        }
    }

    /// Renders and pushes the description unless it equals the last pushed one.
    async fn push(&mut self, trigger: PushTrigger, critical: bool) {
        if self.local() {
            self.render();
            self.notice = Some("a recording: there is no YouTube description to push".into());
            return;
        }
        let Some(desc) = self.render() else {
            let error = self.render_error.clone();
            self.notice = Some(format!(
                "not pushed: {}",
                error.as_deref().unwrap_or("render failed")
            ));
            self.emit("youtube", EventKind::DescPushFailed { error, trigger });
            return;
        };
        let pushed_path = self.session.render_dir().join("description.pushed.txt");
        if fs::read_to_string(&pushed_path).is_ok_and(|pushed| pushed == desc.text) {
            tracing::info!("description unchanged; not pushed");
            self.notice = Some("description unchanged; not pushed".into());
            return;
        }
        let video_id = self.session.meta.video_id.clone();
        match self
            .yt
            .update_description(&video_id, &desc.text, critical)
            .await
        {
            Ok(()) => {
                if let Err(e) = fs::write(&pushed_path, &desc.text) {
                    tracing::error!("{}: {e}", pushed_path.display());
                }
                self.pushed_text = Some(desc.text.clone());
                self.notice = Some(format!("description pushed ({} chars)", desc.chars()));
                self.emit(
                    "youtube",
                    EventKind::DescPushed {
                        chars: desc.chars(),
                        trigger,
                    },
                );
            }
            Err(e) => {
                self.notice = Some(format!("push failed: {e}"));
                self.emit(
                    "youtube",
                    EventKind::DescPushFailed {
                        error: Some(e.to_string()),
                        trigger,
                    },
                );
            }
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
