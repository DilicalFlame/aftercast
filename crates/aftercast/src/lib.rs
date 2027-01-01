mod agent;
mod assets_cmd;
mod board_cmd;
pub mod browse;
mod cli;
mod doctor;
mod edit_cmd;
pub mod editor;
pub mod error;
mod favorites;
mod fetch;
pub mod links;
mod live;
mod motion_cmd;
mod move_home;
mod plugin_cmd;
mod plugin_pkg;
mod project_cmd;
mod scenes;
mod screen;
mod script;
mod search;
mod secret;
mod semantic;
mod series_cmd;
mod sessions_view;
pub mod settings;
mod setup;
mod shape_cmd;
mod skills_cmd;
mod template_cmd;
mod video_cmd;
pub mod view;

use std::path::PathBuf;
use std::process::ExitCode;

use ac_core::config::Config;
use ac_core::home::InitAction;
use ac_core::time::Clock;
use ac_core::{Home, exit};
use ac_youtube::Client;
use ac_youtube::auth::{self, Auth};
use ac_youtube::quota::QuotaGuard;
use clap::Parser;

use cli::{AuthAction, Cli, Command, OverlayAction, PluginAction, ProjectAction};
use error::Result;
pub use screen::Screen;

/// The `aftercast` program: parses the command line and runs it. `aftercast-tui` is the same
/// with the terminal app in it.
pub fn cli_main(tui: Option<Screen>) -> ExitCode {
    if let Some(tui) = tui {
        screen::set(tui);
    }
    // On a thread with room: Windows gives the main thread 1 MiB, and parsing this many
    // commands takes more than that in a debug build.
    let code = std::thread::Builder::new()
        .stack_size(16 << 20)
        .spawn(|| {
            let cli = Cli::parse();
            run(cli).unwrap_or_else(|e| {
                eprintln!("error: {e}");
                e.exit_code()
            })
        })
        .expect("a thread to run on")
        .join()
        .unwrap_or(ac_core::exit::GENERIC);
    ExitCode::from(code)
}

