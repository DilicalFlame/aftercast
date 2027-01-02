//! `aftercast post` and `render`.

use super::*;

/// Runs the post-stream pipeline on a session (the last one when none is given).
pub(super) fn post(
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

pub(super) fn render(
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
        opts.made =
            board_cmd::made_for(home, &mut ctx, &opts.ids, None).map_err(AppError::Usage)?;
    }
    let report = ac_render::run(&mut ctx, &opts);
    for s in opts.made.values().filter_map(|m| m.slices.as_ref()) {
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
