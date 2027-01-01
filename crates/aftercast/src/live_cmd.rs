//! `aftercast live`, `record` and `rehearse`: the session, with a screen or served to the app.

use super::*;

pub(super) async fn live_session(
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
pub(super) async fn serve_app(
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
pub(super) fn restart_in_series(slug: &str, record: bool) -> Result<u8> {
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
pub(super) fn hotkeys(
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