fn run(cli: Cli) -> Result<u8> {
    skills_cmd::refresh(); // installed skills follow the program
    let home = Home::resolve(cli.home.clone())?;
    if let Some(code) = screen::hand_over(&home, &cli)? {
        return Ok(code);
    }
    let tui = matches!(
        cli.command,
        None | Some(Command::Rehearse | Command::Record)
    ) && !cli.no_tui;
    // Moving the home logs nowhere: an open log file inside it would block the rename.
    if !matches!(cli.command, Some(Command::MoveHome { .. })) {
        ac_core::logging::init(&home.logs_dir(), cli.verbose, !tui);
    }
    // AFTERCAST_CONFIG: how the editor hands its --config to the commands a model runs in it.
    let config_path = cli
        .config
        .clone()
        .or_else(|| std::env::var_os("AFTERCAST_CONFIG").map(PathBuf::from))
        .unwrap_or_else(|| home.config_file());
    match cli.command {
        Some(Command::Init) => init(&home),
        Some(Command::MoveHome { to }) => move_home::run(&home, &to),
        Some(Command::Doctor) => Ok(doctor::run(&home, cli.config)),
        Some(Command::Setup) => setup::run(&home, &config_path),
        Some(Command::Auth { action }) => runtime()?.block_on(auth(&home, &config_path, action)),
        Some(Command::ShellHook { shell }) => shell_hook(&home, &config_path, shell),
        Some(Command::Post {
            session,
            from,
            only,
            force,
            language,
        }) => post(
            &home,
            &config_path,
            session.as_deref(),
            from,
            only,
            force,
            language,
        ),
        Some(Command::Render {
            session,
            ids,
            dry_run,
            force,
            keys,
            captions,
        }) => {
            use ac_core::config::{Captions, KeysOverlay};
            let config = Config::load(&config_path)?;
            // What the timeline plays, for a recording with its own picture.
            let media = session_dir(&home, &config, session.as_deref())
                .ok()
                .and_then(|d| Some(board_cmd::media(&home, &d, &ac_render::seq::load(&d).ok()?)))
                .unwrap_or_default();
            let opts = ac_render::Options {
                media,
                slices: None,
                ids,
                dry_run,
                force,
                keys: keys.map_or(config.render.keys_overlay, |k| match k {
                    cli::KeysMode::Burn => KeysOverlay::Burn,
                    cli::KeysMode::Alpha => KeysOverlay::Alpha,
                    cli::KeysMode::None => KeysOverlay::None,
                }),
                captions: captions.map_or(config.render.captions, |c| match c {
                    cli::CaptionsMode::Burn => Captions::Burn,
                    cli::CaptionsMode::Srt => Captions::Srt,
                    cli::CaptionsMode::None => Captions::None,
                }),
            };
            render(&home, config, session.as_deref(), opts)
        }
        Some(Command::Template { action }) => template_cmd::run(&home, &config_path, action),
        Some(Command::Words {
            session,
            below,
            json,
        }) => edit_cmd::words(&home, &config_path, session.as_deref(), below, json),
        Some(Command::Board { session, action }) => {
            board_cmd::run(&home, &config_path, session.as_deref(), action)
        }
        Some(Command::Shape { session, action }) => {
            shape_cmd::run(&home, &config_path, session.as_deref(), action)
        }
        Some(Command::Favorite { session, action }) => {
            shape_cmd::favorite(&home, &config_path, session.as_deref(), action)
        }
        Some(Command::Video { session, action }) => {
            video_cmd::run(&home, &config_path, session.as_deref(), action)
        }
        Some(Command::Chapter { session, action }) => {
            editor::chapter_cmd(&home, &config_path, session.as_deref(), action)
        }
        Some(Command::Edit { session, action }) => {
            edit_cmd::run(&home, &config_path, session.as_deref(), action)
        }
        Some(Command::Editor { session }) => {
            let place = match session.as_deref() {
                Some(s) => {
                    let dir = session_dir(&home, &ac_core::Config::load(&config_path)?, Some(s))?;
                    editor_place(&dir)
                }
                None => "home".into(),
            };
            println!(
                "{}",
                links::open(&home, &place).map_err(error::AppError::Usage)?
            );
            Ok(exit::OK)
        }
        Some(Command::Open { place, list }) => {
            if list {
                for (place, what) in links::PLACES {
                    println!("{place:<28} {what}");
                }
                return Ok(exit::OK);
            }
            let url = links::open(&home, place.as_deref().unwrap_or("home"))
                .map_err(error::AppError::Usage)?;
            println!("{url}");
            Ok(exit::OK)
        }
        Some(Command::Browse { query }) => search::browse(&home, &config_path, &query.join(" ")),
        Some(Command::Series { action }) => series_cmd::series(&home, &config_path, action),
        Some(Command::Project { action }) => match action {
            ProjectAction::New {
                files,
                title,
                series,
                language,
                whisper_model,
            } => project_cmd::new_cmd(
                &home,
                &config_path,
                series.as_deref(),
                project_cmd::Meta {
                    title,
                    language,
                    whisper_model,
                },
                &files,
            ),
            ProjectAction::Drop { file, project } => {
                let config = Config::load(&config_path)?;
                let dir = session_dir(&home, &config, project.as_deref())?;
                let session = ac_core::session::Session::open(&dir)?;
                project_cmd::drop_file(&session, &file)?;
                println!(
                    "taken out: join the rest again with `aftercast post {} --only ingest --force`",
                    session.name()
                );
                Ok(exit::OK)
            }
            ProjectAction::Add { files, project } => {
                let config = Config::load(&config_path)?;
                let dir = session_dir(&home, &config, project.as_deref())?;
                let session = ac_core::session::Session::open(&dir)?;
                project_cmd::add(&session, &files)?;
                println!("{} file(s) added to {}", files.len(), session.name());
                Ok(exit::OK)
            }
        },
        Some(Command::Mv { session, series }) => {
            let config = Config::load(&config_path)?;
            let dir = session_dir(&home, &config, Some(&session))?;
            series_cmd::mv(&home, &config_path, dir, &series)
        }
        Some(Command::Rm { session, yes }) => {
            let config = Config::load(&config_path)?;
            let dir = session_dir(&home, &config, Some(&session))?;
            series_cmd::rm(&home, &config_path, dir, yes)
        }
        Some(Command::Find {
            query,
            series,
            since,
            until,
            kind,
            mode,
            limit,
            json,
        }) => series_cmd::find(
            &home,
            &config_path,
            series_cmd::FindOptions {
                query,
                series,
                since,
                until,
                kinds: kind,
                mode,
                limit,
                json,
            },
        ),
        Some(Command::Sessions {
            series,
            since,
            until,
            status,
            all,
            json,
        }) => sessions(
            &home,
            &config_path,
            sessions_view::Filter {
                series,
                since,
                until,
                status,
                rehearse: all,
            },
            json,
        ),
        Some(Command::Desc { session, push }) => {
            runtime()?.block_on(desc(&home, &config_path, session.as_deref(), push))
        }
        Some(Command::Mcp) => {
            let server = ac_mcp::Server::new(home.clone(), config_path.clone());
            server.serve(std::io::stdin().lock(), std::io::stdout().lock())?;
            Ok(exit::OK)
        }
        Some(Command::Library { action }) => library(&home, &config_path, action),
        Some(Command::Assets { action }) => assets_cmd::run(&home, &config_path, action),
        Some(Command::Motion { action }) => motion_cmd::run(&home, &config_path, action),
        Some(Command::Skills { action }) => skills_cmd::run(action),
        Some(Command::Scene { action }) => scenes::run(&home, &config_path, action),
        Some(Command::Overlay {
            action: OverlayAction::Edit,
        }) => {
            if cli.serve {
                return runtime()?.block_on(overlay_editor(&home, &config_path, &cli));
            }
            println!(
                "{}",
                links::open(&home, "overlays").map_err(error::AppError::Usage)?
            );
            Ok(exit::OK)
        }
        Some(Command::Overlay {
            action:
                OverlayAction::New {
                    id,
                    template,
                    dir,
                    name,
                },
        }) => plugin_cmd::overlay_new(&id, template, dir, name),
        Some(Command::Plugin { action }) => match action {
            PluginAction::Add {
                source,
                yes,
                link,
                require_signed,
            } => plugin_cmd::plugin_add(&home, &config_path, &source, yes, link, require_signed),
            PluginAction::Search { query } => {
                plugin_cmd::plugin_search(&config_path, query.as_deref())
            }
            PluginAction::Keygen { name } => plugin_cmd::plugin_keygen(&home, &name),
            PluginAction::Pack { dir, sign, out } => {
                plugin_cmd::plugin_pack(&home, &dir, out, sign.as_deref())
            }
            PluginAction::List => plugin_cmd::plugin_list(&home),
            PluginAction::Remove { id, yes } => {
                plugin_cmd::plugin_remove(&home, &config_path, &id, yes)
            }
            PluginAction::Check { path } => plugin_cmd::plugin_check(&path),
        },
        Some(Command::Rehearse) => {
            runtime()?.block_on(live_session(&home, &config_path, &cli, true))
        }
        Some(Command::Record) => {
            runtime()?.block_on(live_session(&home, &config_path, &cli, false))
        }
        None if start_menu_wanted(&cli) => start_menu(&home, &config_path, cli),
        None => runtime()?.block_on(live_session(&home, &config_path, &cli, false)),
    }
}

