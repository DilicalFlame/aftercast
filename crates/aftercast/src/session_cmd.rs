//! `aftercast sessions`, `desc`, and the folder of a session by its name.

use super::*;

/// Every session, newest first, with its series, status, length and how far the after-stream
/// steps got (the browser's Sessions tab shows the same).
pub(super) fn sessions(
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
pub(super) async fn desc(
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
