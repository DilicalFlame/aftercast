mod agent;
mod assets_cmd;
mod board_cmd;
pub mod browse;
mod check;
mod claude;
mod cli;
mod clip_cmd;
mod doctor;
mod edit_cmd;
pub mod editor;
pub mod error;
mod export;
mod favorites;
mod fetch;
mod jobs;
pub mod links;
mod live;
mod media_cmd;
mod models_cmd;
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

mod live_cmd;
mod post_cmd;
mod post_out;
mod session_cmd;

use live_cmd::*;
use post_cmd::*;
use session_cmd::*;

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
    // Moving the home logs nowhere: an open log file inside it would block the rename. So would
    // one of the keeper of OBS, which stays long after.
    if !matches!(
        cli.command,
        Some(Command::MoveHome { .. } | Command::KeepObs { .. })
    ) {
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
        Some(Command::Models { action }) => models_cmd::run(&home, action),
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
            let opts = ac_render::Options {
                made: Default::default(),
                export: None,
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
        Some(Command::Clip {
            session,
            timeline,
            action,
        }) => clip_cmd::run(
            &home,
            &config_path,
            session.as_deref(),
            timeline.as_deref(),
            action,
        ),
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
        Some(Command::Jobs { action }) => {
            jobs::run(&home, &config_path, action).map_err(error::AppError::Usage)?;
            Ok(exit::OK)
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
        Some(Command::KeepObs { ours }) => {
            runtime()?.block_on(live::keeper::run(&home, &config_path, ours));
            Ok(exit::OK)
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