/// Plain `aftercast` in a terminal: no link, series, script or fixtures given.
fn start_menu_wanted(cli: &Cli) -> bool {
    use std::io::IsTerminal;
    cli.link.is_none()
        && cli.series.is_none()
        && cli.mock.is_none()
        && !cli.no_tui
        && std::io::stdin().is_terminal()
        && std::io::stdout().is_terminal()
}

/// Asks: a livestream, a recording or a project, then in which series (the one used last is
/// selected; typing searches). A livestream or recording then starts as with `--series`; a
/// project asks its title and files.
fn start_menu(home: &Home, config_path: &std::path::Path, mut cli: Cli) -> Result<u8> {
    let what = [
        ("Start a livestream", "go live on YouTube with the TUI"),
        ("Start a recording", "record with OBS, nothing is streamed"),
        (
            "Create a project",
            "a video or audio episode from your own files",
        ),
    ]
    .map(|(a, b)| (a.to_owned(), b.to_owned()));
    let pick = screen::need()?.pick;
    let Some(choice) = pick("Start", &what)? else {
        return Ok(exit::OK);
    };
    let config = Config::load(config_path)?;
    let (slugs, items) = project_cmd::series_choices(home, &config)?;
    let Some(i) = pick("Series", &items)? else {
        return Ok(exit::OK);
    };
    let series = slugs[i].clone();
    if choice < 2 {
        cli.series = Some(series);
        cli.command = (choice == 1).then_some(Command::Record);
        return runtime()?.block_on(live_session(home, config_path, &cli, false));
    }
    match project_cmd::ask(home, config_path, &series)? {
        Some(dir) => post(
            home,
            config_path,
            Some(&dir.to_string_lossy()),
            None,
            None,
            false,
            None,
        ),
        None => Ok(exit::OK),
    }
}

