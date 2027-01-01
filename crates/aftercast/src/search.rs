//! One search over everything: session names, and every passage (speech, chat, questions,
//! typed text, shell, screen text, commits, chapters, notes, quests) by words and by
//! meaning, merged into one ranking. Used by `aftercast find`, `aftercast browse` and the
//! live `:find`.

mod pages;

use pages::*;

use std::collections::HashSet;
use std::path::PathBuf;

use ac_core::Home;
use ac_core::config::Config;
use ac_core::session::Session;
use ac_core::state::State;
use ac_library::query::{self, fuzzy, parse_when};
use ac_library::{Filter, Found, Library, fuse};
use chrono::Local;

use crate::error::{AppError, Result};

fn usage(msg: impl Into<String>) -> AppError {
    AppError::Usage(msg.into())
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, clap::ValueEnum)]
pub enum Mode {
    /// Names, words and meaning merged (meaning only when set up)
    #[default]
    All,
    /// Names and words, instantly (no model)
    Fast,
    /// Session titles, folders and series only
    Names,
    /// Passages with the words
    Words,
    /// Passages by meaning
    Meaning,
}

impl Mode {}

/// What to look for. `query` may carry `series:`, `kind:`, `since:` and `until:` words; the
/// fields below add to those.
#[derive(Debug, Clone, Default)]
pub struct Search {
    pub query: String,
    /// Only inside this session (its folder name).
    pub session: Option<String>,
    /// Include rehearse sessions.
    pub rehearse: bool,
    /// The library was synced a moment ago (the browser asks again at every key).
    pub no_sync: bool,
    pub series: Option<String>,
    pub since: Option<String>,
    pub until: Option<String>,
    pub kinds: Vec<String>,
    pub mode: Mode,
    pub limit: usize,
}

#[derive(Debug, Clone)]
pub struct SessionHit {
    pub name: String,
    pub series: String,
    pub episode: u32,
    pub title: String,
    pub date: String,
    pub path: PathBuf,
}

#[derive(Debug, Default)]
pub struct Results {
    pub sessions: Vec<SessionHit>,
    pub passages: Vec<Found>,
    /// Things worth telling the user (meaning search is off, a filter was not understood).
    pub notes: Vec<String>,
}

pub fn search(home: &Home, config: &Config, s: &Search) -> Result<Results> {
    let parsed = query::parse(&s.query);
    let mut out = Results {
        notes: parsed.problems.clone(),
        ..Results::default()
    };
    let state = State::load(&home.state_file())?;
    let today = Local::now().date_naive();
    let date_of = |v: Option<&String>, what: &str| -> Result<Option<chrono::NaiveDate>> {
        v.map(|x| {
            parse_when(x, today).ok_or_else(|| {
                usage(format!(
                    "{what} {x:?}: use 2026-11-20, 7d, 2w, today or yesterday"
                ))
            })
        })
        .transpose()
    };
    let since = date_of(s.since.as_ref().or(parsed.since.as_ref()), "since")?;
    let until = date_of(s.until.as_ref().or(parsed.until.as_ref()), "until")?;
    let series = s
        .series
        .as_ref()
        .or(parsed.series.as_ref())
        .map(|a| {
            state
                .series_find(config, a)
                .ok_or_else(|| ac_core::Error::NoSeries(a.clone()))
        })
        .transpose()?;
    let mut kinds: Vec<String> = parsed.kinds.iter().map(|k| (*k).to_owned()).collect();
    for k in &s.kinds {
        match query::kind_name(k) {
            Some(k) if !kinds.iter().any(|x| x == k) => kinds.push(k.to_owned()),
            Some(_) => {}
            None => {
                return Err(usage(format!(
                    "unknown kind {k:?}; kinds: {}",
                    query::KINDS.join(", ")
                )));
            }
        }
    }
    let text = parsed.text.trim().to_owned();

    // The sessions that pass the filters, newest first.
    let mut sessions: Vec<Session> = Session::list(home, config)
        .into_iter()
        .filter(|x| {
            let date = x
                .meta
                .created_at
                .datetime()
                .with_timezone(&Local)
                .date_naive();
            // Rehearse sessions are noise unless asked for (series:rehearse).
            let of = state.series_of(config, &x.meta.series).slug;
            series
                .as_ref()
                .map_or(!x.meta.is_rehearse() || s.rehearse, |w| {
                    of == w.slug
                        || (x.meta.is_rehearse() && w.slug == ac_core::session::REHEARSE_SERIES)
                })
                && since.is_none_or(|d| date >= d)
                && until.is_none_or(|d| date <= d)
        })
        .collect();
    sessions.reverse();
    let mut allowed: HashSet<String> = sessions.iter().map(Session::name).collect();
    if let Some(only) = &s.session {
        allowed.retain(|n| n == only);
        if allowed.is_empty() {
            return Err(usage(format!(
                "no session {only:?} (among the sessions that pass the filters)"
            )));
        }
    }

    let want_names = matches!(s.mode, Mode::All | Mode::Fast | Mode::Names) && kinds.is_empty();
    if want_names {
        let mut scored: Vec<(i32, &Session)> = sessions
            .iter()
            .filter_map(|x| {
                if text.is_empty() {
                    return Some((0, x));
                }
                let of = state.series_of(config, &x.meta.series);
                let hay = format!(
                    "{} {} {} {}",
                    x.meta.title_at_start.as_deref().unwrap_or(""),
                    x.name(),
                    of.name,
                    of.short
                );
                fuzzy(&text, &hay).map(|sc| (sc, x))
            })
            .collect();
        scored.sort_by(|a, b| b.0.cmp(&a.0)); // stable: ties stay newest first
        let cap = if matches!(s.mode, Mode::All | Mode::Fast) {
            5.min(s.limit)
        } else {
            s.limit
        };
        out.sessions = scored
            .into_iter()
            .take(cap)
            .map(|(_, x)| SessionHit {
                name: x.name(),
                series: state.series_of(config, &x.meta.series).slug,
                episode: x.meta.episode,
                title: x.meta.title_at_start.clone().unwrap_or_default(),
                date: x
                    .meta
                    .created_at
                    .datetime()
                    .with_timezone(&Local)
                    .format("%Y-%m-%d")
                    .to_string(),
                path: x.dir.clone(),
            })
            .collect();
    }
    if text.is_empty() || !matches!(s.mode, Mode::All | Mode::Fast | Mode::Words | Mode::Meaning) {
        return Ok(out);
    }

    let mut lib = Library::open(home).map_err(AppError::Usage)?;
    if !s.no_sync {
        lib.sync(home, config).map_err(AppError::Usage)?;
    }
    let filter = Filter {
        sessions: Some(allowed),
        kinds,
    };
    let mut lists = Vec::new();
    if matches!(s.mode, Mode::All | Mode::Fast | Mode::Words) {
        lists.push(
            lib.find_words(&text, &filter, s.limit * 2)
                .map_err(AppError::Usage)?,
        );
    } else {
        lists.push(Vec::new());
    }
    if matches!(s.mode, Mode::All | Mode::Meaning) {
        match meaning(home, config, &lib, &text, &filter, s.limit * 2) {
            Ok(list) => lists.push(list),
            Err(e) if s.mode == Mode::All => out.notes.push(format!("meaning search is off: {e}")),
            Err(e) => return Err(e),
        }
    }
    out.passages = if lists.len() == 1 {
        // One list only: keep its own order, but show them as found by words.
        let mut l = lists.remove(0);
        l.truncate(s.limit);
        l
    } else {
        fuse(lists, s.limit)
    };
    Ok(out)
}

