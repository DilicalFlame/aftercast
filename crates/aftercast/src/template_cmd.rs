//! `aftercast template`: see which template files apply, what variables a session has, check
//! every template for errors and preview a README (docs/templates.md).

use std::path::{Path, PathBuf};

use ac_core::config::Config;
use ac_core::session::Session;
use ac_core::state::State;
use ac_core::time::Clock;
use ac_core::{Home, exit};
use ac_template::series::{sample_context, templates_dir, walk};
use ac_template::{ContextInput, Renderer, SeriesCtx, series_ctx};
use serde_json::Value;

use crate::cli::TemplateAction;
use crate::error::{AppError, Result};

/// What a command works on: a real session, or a made-up one (`--sample`).
struct Target {
    series: SeriesCtx,
    ctx: Value,
    /// The session's README, for a real session.
    readme: Option<PathBuf>,
    session: Option<String>,
}

fn target(
    home: &Home,
    config: &Config,
    session: Option<&str>,
    sample: bool,
    series: Option<&str>,
) -> Result<Target> {
    let now = Clock::new().now_ts();
    if sample || series.is_some() && session.is_none() {
        let state = State::load(&home.state_file())?;
        let s = match series {
            Some(a) => state
                .series_find(config, a)
                .ok_or_else(|| ac_core::Error::NoSeries(a.into()))?,
            None => state.series_current(config),
        };
        let series = series_ctx(home, config, &s.slug);
        let ctx = sample_context(config, &series, now);
        return Ok(Target {
            series,
            ctx,
            readme: None,
            session: None,
        });
    }
    let dir = crate::session_dir(home, config, session)?;
    let session = Session::open(&dir)?;
    let events = ac_core::event::read_events(&session.events_file())?;
    let state = ac_core::session_state::SessionState::from_events(&events);
    let series = series_ctx(home, config, &session.meta.series);
    let (ctx, _) = ac_template::context(&ContextInput {
        config,
        meta: &session.meta,
        state: &state,
        now,
        series: Some(&series),
    });
    Ok(Target {
        readme: Some(session.readme()),
        session: Some(session.name()),
        series,
        ctx,
    })
}

pub fn run(home: &Home, config_path: &Path, action: TemplateAction) -> Result<u8> {
    let config = Config::load(config_path)?;
    match action {
        TemplateAction::List { series } => list(home, &config, series.as_deref()),
        TemplateAction::Vars {
            session,
            sample,
            series,
            json,
        } => {
            let t = target(home, &config, session.as_deref(), sample, series.as_deref())?;
            if json {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&t.ctx).unwrap_or_default()
                );
                return Ok(exit::OK);
            }
            vars(&t);
            Ok(exit::OK)
        }
        TemplateAction::Check {
            session,
            sample,
            series,
        } => check(home, &config, session.as_deref(), sample, series.as_deref()),
        TemplateAction::Preview {
            session,
            sample,
            series,
            file,
            markdown,
            no_pager,
        } => preview(
            home,
            &config,
            session.as_deref(),
            sample,
            series.as_deref(),
            file,
            markdown,
            no_pager,
        ),
    }
}

/// The files that apply to series `slug`: the series' own, else the shared ones (other
/// series' folders are left out). `(name, path, in the series folder)`, sorted by name.
fn applicable(templates: &Path, slug: &str, all: &[String]) -> Vec<(String, PathBuf, bool)> {
    let mut files: Vec<(String, PathBuf, bool)> = Vec::new();
    for rel in walk(templates) {
        let top = rel.split('/').next().unwrap_or("");
        if rel.contains('/') && all.iter().any(|s| s == top) {
            continue;
        }
        files.push((rel.clone(), templates.join(&rel), false));
    }
    for rel in walk(&templates.join(slug)) {
        let path = templates.join(slug).join(&rel);
        match files.iter_mut().find(|(n, _, _)| *n == rel) {
            Some(f) => *f = (rel, path, true),
            None => files.push((rel, path, true)),
        }
    }
    files.sort();
    files
}