/// Every session, newest first, with its series, status, length and how far the after-stream
/// steps got (the browser's Sessions tab shows the same).
fn sessions(
    home: &Home,
    config_path: &std::path::Path,
    f: sessions_view::Filter,
    json: bool,
) -> Result<u8> {
    let config = Config::load(config_path)?;
    let rows = sessions_view::list(home, &config, &f)?;
    if json {
        let v: Vec<_> = rows
            .iter()
            .map(|s| {
                serde_json::json!({
                    "name": s.name, "episode": s.episode, "series": s.series,
                    "rehearse": s.rehearse, "status": s.status, "date": s.date,
                    "title": s.title, "video_id": s.video_id, "duration_s": s.duration_s,
                    "processed": s.processed, "has_suggestions": s.has_suggestions,
                    "rendered": s.rendered, "stages_done": s.stages_done,
                    "stage_failed": s.stage_failed, "path": s.dir,
                })
            })
            .collect();
        println!("{}", serde_json::to_string_pretty(&v).unwrap_or_default());
        return Ok(exit::OK);
    }
    if rows.is_empty() {
        println!("no sessions yet");
    }
    for s in &rows {
        println!(
            "{}  {:<34} {:<14} {:<9} {:>8}  {:<18} {}",
            s.date,
            s.name,
            s.series,
            s.status,
            s.length(),
            s.steps(),
            s.title
        );
    }
    Ok(exit::OK)
}

/// Renders a session's description from its README and events (as the live session does)
/// and prints it. `--push` uploads it unless it equals what was pushed last.
async fn desc(
    home: &Home,
    config_path: &std::path::Path,
    session: Option<&str>,
    push: bool,
) -> Result<u8> {
    use ac_core::session::Session;
    use error::AppError;
    let config = Config::load(config_path)?;
    let session = Session::open(&session_dir(home, &config, session)?)?;
    let events = ac_core::event::read_events(&session.events_file())?;
    let state = ac_core::session_state::SessionState::from_events(&events);
    let clock = std::sync::Arc::new(Clock::new());
    let series = ac_template::series_ctx(home, &config, &session.meta.series);
    let (ctx, _) = ac_template::context(&ac_template::ContextInput {
        config: &config,
        meta: &session.meta,
        state: &state,
        now: clock.now_ts(),
        series: Some(&series),
    });
    let readme = std::fs::read_to_string(session.readme())?;
    let desc =
        ac_template::Renderer::for_series(&home.path(&config.paths.templates), Some(&series.slug))
            .render(&readme, &ctx, &config.readme)
            .map_err(|e| AppError::Usage(e.to_string()))?;
    if !push {
        println!("{}", desc.text);
        eprintln!("{} chars (not pushed; --push uploads it)", desc.chars());
        return Ok(exit::OK);
    }
    let pushed = session.render_dir().join("description.pushed.txt");
    if std::fs::read_to_string(&pushed).is_ok_and(|p| p == desc.text) {
        println!("description unchanged; not pushed");
        return Ok(exit::OK);
    }
    let yt = live::client(home, &config, None, clock)?;
    yt.update_description(&session.meta.video_id, &desc.text, false)
        .await?;
    std::fs::create_dir_all(session.render_dir())?;
    std::fs::write(&pushed, &desc.text)?;
    println!(
        "description pushed ({} chars) to {}",
        desc.chars(),
        session.meta.video_id
    );
    Ok(exit::OK)
}

fn runtime() -> Result<tokio::runtime::Runtime> {
    Ok(tokio::runtime::Runtime::new()?)
}

fn init(home: &Home) -> Result<u8> {
    let results = home.init()?;
    tracing::info!(home = %home.root().display(), "init");
    for (path, action) in results {
        let label = match action {
            InitAction::Created => "created",
            InitAction::Skipped => "exists, skipped",
        };
        println!("{label:<16} {}", path.display());
    }
    Ok(exit::OK)
}

