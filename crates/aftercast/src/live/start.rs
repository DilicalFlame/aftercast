//! A session started: what is asked of OBS and YouTube first, the server, and the watchers.

use super::*;

/// What OBS needs to apply `[stream] delay_ms`.
pub(crate) fn obs_delay(home: &Home, config: &Config) -> ac_obs::Delay {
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
pub(super) fn stream_delay_ms(config: &Config) -> u64 {
    config.stream.delay_ms.min(500).into()
}

/// `.render/description.pushed.txt`: the description as last pushed.
pub(super) fn session_render_pushed(session: &Session) -> PathBuf {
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

    let (obs, obs_task, eye) = connect_obs(home, config_path, &config, opts.mock, &msg_tx);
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
            eye,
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
        readied: None,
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
pub(super) async fn remove_draft(dir: &Path) {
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
pub(super) fn connect_obs(
    home: &Home,
    config_path: &Path,
    config: &Config,
    mock: Option<&Path>,
    msgs: &mpsc::UnboundedSender<Msg>,
) -> (
    obs::ObsLink,
    Option<tokio::task::JoinHandle<()>>,
    Option<ac_obs::Eye>,
) {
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
            None,
        );
    }
    obs::launch(home, config_path, &config.obs);
    let (tx, rx) = mpsc::unbounded_channel();
    let password = crate::secret::resolve(&config.obs.password)
        .inspect_err(|e| tracing::warn!("OBS password: {e}"))
        .ok()
        .flatten();
    match ac_obs::Target::parse(&config.obs.url, password) {
        Ok(target) => {
            let msgs = msgs.clone();
            let eye = ac_obs::Eye::new(target.clone());
            obs::keeper::start(home, config_path, None);
            let left = obs::keeper::left(home);
            let task = tokio::spawn(ac_obs::run(target, left, rx, move |u| {
                let _ = msgs.send(Msg::Obs(u));
            }));
            return (obs::ObsLink::Real(tx), Some(task), Some(eye));
        }
        Err(error) => {
            let _ = msgs.send(Msg::Obs(ac_obs::Update::Down {
                error,
                retry_in: Duration::ZERO,
            }));
        }
    }
    (obs::ObsLink::Real(tx), None, None)
}

/// Starts the overlay and local API server on `127.0.0.1:[overlay].port`. A failure
/// (port taken) leaves the session running and shows in the pre-flight checklist.
pub(super) async fn serve(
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
pub(super) fn watch_quest_file(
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
pub(super) fn copy_to_clipboard(text: &str) -> bool {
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
pub(super) fn last_session_video(home: &Home) -> Result<String> {
    let state = State::load(&home.state_file())?;
    let rel = state
        .last_session
        .ok_or_else(|| AppError::Usage("no previous session; pass the stream link".into()))?;
    Some(Session::open(&home.root().join(rel))?.meta.video_id)
        .filter(|id| !id.is_empty())
        .ok_or_else(|| AppError::Usage("the last session is not a stream; pass the link".into()))
}

/// Watches the session folder (not the file, so rename-saves are seen) for README writes.
pub(super) fn watch_readme(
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