/// The template files of the shared folder and the series' folder, and which one applies.
fn list(home: &Home, config: &Config, series: Option<&str>) -> Result<u8> {
    let state = State::load(&home.state_file())?;
    let s = match series {
        Some(a) => state
            .series_find(config, a)
            .ok_or_else(|| ac_core::Error::NoSeries(a.into()))?,
        None => state.series_current(config),
    };
    let root = templates_dir(home, config);
    let own = root.join(&s.slug);
    println!(
        "templates for {} ({}), in {}",
        s.name,
        s.slug,
        root.display()
    );
    let all: Vec<String> = state
        .series_list(config)
        .into_iter()
        .map(|o| o.slug)
        .collect();
    for (rel, _, mine) in applicable(&root, &s.slug, &all) {
        println!(
            "  {:<32} {}",
            rel,
            if mine {
                format!("{}/{rel}  (this series)", s.slug)
            } else {
                "shared".to_owned()
            }
        );
    }
    println!(
        "vars: [vars] in aftercast.toml{}",
        if own.join("vars.toml").is_file() {
            format!(", then {}/vars.toml", s.slug)
        } else {
            String::new()
        }
    );
    Ok(exit::OK)
}

/// Prints the context as `name = value` lines.
fn vars(t: &Target) {
    fn flat(prefix: &str, v: &Value, out: &mut Vec<(String, String)>) {
        match v {
            Value::Object(m) if !m.is_empty() => {
                for (k, v) in m {
                    flat(
                        &if prefix.is_empty() {
                            k.clone()
                        } else {
                            format!("{prefix}.{k}")
                        },
                        v,
                        out,
                    );
                }
            }
            Value::Array(a) => out.push((prefix.to_owned(), format!("list of {}", a.len()))),
            Value::String(s) => {
                let line = s.lines().next().unwrap_or("");
                let more = if s.lines().count() > 1 || line.chars().count() > 60 {
                    "..."
                } else {
                    ""
                };
                out.push((
                    prefix.to_owned(),
                    format!("{:?}{more}", line.chars().take(60).collect::<String>()),
                ));
            }
            other => out.push((prefix.to_owned(), other.to_string())),
        }
    }
    let mut rows = Vec::new();
    flat("", &t.ctx, &mut rows);
    let mut own = Vec::new();
    if let Some(v) = &t.series.vars {
        flat("vars", v, &mut own);
    }
    match &t.session {
        Some(name) => println!("variables for session {name} (series {})", t.series.slug),
        None => println!("variables for a made-up session (series {})", t.series.slug),
    }
    let width = rows.iter().map(|(k, _)| k.len()).max().unwrap_or(0);
    for (k, v) in rows {
        let tag = if own.iter().any(|(o, _)| *o == k) {
            "   (from vars.toml)"
        } else {
            ""
        };
        println!("  {k:<width$} = {v}{tag}");
    }
    println!(
        "use them as {{{{ name }}}}; an unknown name is an error, {{{{ name | default('x') }}}} is not"
    );
}

fn check(
    home: &Home,
    config: &Config,
    session: Option<&str>,
    sample: bool,
    series: Option<&str>,
) -> Result<u8> {
    let t = target(home, config, session, sample, series)?;
    let templates = templates_dir(home, config);
    let renderer = Renderer::for_series(&templates, Some(&t.series.slug));
    let mut problems = 0;
    let mut checked = 0;
    let mut report = |what: &str, result: std::result::Result<(), String>| {
        checked += 1;
        if let Err(e) = result {
            problems += 1;
            println!("FAIL {what}\n     {e}");
        }
    };
    if templates.join(&t.series.slug).join("vars.toml").is_file() {
        let result = match ac_template::series::vars_error(home, config, &t.series.slug) {
            Some(e) => Err(e),
            None => Ok(()),
        };
        report(&format!("{}/vars.toml", t.series.slug), result);
    }
    let all: Vec<String> = State::load(&home.state_file())?
        .series_list(config)
        .into_iter()
        .map(|o| o.slug)
        .collect();
    for (name, path, own) in applicable(&templates, &t.series.slug, &all) {
        let is_template = name == config.readme.seed_template
            || name.starts_with("partials/")
            || (name.starts_with("session/") && name.ends_with(".j2"));
        if !is_template {
            continue;
        }
        let source = std::fs::read_to_string(&path).unwrap_or_default();
        let shown = if own {
            format!("{}/{name}", t.series.slug)
        } else {
            name.clone()
        };
        report(
            &shown,
            renderer
                .render_str(&name, &source, &t.ctx)
                .map(|_| ())
                .map_err(|e| e.to_string()),
        );
    }
    if let Some(readme) = &t.readme {
        let src = std::fs::read_to_string(readme)?;
        report(
            &format!(
                "{} (the session's README)",
                t.session.as_deref().unwrap_or("")
            ),
            renderer
                .render(&src, &t.ctx, &config.readme)
                .map(|_| ())
                .map_err(|e| e.to_string()),
        );
    }
    for (name, cmd) in &config.bot.commands {
        report(
            &format!("bot command !{name}"),
            renderer
                .render_str(&format!("bot.commands.{name}"), &cmd.text, &t.ctx)
                .map(|_| ())
                .map_err(|e| e.to_string()),
        );
    }
    report(
        "channel.title_format",
        renderer
            .render_str("channel.title_format", &config.channel.title_format, &t.ctx)
            .map(|_| ())
            .map_err(|e| e.to_string()),
    );
    if problems == 0 {
        println!("ok: {checked} templates render");
        Ok(exit::OK)
    } else {
        println!("{problems} of {checked} have errors");
        Ok(exit::GENERIC)
    }
}