async fn live_session(
    home: &Home,
    config_path: &std::path::Path,
    cli: &Cli,
    rehearse: bool,
) -> Result<u8> {
    let screen = match cli.no_tui || cli.serve {
        true => None,
        false => Some(screen::need()?),
    };
    let handles = live::start(
        home,
        config_path,
        live::Options {
            link: cli.link.as_deref(),
            mock: cli.mock.as_deref(),
            allow_ended: cli.allow_ended,
            series: cli.series.as_deref(),
            rehearse,
            record: matches!(cli.command, Some(Command::Record)),
            // Headless runs start at once; the TUI starts the session from Home.
            begin: cli.no_tui && !cli.draft,
            samples: false,
            serve: cli.serve,
        },
    )
    .await?;
    if cli.no_tui {
        script::run(handles, cli.script.as_deref()).await?;
        return Ok(exit::OK);
    }
    let live::Handles {
        clock,
        commands,
        msgs,
        mut view,
        controller,
        server,
        ..
    } = handles;
    // The app looks at the session through the overlay server only.
    if cli.serve
        && let Err(e) = server
    {
        let _ = commands.send(ac_core::command::Command::Quit);
        let _ = controller.await;
        return Err(error::AppError::Usage(format!(
            "the overlay server could not start: {e}"
        )));
    }
    let (external_tx, external) = std::sync::mpsc::channel();
    let config = ac_core::Config::load(config_path)?;
    if let Err(e) = hotkeys(
        &config.hotkeys,
        clock.clone(),
        commands.clone(),
        external_tx.clone(),
    ) {
        tracing::warn!("global hotkeys: {e}");
        let _ = external_tx.send(view::External::Message(format!(
            "global hotkeys unavailable: {e}"
        )));
    }
    if config.capture.keys {
        let (keys, errors) = (msgs.clone(), msgs.clone());
        let started = ac_capture::hook::spawn(
            clock.clone(),
            config.capture.keys_trusted_apps.clone(),
            move |raw| {
                let _ = keys.send(live::Msg::Key(raw));
            },
            move |e| {
                let _ = errors.send(live::Msg::KeysHook(Err(e)));
            },
        );
        let _ = msgs.send(live::Msg::KeysHook(started));
    }
    drop(msgs);
    let Some(screen) = screen else {
        return serve_app(clock, commands, view, external, controller).await;
    };
    let ui_commands = commands.clone();
    let ui_view = view.clone();
    let ui =
        tokio::task::spawn_blocking(move || (screen.run)(clock, ui_view, ui_commands, external))
            .await;
    // However the UI ended, end the session cleanly (ignored if it already ended).
    let _ = commands.send(ac_core::command::Command::Quit);
    drop(commands);
    controller
        .await
        .map_err(|e| error::AppError::Usage(format!("session task failed: {e}")))?;
    let last = view.borrow_and_update().clone();
    if let Some(slug) = last.restart_series.clone() {
        return restart_in_series(&slug, matches!(cli.command, Some(Command::Record)));
    }
    if !last.begun && last.fresh {
        println!("Quit before starting: nothing was kept.");
        return Ok(exit::OK);
    }
    println!("Session {} saved.", last.session);
    if let Some(notice) = &last.notice {
        println!("{notice}");
    }
    let then = ui.map_err(|e| error::AppError::Usage(format!("TUI task failed: {e}")))??;
    if then == view::Then::Editor {
        let dir = session_dir(home, &config, Some(&last.session))?;
        println!(
            "{}",
            links::open(home, &editor_place(&dir)).map_err(error::AppError::Usage)?
        );
        return Ok(exit::OK);
    }
    if then == view::Then::Post {
        // The terminal is plain again: the pipeline's progress bars print here.
        return post(
            home,
            config_path,
            Some(&last.session),
            None,
            None,
            false,
            None,
        );
    }
    Ok(exit::OK)
}

/// Keeps a session going for the desktop app until it ends. One that never started, or is over,
/// ends by itself once the app is gone.
async fn serve_app(
    clock: std::sync::Arc<Clock>,
    commands: tokio::sync::mpsc::UnboundedSender<ac_core::command::Command>,
    view: tokio::sync::watch::Receiver<std::sync::Arc<view::View>>,
    external: std::sync::mpsc::Receiver<view::External>,
    mut controller: tokio::task::JoinHandle<()>,
) -> Result<u8> {
    use ac_core::command::Command as C;
    // The app reads this line, then asks the overlay server.
    println!("session ready");
    const GONE: std::time::Duration = std::time::Duration::from_secs(150);
    let since = std::time::Instant::now();
    let mut every = tokio::time::interval(std::time::Duration::from_millis(200));
    loop {
        tokio::select! {
            done = &mut controller => {
                done.map_err(|e| error::AppError::Usage(format!("session task failed: {e}")))?;
                return Ok(exit::OK);
            }
            _ = every.tick() => {}
        }
        for asked in external.try_iter() {
            match asked {
                // Kept at once under a stand-in name; the app asks for the real one.
                view::External::Checkpoint(pressed_at) => {
                    let n = view.borrow().state.checkpoints.len() + 1;
                    let _ = commands.send(C::Checkpoint {
                        title: format!("Checkpoint {n}"),
                        pressed_at: pressed_at.min(clock.now_ts()),
                        by: ac_core::event::By::Hotkey,
                    });
                }
                view::External::Message(text) => tracing::warn!("{text}"),
            }
        }
        let over = {
            let v = view.borrow();
            let kept = v.meta.is_recording()
                && v.state.obs_record == Some(ac_core::event::OutputState::Stopped);
            !v.begun || v.state.ended || kept
        };
        if over && live::page::idle(since) > GONE {
            let _ = commands.send(C::Quit);
        }
    }
}