fn meaning(
    home: &Home,
    config: &Config,
    lib: &Library,
    text: &str,
    filter: &Filter,
    limit: usize,
) -> Result<Vec<Found>> {
    if lib.vector_count() == 0 {
        return Err(usage(
            "no vectors yet: sessions need `aftercast post`, then `aftercast library embed`",
        ));
    }
    let v = crate::semantic::embed(home, config, &[text.to_owned()])?;
    let found = lib
        .semantic(&v[0], filter, limit)
        .map_err(AppError::Usage)?;
    Ok(found)
}

/// How many sessions have a transcript or passages but no current vectors.
pub fn stale_sessions(home: &Home, config: &Config) -> usize {
    let Ok(lib) = Library::open(home) else {
        return 0;
    };
    ac_library::session_dirs(home, config)
        .iter()
        .filter(|d| lib.vectors_stale(d) && !ac_library::passages(d).is_empty())
        .count()
}

/// The passages of `hit`'s session around it, as text for reading: the hit is marked.
pub fn context(home: &Home, hit: &Found, around: usize) -> Result<String> {
    let lib = Library::open(home).map_err(AppError::Usage)?;
    let all = lib
        .session_passages(&hit.session)
        .map_err(AppError::Usage)?;
    let at = all
        .iter()
        .position(|p| p.kind == hit.kind && (p.start - hit.start).abs() < 0.001)
        .unwrap_or(0);
    let from = at.saturating_sub(around);
    let to = (at + around + 1).min(all.len());
    let mut text = format!("{}  at {}\n\n", hit.session, ac_core::time::hms(hit.start));
    for (i, p) in all[from..to].iter().enumerate() {
        let mark = if from + i == at { ">" } else { " " };
        let who = if p.who.is_empty() {
            String::new()
        } else {
            format!(" {}", p.who)
        };
        text.push_str(&format!(
            "{mark} {}  {:<8}{who}\n    {}\n",
            ac_core::time::hms(p.start),
            p.kind,
            p.text
        ));
    }
    Ok(text)
}

/// `text` cut to `max` characters on one line.
pub fn one_line(text: &str, max: usize) -> String {
    let flat: String = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if flat.chars().count() <= max {
        flat
    } else {
        flat.chars().take(max.saturating_sub(3)).collect::<String>() + "..."
    }
}

/// The way a passage was found, for display.
pub fn how(f: &Found) -> &'static str {
    match (f.by_words, f.by_meaning) {
        (true, true) => "words+meaning",
        (true, false) => "words",
        (false, true) => "meaning",
        _ => "",
    }
}

/// `aftercast browse`: the library browser.
pub fn browse(home: &Home, config_path: &std::path::Path, initial: &str) -> Result<u8> {
    if !std::io::IsTerminal::is_terminal(&std::io::stdout()) {
        return Err(usage(
            "browse needs a terminal; use `aftercast find` in scripts",
        ));
    }
    let config = Config::load(config_path)?;
    // The library is brought up to date once; every key after that only reads it.
    if let Ok(mut lib) = Library::open(home) {
        let _ = lib.sync(home, &config);
    }
    let mut app = Browse {
        home: home.clone(),
        config_path: config_path.to_path_buf(),
        config,
    };
    (crate::screen::need()?.browse)(&mut app, initial)?;
    Ok(ac_core::exit::OK)
}

/// `2026-11-19_ep042` as `11-19_ep042`.
fn short_name(name: &str) -> &str {
    name.get(5..).unwrap_or(name)
}

#[cfg(test)]
mod tests;