#[allow(clippy::too_many_arguments)]
fn preview(
    home: &Home,
    config: &Config,
    session: Option<&str>,
    sample: bool,
    series: Option<&str>,
    file: Option<PathBuf>,
    markdown: bool,
    no_pager: bool,
) -> Result<u8> {
    let t = target(home, config, session, sample, series)?;
    let renderer = Renderer::for_series(&templates_dir(home, config), Some(&t.series.slug));
    let (name, source) = match (&file, &t.readme) {
        (Some(f), _) => (f.display().to_string(), std::fs::read_to_string(f)?),
        (None, Some(readme)) => ("README.md".to_owned(), std::fs::read_to_string(readme)?),
        // A made-up session has no README: show the series' seed, which becomes it.
        (None, None) => {
            let templates = templates_dir(home, config);
            let seed = &config.readme.seed_template;
            let own = templates.join(&t.series.slug).join(seed);
            let path = if own.is_file() {
                own
            } else {
                templates.join(seed)
            };
            (seed.clone(), std::fs::read_to_string(&path)?)
        }
    };
    let md = renderer
        .render_str(&name, &source, &t.ctx)
        .map_err(|e| AppError::Usage(e.to_string()))?;
    let text = ac_template::plain::to_plain(&md, config.readme.link_style);
    let shown = if markdown { &md } else { &text };
    let chars = text.chars().count();
    let max = config.readme.max_chars;
    let summary = format!(
        "{chars} of {max} characters{}  ({}; nothing is saved or pushed)",
        if chars > max {
            format!(", {} OVER", chars - max)
        } else {
            String::new()
        },
        match &t.session {
            Some(s) => format!("session {s}"),
            None => format!("sample session in {}", t.series.slug),
        }
    );
    if !no_pager && std::io::IsTerminal::is_terminal(&std::io::stdout()) {
        let title = format!(
            "{name}: {chars}/{max} chars{}",
            if chars > max { " OVER" } else { "" }
        );
        ac_tui::page(&title, shown)?;
        eprintln!("{summary}");
    } else {
        println!("{shown}");
        eprintln!("{summary}");
    }
    Ok(if chars > max { exit::GENERIC } else { exit::OK })
}

/// A session's description as YouTube will show it (for the browser), with its length.
pub fn description(home: &Home, config: &Config, session: &str) -> Result<String> {
    let t = target(home, config, Some(session), false, None)?;
    let renderer = Renderer::for_series(&templates_dir(home, config), Some(&t.series.slug));
    let src = std::fs::read_to_string(t.readme.as_ref().expect("a session has a README"))?;
    let md = renderer
        .render_str("README.md", &src, &t.ctx)
        .map_err(|e| AppError::Usage(e.to_string()))?;
    let text = ac_template::plain::to_plain(&md, config.readme.link_style);
    Ok(format!(
        "{}\n\n[{} of {} characters]",
        text,
        text.chars().count(),
        config.readme.max_chars
    ))
}