/// Runs this same command line again in series `slug` (the TUI is closed and the draft gone).
fn restart_in_series(slug: &str, record: bool) -> Result<u8> {
    // Before any subcommand, where `--series` belongs.
    let mut args: Vec<String> = vec!["--series".into(), slug.into()];
    let mut skip = false;
    for a in std::env::args().skip(1) {
        match (skip, a.as_str()) {
            (true, _) => skip = false,
            (_, "--series") => skip = true,
            (_, a) if a.starts_with("--series=") => {}
            _ => args.push(a),
        }
    }
    // Picked from the start menu: the command line does not say it.
    if record && !args.iter().any(|a| a == "record") {
        args.push("record".into());
    }
    let status = std::process::Command::new(std::env::current_exe()?)
        .args(args)
        .status()?;
    Ok(status.code().map_or(exit::GENERIC, |c| c as u8))
}

/// Registers the global hotkeys. Time is captured at the press; a checkpoint's title
/// prompt opens in the TUI.
fn hotkeys(
    keys: &ac_core::config::Hotkeys,
    clock: std::sync::Arc<Clock>,
    commands: tokio::sync::mpsc::UnboundedSender<ac_core::command::Command>,
    external: std::sync::mpsc::Sender<view::External>,
) -> std::result::Result<(), String> {
    use ac_capture::HotkeyAction as A;
    use ac_core::command::Command as C;
    use ac_core::event::By;
    let parsed = ac_capture::parse(&[
        (A::Mark, &keys.mark),
        (A::Checkpoint, &keys.checkpoint),
        (A::Privacy, &keys.privacy),
        (A::Brb, &keys.brb),
    ])?;
    ac_capture::spawn(parsed, move |action| {
        let pressed_at = clock.now_ts();
        let by = By::Hotkey;
        let _ = match action {
            A::Checkpoint => {
                let _ = external.send(view::External::Checkpoint(pressed_at));
                return;
            }
            A::Mark => commands.send(C::Mark {
                label: None,
                pressed_at,
                by,
            }),
            A::Brb => commands.send(C::Brb { on: None, by }),
            A::Privacy => commands.send(C::Privacy { on: None, by }),
        };
    })
}

/// Runs the post-stream pipeline on a session (the last one when none is given).
fn post(
    home: &Home,
    config_path: &std::path::Path,
    session: Option<&str>,
    from: Option<String>,
    only: Option<String>,
    force: bool,
    language: Option<String>,
) -> Result<u8> {
    use error::AppError;
    let config = Config::load(config_path)?;
    let dir = session_dir(home, &config, session)?;
    let stage = |s: Option<String>| {
        s.map(|s| ac_post::Stage::parse(&s))
            .transpose()
            .map_err(AppError::Usage)
    };
    let opts = ac_post::Options {
        from: stage(from)?,
        only: stage(only)?,
        force,
    };
    let mut ctx = ac_post::Ctx::open(home.clone(), config, &dir).map_err(AppError::Usage)?;
    ctx.language_override = language;
    ctx.env = secret::tool_env(&ctx.config).map_err(AppError::Usage)?;
    println!("post {}", dir.display());
    let report = ac_post::run(&mut ctx, &opts).map_err(AppError::Usage)?;
    for (stage, outcome) in report {
        let what = match outcome {
            ac_post::Outcome::Ran => "done".to_owned(),
            ac_post::Outcome::UpToDate => "up to date".to_owned(),
            ac_post::Outcome::Disabled(why) => format!("skipped ({why})"),
        };
        println!("  {:<11} {what}", stage.name());
    }
    // A project with lines: they are its transcript, whatever the pipeline just wrote.
    if !ac_render::edit::chunks_stale(&ctx)
        && ac_render::edit::transcript(&mut ctx).map_err(AppError::Usage)?
    {
        println!("  {:<11} written from the lines", "transcript");
    }
    match ac_render::edit::marked_retakes(&ctx) {
        Ok(0) => {}
        Ok(n) => println!(
            "  {:<11} {n} marked while recording, cut in the edit",
            "retakes"
        ),
        Err(e) => println!("warning: retakes not cut: {e}"),
    }
    for note in &ctx.notes {
        println!("warning: {note}");
    }
    println!("index: {}", dir.join("derived").join("index.md").display());
    Ok(exit::OK)
}

