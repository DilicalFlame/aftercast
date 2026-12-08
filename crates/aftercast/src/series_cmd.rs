//! `aftercast series`, `aftercast rm` and `aftercast find`.

use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};

use ac_core::config::Config;
use ac_core::session::Session;
use ac_core::state::State;
use ac_core::{Home, exit};

use crate::cli::SeriesAction;
use crate::error::{AppError, Result};

fn usage(msg: impl Into<String>) -> AppError {
    AppError::Usage(msg.into())
}

pub fn series(home: &Home, config_path: &Path, action: Option<SeriesAction>) -> Result<u8> {
    let config = Config::load(config_path)?;
    let state_path = home.state_file();
    let mut state = State::load(&state_path)?;
    match action.unwrap_or(SeriesAction::List { json: false }) {
        SeriesAction::List { json } => {
            let current = state.series_current(&config).slug;
            let rows: Vec<_> = state
                .series_list(&config)
                .into_iter()
                .map(|s| {
                    let eps = Session::of_series(home, &config, &state, &s.slug);
                    let secs: f64 = eps.iter().map(|e| length(&e.dir)).sum();
                    (s.slug == current, s, eps.len(), secs)
                })
                .collect();
            if json {
                let v: Vec<_> = rows
                    .iter()
                    .map(|(cur, s, n, secs)| {
                        serde_json::json!({
                            "slug": s.slug, "name": s.name, "short": s.short,
                            "current": cur, "episodes": n, "next_episode": s.next_episode,
                            "duration_s": secs,
                        })
                    })
                    .collect();
                println!("{}", serde_json::to_string_pretty(&v).unwrap_or_default());
                return Ok(exit::OK);
            }
            for (cur, s, n, secs) in rows {
                println!(
                    "{} {:<18} {:<6} {:>3} episodes, next #{:<3} {:>8}  {}",
                    if cur { "*" } else { " " },
                    s.slug,
                    s.short,
                    n,
                    s.next_episode,
                    ac_core::time::hms(secs),
                    s.name
                );
            }
        }
        SeriesAction::New {
            name,
            short,
            prefix,
            keep_current,
        } => {
            let s = state
                .series_add(&config, &name, short.as_deref(), prefix.as_deref())
                .map_err(usage)?;
            if !keep_current {
                state.current_series = Some(s.slug.clone());
            }
            state.save(&state_path)?;
            println!(
                "series {} ({}) made; folders are <date>_{}001{}",
                s.slug,
                s.name,
                s.prefix,
                if keep_current {
                    ""
                } else {
                    "; now the current one"
                }
            );
        }
        SeriesAction::Use { series } => {
            let s = state
                .series_find(&config, &series)
                .ok_or(ac_core::Error::NoSeries(series))?;
            state.current_series = Some(s.slug.clone());
            state.save(&state_path)?;
            println!("now using {} ({})", s.slug, s.name);
        }
        SeriesAction::Prune { series, drop, yes } => {
            let s = state
                .series_find(&config, &series)
                .ok_or(ac_core::Error::NoSeries(series))?;
            println!("{}", prune_warning(home, &config, &state, &s, drop));
            if !yes && !typed(&s.slug)? {
                println!("cancelled; nothing deleted");
                return Ok(exit::GENERIC);
            }
            let n = Session::prune(home, &config, &s.slug, drop)?;
            println!("deleted {n} episodes of {}", s.slug);
            sync_library(home, &config);
        }
    }
    Ok(exit::OK)
}

/// `aftercast rm`: deletes one episode's folder.
pub fn rm(home: &Home, config_path: &Path, dir: PathBuf, yes: bool) -> Result<u8> {
    let config = Config::load(config_path)?;
    let session = Session::open(&dir)?;
    println!("WARNING: this deletes the folder {}", dir.display());
    println!(
        "  {} {}  ({})",
        session.name(),
        session.meta.title_at_start.as_deref().unwrap_or(""),
        size(dir_size(&dir))
    );
    println!("All of it goes: transcript, keystrokes, renders. The YouTube video is NOT touched.");
    if session.meta.status == ac_core::session::Status::Live {
        println!("Its status is `live`: is a stream running right now?");
    }
    if !yes && !confirm("Delete it?")? {
        println!("cancelled; nothing deleted");
        return Ok(exit::GENERIC);
    }
    session.remove(home, &config)?;
    println!("deleted");
    sync_library(home, &config);
    Ok(exit::OK)
}

/// `aftercast mv`: puts one episode in another series.
pub fn mv(home: &Home, config_path: &Path, dir: PathBuf, series: &str) -> Result<u8> {
    let config = Config::load(config_path)?;
    let session = Session::open(&dir)?;
    let old = session.name();
    let moved = session.move_to(home, &config, series)?;
    println!(
        "moved {old} to {} (#{} of {})",
        moved.name(),
        moved.meta.episode,
        moved.meta.series
    );
    sync_library(home, &config);
    Ok(exit::OK)
}

