//! One search over everything: session names, and every passage (speech, chat, questions,
//! typed text, shell, screen text, commits, chapters, notes, quests) by words and by
//! meaning, merged into one ranking. Used by `aftercast find`, `aftercast browse` and the
//! live `:find`.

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

#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub enum Mode {
    /// Names, words and meaning merged (meaning only when set up)
    All,
    /// Session titles, folders and series only
    Names,
    /// Passages with the words
    Words,
    /// Passages by meaning
    Meaning,
}

impl Mode {
    pub fn label(self) -> &'static str {
        match self {
            Self::All => "all",
            Self::Names => "names",
            Self::Words => "words",
            Self::Meaning => "meaning",
        }
    }
}

/// What to look for. `query` may carry `series:`, `kind:`, `since:` and `until:` words; the
/// fields below add to those.
#[derive(Debug, Clone)]
pub struct Search {
    pub query: String,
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
            series.as_ref().map_or(!x.meta.is_rehearse(), |w| {
                of == w.slug
                    || (x.meta.is_rehearse() && w.slug == ac_core::session::REHEARSE_SERIES)
            }) && since.is_none_or(|d| date >= d)
                && until.is_none_or(|d| date <= d)
        })
        .collect();
    sessions.reverse();
    let allowed: HashSet<String> = sessions.iter().map(Session::name).collect();

    let want_names = matches!(s.mode, Mode::All | Mode::Names) && kinds.is_empty();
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
        let cap = if s.mode == Mode::All {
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
    if text.is_empty() || !matches!(s.mode, Mode::All | Mode::Words | Mode::Meaning) {
        return Ok(out);
    }

    let mut lib = Library::open(home).map_err(AppError::Usage)?;
    lib.sync(home, config).map_err(AppError::Usage)?;
    let filter = Filter {
        sessions: Some(allowed),
        kinds,
    };
    let mut lists = Vec::new();
    if matches!(s.mode, Mode::All | Mode::Words) {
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
    let mut app = Browse {
        home: home.clone(),
        config_path: config_path.to_path_buf(),
        config,
        last: Vec::new(),
    };
    ac_tui::browse(&mut app, initial)?;
    Ok(ac_core::exit::OK)
}

enum Item {
    Session(SessionHit),
    Passage(Found),
}

struct Browse {
    home: Home,
    config_path: PathBuf,
    config: Config,
    last: Vec<Item>,
}

const MODES: [Mode; 4] = [Mode::All, Mode::Names, Mode::Words, Mode::Meaning];

impl Browse {
    fn session(&self, name: &str) -> Option<Session> {
        Session::list(&self.home, &self.config)
            .into_iter()
            .find(|s| s.name() == name)
    }
}

impl ac_tui::BrowseBackend for Browse {
    fn modes(&self) -> Vec<String> {
        MODES.iter().map(|m| m.label().to_owned()).collect()
    }

    fn search(
        &mut self,
        query: &str,
        mode: usize,
    ) -> std::result::Result<ac_tui::BrowseOutcome, String> {
        let r = search(
            &self.home,
            &self.config,
            &Search {
                query: query.to_owned(),
                series: None,
                since: None,
                until: None,
                kinds: Vec::new(),
                mode: MODES[mode % MODES.len()],
                limit: 60,
            },
        )
        .map_err(|e| e.to_string())?;
        let mut rows = Vec::new();
        self.last.clear();
        for s in r.sessions {
            rows.push(ac_tui::BrowseRow {
                kind: "session".into(),
                session: s.name.clone(),
                when: s.date.clone(),
                who: s.series.clone(),
                text: s.title.clone(),
                how: String::new(),
            });
            self.last.push(Item::Session(s));
        }
        for p in r.passages {
            rows.push(ac_tui::BrowseRow {
                kind: p.kind.clone(),
                session: p.session.clone(),
                when: ac_core::time::hms(p.start),
                who: p.who.clone(),
                text: p.text.clone(),
                how: how(&p).into(),
            });
            self.last.push(Item::Passage(p));
        }
        Ok(ac_tui::BrowseOutcome {
            rows,
            notes: r.notes,
        })
    }

    fn open(&mut self, index: usize, around: usize) -> std::result::Result<String, String> {
        match self.last.get(index) {
            Some(Item::Passage(p)) => context(&self.home, p, around).map_err(|e| e.to_string()),
            Some(Item::Session(s)) => Ok(crate::sessions_view::detail(
                &self.home,
                &self.config,
                &s.name,
            )),
            None => Ok(String::new()),
        }
    }

    fn sessions(&mut self, series: Option<&str>, rehearse: bool) -> Vec<ac_tui::BrowseSession> {
        let f = crate::sessions_view::Filter {
            series: series.map(str::to_owned),
            rehearse,
            ..Default::default()
        };
        crate::sessions_view::list(&self.home, &self.config, &f)
            .unwrap_or_default()
            .into_iter()
            .map(|s| ac_tui::BrowseSession {
                length: s.length(),
                steps: s.steps(),
                name: s.name.clone(),
                date: s.date.clone(),
                series: s.series.clone(),
                status: s.status.clone(),
                title: s.title.clone(),
                rehearse: s.rehearse,
                path: s.dir.display().to_string(),
            })
            .collect()
    }

    fn session_detail(&mut self, name: &str) -> String {
        crate::sessions_view::detail(&self.home, &self.config, name)
    }

    fn session_page(&mut self, name: &str, what: &str) -> std::result::Result<String, String> {
        let dir = self
            .session(name)
            .map(|s| s.dir)
            .ok_or_else(|| format!("{name}: not found"))?;
        match what {
            "description" => crate::template_cmd::description(&self.home, &self.config, name)
                .map_err(|e| e.to_string()),
            "transcript" => std::fs::read_to_string(dir.join("derived/transcript.txt"))
                .map_err(|_| "no transcript yet: p runs post".to_owned()),
            _ => std::fs::read_to_string(dir.join("derived/index.md"))
                .map_err(|_| "no digest yet: p runs post".to_owned()),
        }
    }

    fn series(&mut self) -> Vec<ac_tui::BrowseSeries> {
        let state = State::load(&self.home.state_file()).unwrap_or_default();
        let current = state.series_current(&self.config).slug;
        state
            .series_list(&self.config)
            .into_iter()
            .map(|s| {
                let eps = Session::of_series(&self.home, &self.config, &state, &s.slug);
                let secs: f64 = eps
                    .iter()
                    .filter_map(|e| crate::sessions_view::duration(&e.dir))
                    .sum();
                ac_tui::BrowseSeries {
                    current: s.slug == current,
                    episodes: eps.len(),
                    length: ac_core::time::hms(secs),
                    next: s.next_episode,
                    slug: s.slug,
                    name: s.name,
                }
            })
            .collect()
    }

    fn warn(&mut self, action: &ac_tui::BrowseAction) -> String {
        use ac_tui::BrowseAction as A;
        let state = State::load(&self.home.state_file()).unwrap_or_default();
        match action {
            A::DeleteSession(name) => self.session(name).map_or_else(
                || format!("{name}: not found"),
                |s| crate::series_cmd::delete_warning(&s),
            ),
            A::PruneSeries { slug, drop } => match state.series_find(&self.config, slug) {
                Some(s) => {
                    crate::series_cmd::prune_warning(&self.home, &self.config, &state, &s, *drop)
                }
                None => format!("no series {slug}"),
            },
            _ => String::new(),
        }
    }

    fn act(&mut self, action: &ac_tui::BrowseAction) -> std::result::Result<String, String> {
        use ac_tui::BrowseAction as A;
        let state_path = self.home.state_file();
        let mut state = State::load(&state_path).map_err(|e| e.to_string())?;
        let reply = match action {
            A::DeleteSession(name) => {
                let s = self
                    .session(name)
                    .ok_or_else(|| format!("{name}: not found"))?;
                s.remove(&self.home, &self.config)
                    .map_err(|e| e.to_string())?;
                format!("deleted {name}")
            }
            A::UseSeries(slug) => {
                let s = state
                    .series_find(&self.config, slug)
                    .ok_or_else(|| format!("no series {slug}"))?;
                state.current_series = Some(s.slug.clone());
                state.save(&state_path).map_err(|e| e.to_string())?;
                format!("the next stream goes to {} ({})", s.slug, s.name)
            }
            A::NewSeries(name) => {
                let s = state.series_add(&self.config, name, None, None)?;
                state.current_series = Some(s.slug.clone());
                state.save(&state_path).map_err(|e| e.to_string())?;
                format!("series {} made and in use", s.slug)
            }
            A::PruneSeries { slug, drop } => {
                let n = Session::prune(&self.home, &self.config, slug, *drop)
                    .map_err(|e| e.to_string())?;
                format!("deleted {n} episodes of {slug}")
            }
        };
        crate::series_cmd::sync_library(&self.home, &self.config);
        Ok(reply)
    }

    fn cli(&self, args: &[String]) -> Vec<String> {
        let mut v = vec![
            "--home".to_owned(),
            self.home.root().display().to_string(),
            "--config".to_owned(),
            self.config_path.display().to_string(),
        ];
        v.extend_from_slice(args);
        v
    }
}