fn render(
    home: &Home,
    config: Config,
    session: Option<&str>,
    mut opts: ac_render::Options,
) -> Result<u8> {
    use ac_render::Outcome;
    use error::AppError;
    let dir = session_dir(home, &config, session)?;
    let mut ctx = ac_post::Ctx::open(home.clone(), config, &dir).map_err(AppError::Usage)?;
    println!("render {}", dir.display());
    if !opts.dry_run && dir.join("ai/suggestions.json").exists() {
        opts.slices = board_cmd::made_for(home, &mut ctx, &opts.ids)
            .map_err(AppError::Usage)?
            .1;
    }
    let report = ac_render::run(&mut ctx, &opts);
    if let Some(s) = &opts.slices {
        s.remove();
    }
    let report = report.map_err(AppError::Usage)?;
    let hms_ms = |t: f64| {
        let ms = (t * 1000.0).round() as u64;
        format!(
            "{}.{:03}",
            ac_core::time::hms((ms / 1000) as f64),
            ms % 1000
        )
    };
    let (mut rendered, mut skipped, mut failed) = (0, 0, 0);
    for (c, outcome) in &report {
        let item = &c.item;
        let what = match outcome {
            Outcome::Valid => format!("valid, {:.1} s", c.out_len()),
            Outcome::Rendered { duration_s } => {
                rendered += 1;
                format!("rendered, {duration_s:.1} s")
            }
            Outcome::UpToDate => {
                skipped += 1;
                "up to date".to_owned()
            }
            Outcome::Failed(why) => {
                failed += 1;
                format!("FAILED: {why}")
            }
        };
        println!(
            "  {} {:<5} {}  {what}",
            item.id,
            item.kind.name(),
            item.title
        );
        for cut in &c.cuts {
            let [a, b] = cut.suggested;
            let speed = if cut.speed == 1.0 {
                String::new()
            } else {
                format!("  x{}", cut.speed)
            };
            println!(
                "      {} to {}  (suggested {} to {}){speed}",
                hms_ms(cut.start),
                hms_ms(cut.end),
                hms_ms(a),
                hms_ms(b)
            );
        }
        for w in &c.warnings {
            println!("      warning: {w}");
        }
        if matches!(outcome, Outcome::Rendered { .. } | Outcome::UpToDate) {
            println!("      {}", ac_render::out_dir(&dir, item).display());
        }
    }
    if !opts.dry_run {
        println!("{rendered} rendered, {skipped} up to date, {failed} failed");
        if let Err(e) = ac_library::Library::open(home).and_then(|mut l| l.upsert(&dir)) {
            eprintln!("warning: library not updated: {e}");
        }
    }
    Ok(if failed > 0 { exit::GENERIC } else { exit::OK })
}

fn library(home: &Home, config_path: &std::path::Path, action: cli::LibraryAction) -> Result<u8> {
    use error::AppError;
    let config = Config::load(config_path)?;
    let mut lib = ac_library::Library::open(home).map_err(AppError::Usage)?;
    match action {
        cli::LibraryAction::Rebuild => {
            let n = lib.rebuild(home, &config).map_err(AppError::Usage)?;
            println!(
                "indexed {n} sessions into {}",
                home.join("library/index.sqlite").display()
            );
        }
        cli::LibraryAction::Embed { session, force } => {
            lib.sync(home, &config).map_err(AppError::Usage)?;
            let only = session
                .map(|s| session_dir(home, &config, Some(&s)))
                .transpose()?;
            return semantic::embed_sessions(home, &config, &mut lib, only, force);
        }
        cli::LibraryAction::Search {
            query,
            session,
            limit,
        } => {
            lib.sync(home, &config).map_err(AppError::Usage)?;
            let session = session
                .map(|s| session_dir(home, &config, Some(&s)))
                .transpose()?
                .map(|d| {
                    d.file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .into_owned()
                });
            let hits = lib
                .search(&query, session.as_deref(), limit)
                .map_err(AppError::Usage)?;
            if hits.is_empty() {
                println!("no matches");
            }
            for h in hits {
                println!("{}  {}  {}", h.session, ac_core::time::hms(h.start), h.text);
            }
        }
    }
    Ok(exit::OK)
}

/// What the app's overlay editor runs on: OBS, the overlays and the server, with no session
/// begun (the unstarted one is dropped on the way out).
async fn overlay_editor(home: &Home, config_path: &std::path::Path, cli: &Cli) -> Result<u8> {
    let handles = live::start(
        home,
        config_path,
        live::Options {
            link: None,
            mock: cli.mock.as_deref(),
            allow_ended: false,
            series: None,
            rehearse: true,
            record: false,
            begin: false,
            samples: true,
            serve: true,
        },
    )
    .await?;
    if let Err(e) = handles.server {
        return Err(error::AppError::Usage(format!(
            "the overlay server could not start: {e}"
        )));
    }
    let (_, external) = std::sync::mpsc::channel();
    serve_app(
        handles.clock,
        handles.commands,
        handles.view,
        external,
        handles.controller,
    )
    .await
}