/// What pruning a series deletes, in plain words.
pub fn prune_warning(
    home: &Home,
    config: &Config,
    state: &State,
    s: &ac_core::series::Series,
    drop: bool,
) -> String {
    let eps = Session::of_series(home, config, state, &s.slug);
    let bytes: u64 = eps.iter().map(|e| dir_size(&e.dir)).sum();
    let mut t = format!(
        "WARNING: this deletes every episode of the series {:?}:\n",
        s.name
    );
    for e in &eps {
        t.push_str(&format!(
            "  {:<34} {}\n",
            e.name(),
            e.meta.title_at_start.as_deref().unwrap_or("")
        ));
    }
    t.push_str(&format!(
        "{} episodes, {} in all, deleted from disk (transcripts, keystrokes, renders, everything in the folders). This cannot be undone.\nNumbering starts over at #1.\n",
        eps.len(),
        size(bytes)
    ));
    if drop && s.slug != ac_core::series::default_slug(config) {
        t.push_str("The series itself is forgotten too.\n");
    }
    t.push_str("Videos on YouTube are NOT touched.");
    t
}

/// What deleting one session deletes.
pub fn delete_warning(session: &Session) -> String {
    format!(
        "WARNING: this deletes the folder {}\n  {} {}  ({})\nAll of it goes: transcript, keystrokes, renders. The YouTube video is NOT touched.{}",
        session.dir.display(),
        session.name(),
        session.meta.title_at_start.as_deref().unwrap_or(""),
        size(dir_size(&session.dir)),
        if session.meta.status == ac_core::session::Status::Live {
            "\nIts status is `live`: is a stream running right now?"
        } else {
            ""
        }
    )
}

pub(crate) fn sync_library(home: &Home, config: &Config) {
    if let Err(e) = ac_library::Library::open(home).and_then(|mut l| l.sync(home, config)) {
        eprintln!("warning: library not updated: {e}");
    }
}

fn confirm(question: &str) -> Result<bool> {
    print!("{question} [y/N] ");
    std::io::stdout().flush()?;
    let mut line = String::new();
    std::io::stdin().lock().read_line(&mut line)?;
    Ok(matches!(
        line.trim().to_ascii_lowercase().as_str(),
        "y" | "yes"
    ))
}

/// Asks for `word` to be typed back.
fn typed(word: &str) -> Result<bool> {
    print!("Type {word} to delete them: ");
    std::io::stdout().flush()?;
    let mut line = String::new();
    std::io::stdin().lock().read_line(&mut line)?;
    Ok(line.trim() == word)
}

fn length(dir: &Path) -> f64 {
    std::fs::read_to_string(dir.join("media/master.json"))
        .ok()
        .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
        .and_then(|m| m["duration_s"].as_f64())
        .unwrap_or(0.0)
}

pub(crate) fn dir_size(dir: &Path) -> u64 {
    std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| match e.metadata() {
            Ok(m) if m.is_dir() => dir_size(&e.path()),
            Ok(m) => m.len(),
            Err(_) => 0,
        })
        .sum()
}

pub(crate) fn size(bytes: u64) -> String {
    match bytes {
        b if b >= 1 << 30 => format!("{:.1} GB", b as f64 / (1u64 << 30) as f64),
        b if b >= 1 << 20 => format!("{:.1} MB", b as f64 / (1u64 << 20) as f64),
        b => format!("{} KB", b >> 10),
    }
}

pub struct FindOptions {
    pub query: Vec<String>,
    pub series: Option<String>,
    pub since: Option<String>,
    pub until: Option<String>,
    pub kinds: Vec<String>,
    pub mode: crate::search::Mode,
    pub limit: usize,
    pub json: bool,
}

pub fn find(home: &Home, config_path: &Path, o: FindOptions) -> Result<u8> {
    use crate::search::{Search, how, one_line, search, stale_sessions};
    let config = Config::load(config_path)?;
    let r = search(
        home,
        &config,
        &Search {
            query: o.query.join(" "),
            series: o.series,
            since: o.since,
            until: o.until,
            kinds: o.kinds,
            mode: o.mode,
            limit: o.limit,
            ..Default::default()
        },
    )?;
    if o.json {
        let sessions: Vec<_> = r
            .sessions
            .iter()
            .map(|s| {
                serde_json::json!({
                    "name": s.name, "series": s.series, "episode": s.episode,
                    "title": s.title, "date": s.date, "path": s.path,
                })
            })
            .collect();
        let passages: Vec<_> = r
            .passages
            .iter()
            .map(|p| {
                serde_json::json!({
                    "session": p.session, "kind": p.kind, "who": p.who,
                    "start": p.start, "end": p.end, "text": p.text,
                    "score": p.score, "how": how(p),
                })
            })
            .collect();
        println!(
            "{}",
            serde_json::to_string_pretty(&serde_json::json!({
                "sessions": sessions, "passages": passages, "notes": r.notes,
            }))
            .unwrap_or_default()
        );
        return Ok(exit::OK);
    }
    for n in &r.notes {
        eprintln!("note: {n}");
    }
    if r.sessions.is_empty() && r.passages.is_empty() {
        println!("nothing found");
    }
    for s in &r.sessions {
        println!("{}  {:<34} {:<14} {}", s.date, s.name, s.series, s.title);
    }
    if !r.sessions.is_empty() && !r.passages.is_empty() {
        println!();
    }
    for p in &r.passages {
        let who = if p.who.is_empty() {
            String::new()
        } else {
            format!(" {}", p.who)
        };
        println!(
            "{:<8} {}  {}{}  {}  [{}]",
            p.kind,
            p.session,
            ac_core::time::hms(p.start),
            who,
            one_line(&p.text, 90),
            how(p)
        );
    }
    if !r.passages.is_empty() {
        let stale = stale_sessions(home, &config);
        if stale > 0 {
            eprintln!(
                "note: {stale} sessions have no current vectors; `aftercast library embed` adds them"
            );
        }
    }
    Ok(exit::OK)
}