/// The app's place for the project in `dir`.
fn editor_place(dir: &std::path::Path) -> String {
    let name = dir.file_name().unwrap_or_default();
    format!("editor/{}", name.to_string_lossy())
}

/// The `aftercast` program itself: this one, or the one beside the desktop app when that is
/// what runs.
pub(crate) fn cli_exe() -> std::io::Result<PathBuf> {
    let exe = std::env::current_exe()?;
    let cli = exe.with_file_name(format!("aftercast{}", std::env::consts::EXE_SUFFIX));
    Ok(if cli.is_file() { cli } else { exe })
}

/// A session folder from a path, a folder name like `2026-11-19_ep042`, an episode (`42`,
/// `ep042`), `rehearse`, `latest`, or the last real session.
pub(crate) fn session_dir(home: &Home, config: &Config, session: Option<&str>) -> Result<PathBuf> {
    use error::AppError;
    let Some(arg) = session else {
        let state = ac_core::state::State::load(&home.state_file())?;
        let rel = state
            .series_current(config)
            .last_session
            .or(state.last_session)
            .ok_or_else(|| AppError::Usage("no previous session; pass one".into()))?;
        return Ok(home.root().join(rel));
    };
    if arg == "latest" {
        return ac_library::latest_session(home, config)
            .ok_or_else(|| AppError::Usage("no sessions yet".into()));
    }
    let path = PathBuf::from(arg);
    if path.join("session.toml").exists() {
        return Ok(path);
    }
    ac_library::find_session(home, config, arg).ok_or_else(|| {
        AppError::Usage(format!(
            "no session {arg:?} (a folder name under {}, an episode like 42, rehearse, or a path)",
            ac_core::session::sessions_dir(home, config).display()
        ))
    })
}

/// Prints the shell snippet that spools commands for capture.
fn shell_hook(home: &Home, config_path: &std::path::Path, shell: cli::Shell) -> Result<u8> {
    let config = Config::load(config_path)?;
    match shell {
        cli::Shell::Pwsh => {
            let spool = home.path(&config.capture.shell_spool);
            print!("{}", ac_capture::shell::pwsh_hook(&spool));
            Ok(exit::OK)
        }
        cli::Shell::Bash | cli::Shell::Zsh => Err(error::AppError::Usage(
            "only PowerShell is supported for now: aftercast shell-hook pwsh".into(),
        )),
    }
}

async fn auth(home: &Home, config_path: &std::path::Path, action: AuthAction) -> Result<u8> {
    let config = Config::load(config_path)?;
    if let AuthAction::Obs = action {
        return obs_password(&config.obs.password);
    }
    let profile = &config.youtube.token_profile;
    let secret: PathBuf = home.path(&config.youtube.client_secret_file);
    match action {
        AuthAction::Login => {
            auth::login(&secret, profile).await?;
            println!(
                "Signed in; refresh token stored in the OS keyring (aftercast / youtube/{profile})."
            );
        }
        AuthAction::Status => {
            let quota = QuotaGuard::open(
                &home.join("state/quota.json"),
                config.youtube.daily_quota_reserve,
                config.youtube.costs.clone(),
            )?;
            let clock = std::sync::Arc::new(Clock::new());
            let client = Client::rest(Auth::load(&secret, profile)?, quota, clock.clone());
            let channel = client.my_channel().await?;
            println!("profile  {profile}");
            println!("channel  {} ({})", channel.title, channel.id);
            if let Some(secs) = client.token_expires_in() {
                println!("token    access token valid for {} min", secs / 60);
            }
            println!(
                "quota    {} units left today",
                client.quota().remaining(clock.now_ts())
            );
        }
        AuthAction::Obs => unreachable!("handled above"),
        AuthAction::Logout => {
            if auth::logout(profile).await? {
                println!("Signed out of profile {profile}.");
            } else {
                println!("Profile {profile} was not signed in.");
            }
        }
    }
    Ok(exit::OK)
}

/// `auth obs`: reads the obs-websocket password from stdin into the keyring entry that
/// `[obs].password = "keyring:<name>"` names.
fn obs_password(reference: &str) -> Result<u8> {
    let Some(name) = reference.strip_prefix("keyring:") else {
        eprintln!("[obs].password is {reference:?}, not a keyring reference; nothing to store.");
        return Ok(exit::CONFIG);
    };
    eprint!("OBS websocket password (Tools > WebSocket Server Settings): ");
    let mut password = String::new();
    std::io::stdin().read_line(&mut password)?;
    secret::store(name, password.trim_end_matches(['\r', '\n'])).map_err(error::AppError::Usage)?;
    println!("Stored in the OS keyring ({} / {name}).", secret::SERVICE);
    Ok(exit::OK)
}
