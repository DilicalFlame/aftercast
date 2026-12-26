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

struct Browse {
    home: Home,
    config_path: PathBuf,
    config: Config,
}

use crate::browse::{
    Action as A, CommandRow as BrowseCommand, Item as I, Query as BrowseQuery, Run as R,
    Scope as BrowseScope,
};

impl Browse {
    fn session(&self, name: &str) -> Option<Session> {
        Session::list(&self.home, &self.config)
            .into_iter()
            .find(|s| s.name() == name)
    }

    fn infos(&self, f: &crate::sessions_view::Filter) -> Vec<crate::sessions_view::SessionInfo> {
        crate::sessions_view::list(&self.home, &self.config, f).unwrap_or_default()
    }

    fn row(s: &crate::sessions_view::SessionInfo) -> crate::browse::SessionRow {
        crate::browse::SessionRow {
            length: s.length(),
            steps: s.steps(),
            name: s.name.clone(),
            date: s.date.clone(),
            series: s.series.clone(),
            status: s.status.clone(),
            title: s.title.clone(),
            rehearse: s.rehearse,
            path: s.dir.display().to_string(),
        }
    }

    fn series_rows(&self) -> Vec<crate::browse::SeriesRow> {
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
                crate::browse::SeriesRow {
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

    /// The actions that make sense for `target` (or the library as a whole).
    fn actions(&self, target: Option<&I>) -> Vec<BrowseCommand> {
        let cmd = |title: &str, detail: &str, run: R| BrowseCommand {
            title: title.into(),
            detail: detail.into(),
            run,
        };
        let mut out = Vec::new();
        let session = match target {
            Some(I::Session(s)) => Some(s.name.clone()),
            Some(I::Hit(h)) => Some(h.session.clone()),
            _ => None,
        };
        if let Some(I::Hit(_)) = target {
            out.push(cmd(
                "Read around the hit",
                "the passages near it, in the pager",
                R::Page("hit".into()),
            ));
        }
        if let Some(name) = &session {
            let path = self
                .session(name)
                .map(|s| s.dir.display().to_string())
                .unwrap_or_default();
            let series = self
                .infos(&crate::sessions_view::Filter {
                    rehearse: true,
                    ..Default::default()
                })
                .into_iter()
                .find(|i| i.name == *name)
                .map(|i| i.series);
            out.push(cmd(
                "Read the description",
                "as YouTube will show it",
                R::Page("description".into()),
            ));
            out.push(cmd(
                "Read the transcript",
                "everything said",
                R::Page("transcript".into()),
            ));
            out.push(cmd(
                "Read the digest",
                "derived/index.md, what Claude reads first",
                R::Page("digest".into()),
            ));
            out.push(cmd(
                "Run post",
                "transcript, frames, screen text, digest, search index",
                R::External(vec!["post".into(), name.clone()]),
            ));
            out.push(cmd(
                "Render the clips",
                "the suggested clips, shorts and topic videos",
                R::External(vec!["render".into(), name.clone()]),
            ));
            out.push(cmd(
                "Make search vectors",
                "so it can be found by meaning",
                R::External(vec![
                    "library".into(),
                    "embed".into(),
                    "--session".into(),
                    name.clone(),
                ]),
            ));
            out.push(cmd("Open the folder", &path, R::Folder(path.clone())));
            if let Some(slug) = series {
                out.push(cmd(
                    "Use its series for the next stream",
                    &slug,
                    R::Do(A::UseSeries(slug.clone())),
                ));
            }
            out.push(cmd(
                "Delete this session",
                "its folder, with a warning first",
                R::Ask(A::DeleteSession(name.clone())),
            ));
        }
        if let Some(I::Series(s)) = target {
            out.push(cmd(
                "Use for the next stream",
                &s.slug,
                R::Do(A::UseSeries(s.slug.clone())),
            ));
            out.push(cmd(
                "Delete all its episodes",
                "numbering starts over; type its name to confirm",
                R::Ask(A::PruneSeries {
                    slug: s.slug.clone(),
                    drop: false,
                }),
            ));
            out.push(cmd(
                "Delete the episodes and forget the series",
                "type its name to confirm",
                R::Ask(A::PruneSeries {
                    slug: s.slug.clone(),
                    drop: true,
                }),
            ));
        }
        out.push(cmd(
            "New series",
            "make one and use it for the next stream",
            R::NewSeries,
        ));
        if session.is_none() && !matches!(target, Some(I::Series(_))) {
            for s in self.series_rows() {
                out.push(cmd(
                    &format!("Use series {}", s.slug),
                    &s.name,
                    R::Do(A::UseSeries(s.slug.clone())),
                ));
            }
        }
        out
    }
}

impl crate::browse::Backend for Browse {
    fn search(
        &mut self,
        q: &BrowseQuery,
        deep: bool,
        target: Option<&I>,
    ) -> std::result::Result<crate::browse::Outcome, String> {
        let day = |k: &str| q.filter(k).map(str::to_owned);
        let mut out = crate::browse::Outcome::default();
        match q.scope {
            BrowseScope::Everything => {
                let mode = match q.filter("by") {
                    Some("words") => Mode::Words,
                    Some("meaning") => Mode::Meaning,
                    Some("all") => Mode::All,
                    _ if deep => Mode::All,
                    _ => Mode::Fast,
                };
                let r = search(
                    &self.home,
                    &self.config,
                    &Search {
                        query: q.text.clone(),
                        series: day("series"),
                        since: day("since"),
                        until: day("until"),
                        kinds: q
                            .filter("kind")
                            .map(|k| k.split(',').map(str::to_owned).collect())
                            .unwrap_or_default(),
                        mode,
                        limit: 60,
                        session: day("in"),
                        rehearse: q.filter("rehearse").is_some(),
                        no_sync: true,
                    },
                )
                .map_err(|e| e.to_string())?;
                out.notes = r.notes;
                let all = self.infos(&crate::sessions_view::Filter {
                    rehearse: true,
                    ..Default::default()
                });
                for s in r.sessions {
                    if let Some(i) = all.iter().find(|i| i.name == s.name) {
                        out.items.push(I::Session(Self::row(i)));
                    }
                }
                for p in r.passages {
                    out.items.push(I::Hit(crate::browse::Row {
                        kind: p.kind.clone(),
                        session: p.session.clone(),
                        when: ac_core::time::hms(p.start),
                        who: p.who.clone(),
                        text: p.text.clone(),
                        how: how(&p).into(),
                    }));
                }
            }
            BrowseScope::Sessions => {
                let f = crate::sessions_view::Filter {
                    series: day("series"),
                    since: day("since"),
                    until: day("until"),
                    status: day("status"),
                    rehearse: q.filter("rehearse").is_some(),
                };
                let mut infos = crate::sessions_view::list(&self.home, &self.config, &f)
                    .map_err(|e| e.to_string())?;
                if let Some(steps) = q.filter("steps") {
                    infos.retain(|i| match steps {
                        "none" => i.steps().is_empty(),
                        "post" => i.processed,
                        "clips" => i.has_suggestions,
                        "render" => i.rendered,
                        "failed" => i.stage_failed.is_some(),
                        _ => true,
                    });
                }
                if !q.text.is_empty() {
                    let mut scored: Vec<_> = infos
                        .into_iter()
                        .filter_map(|i| {
                            let hay =
                                format!("{} {} {} {}", i.title, i.name, i.series_name, i.series);
                            fuzzy(&q.text, &hay).map(|sc| (sc, i))
                        })
                        .collect();
                    scored.sort_by(|a, b| b.0.cmp(&a.0));
                    infos = scored.into_iter().map(|(_, i)| i).collect();
                }
                match q.filter("sort") {
                    Some("length") => infos.sort_by(|a, b| {
                        b.duration_s
                            .unwrap_or(0.0)
                            .total_cmp(&a.duration_s.unwrap_or(0.0))
                    }),
                    Some("name") => infos.sort_by(|a, b| a.name.cmp(&b.name)),
                    _ => {}
                }
                out.items = infos.iter().map(|i| I::Session(Self::row(i))).collect();
            }
            BrowseScope::Series => {
                out.items = self
                    .series_rows()
                    .into_iter()
                    .filter(|s| {
                        q.text.is_empty()
                            || fuzzy(&q.text, &format!("{} {}", s.slug, s.name)).is_some()
                    })
                    .map(I::Series)
                    .collect();
            }
            BrowseScope::Actions => {
                let mut scored: Vec<(i32, BrowseCommand)> = self
                    .actions(target)
                    .into_iter()
                    .filter_map(|c| {
                        if q.text.is_empty() {
                            return Some((0, c));
                        }
                        // The title counts for more than the words around it.
                        let sc = fuzzy(&q.text, &c.title)
                            .map(|s| s + 100)
                            .or_else(|| fuzzy(&q.text, &c.detail))?;
                        Some((sc, c))
                    })
                    .collect();
                scored.sort_by(|a, b| b.0.cmp(&a.0));
                out.items = scored.into_iter().map(|(_, c)| I::Command(c)).collect();
            }
        }
        Ok(out)
    }

    fn preview(&mut self, item: &I) -> String {
        match item {
            I::Hit(h) => ac_library::Library::open(&self.home)
                .ok()
                .and_then(|lib| lib.session_passages(&h.session).ok())
                .map_or_else(String::new, |all| {
                    let at = all
                        .iter()
                        .position(|p| {
                            p.kind == h.kind
                                && ac_core::time::hms(p.start) == h.when
                                && p.text == h.text
                        })
                        .unwrap_or(0);
                    let hit = &all.get(at).cloned();
                    match hit {
                        Some(f) => context(&self.home, f, 2).unwrap_or_default(),
                        None => String::new(),
                    }
                }),
            I::Session(s) => crate::sessions_view::detail(&self.home, &self.config, &s.name),
            I::Series(s) => {
                let state = State::load(&self.home.state_file()).unwrap_or_default();
                let mut t = format!(
                    "{}\n\nslug     {}\nepisodes {}\nlength   {}\nnext     #{}\n",
                    s.name, s.slug, s.episodes, s.length, s.next
                );
                if s.current {
                    t.push_str("\nthe next stream goes here\n");
                }
                t.push('\n');
                for e in Session::of_series(&self.home, &self.config, &state, &s.slug)
                    .iter()
                    .rev()
                    .take(14)
                {
                    t.push_str(&format!(
                        "{}  {}\n",
                        short_name(&e.name()),
                        e.meta.title_at_start.as_deref().unwrap_or("")
                    ));
                }
                t
            }
            I::Command(c) => format!("{}\n\n{}\n\nEnter runs it.", c.title, c.detail),
            I::Menu(_) => String::new(),
        }
    }

    fn page(&mut self, item: &I, what: &str) -> std::result::Result<String, String> {
        let name = match item {
            I::Session(s) => s.name.clone(),
            I::Hit(h) => h.session.clone(),
            _ => return Err("nothing to read here".into()),
        };
        if what == "hit" {
            let I::Hit(h) = item else {
                return Err("not a hit".into());
            };
            let lib = Library::open(&self.home).map_err(|e| e.to_string())?;
            let all = lib.session_passages(&name)?;
            let f = all
                .into_iter()
                .find(|p| {
                    p.kind == h.kind && ac_core::time::hms(p.start) == h.when && p.text == h.text
                })
                .ok_or("the hit is gone; search again")?;
            return context(&self.home, &f, 40).map_err(|e| e.to_string());
        }
        let dir = self
            .session(&name)
            .map(|s| s.dir)
            .ok_or_else(|| format!("{name}: not found"))?;
        match what {
            "description" => crate::template_cmd::description(&self.home, &self.config, &name)
                .map_err(|e| e.to_string()),
            "transcript" => std::fs::read_to_string(dir.join("derived/transcript.txt"))
                .map_err(|_| "no transcript yet: run post".to_owned()),
            _ => std::fs::read_to_string(dir.join("derived/index.md"))
                .map_err(|_| "no digest yet: run post".to_owned()),
        }
    }

    fn values(&mut self, key: &str, prefix: &str) -> Vec<crate::browse::Suggestion> {
        let p = prefix.to_lowercase();
        match key {
            "series" => self
                .series_rows()
                .into_iter()
                .filter(|s| s.slug.starts_with(&p) || s.name.to_lowercase().starts_with(&p))
                .map(|s| crate::browse::Suggestion {
                    detail: format!("{} episodes, {}", s.episodes, s.name),
                    value: s.slug,
                })
                .collect(),
            "in" => self
                .infos(&crate::sessions_view::Filter {
                    rehearse: true,
                    ..Default::default()
                })
                .into_iter()
                .filter(|s| s.name.to_lowercase().contains(&p))
                .take(10)
                .map(|s| crate::browse::Suggestion {
                    detail: s.title,
                    value: s.name,
                })
                .collect(),
            _ => Vec::new(),
        }
    }

    fn totals(&mut self) -> crate::browse::Totals {
        let series = self.series_rows();
        crate::browse::Totals {
            episodes: series.iter().map(|s| s.episodes).sum(),
            series: series.len(),
            next: series
                .iter()
                .find(|s| s.current)
                .map(|s| (s.name.clone(), s.next)),
        }
    }

    fn warn(&mut self, action: &A) -> String {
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

    fn act(&mut self, action: &A) -> std::result::Result<String, String> {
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

/// `2026-11-19_ep042` as `11-19_ep042`.
fn short_name(name: &str) -> &str {
    name.get(5..).unwrap_or(name)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::browse::Backend;

    #[test]
    fn the_browser_backend_lists_sessions_series_hits_and_actions() {
        let tmp = tempfile::tempdir().unwrap();
        let home = Home::new(tmp.path());
        home.init().unwrap();
        let dir = tmp.path().join("sessions/2026/2026-11-19_ep001");
        std::fs::create_dir_all(dir.join("derived")).unwrap();
        std::fs::write(
            dir.join("session.toml"),
            "schema_version = 1\nid = \"01JD3K8Z9Q4V6M2T7X1B5N0C8R\"\nepisode = 1\nseries = \"idd\"\nplatform = \"youtube\"\nvideo_id = \"abcdefghijk\"\ntitle_at_start = \"Writing a Rust parser\"\ncreated_at = \"2026-11-19T09:30:00Z\"\nstatus = \"posted\"\n\n[anchors]\nvod_offset_ms = 0\n",
        )
        .unwrap();
        std::fs::write(
            dir.join("derived/words.json"),
            r#"{"segments":[{"start":10.0,"end":14.0,"text":"now the borrow checker complains"}]}"#,
        )
        .unwrap();
        std::fs::write(
            dir.join("derived/passages.jsonl"),
            "{\"kind\":\"chat\",\"start\":12.0,\"end\":12.0,\"who\":\"@v\",\"text\":\"borrow checker again\"}\n",
        )
        .unwrap();
        let config = Config::default();
        let mut lib = Library::open(&home).unwrap();
        lib.sync(&home, &config).unwrap();
        let mut app = Browse {
            home: home.clone(),
            config_path: tmp.path().join("aftercast.toml"),
            config,
        };
        let q = |s: &str| crate::browse::Query::parse(s);

        // Everything: the session by name, and both passages by words.
        let r = app.search(&q("borrow"), false, None).unwrap();
        let kinds: Vec<&str> = r
            .items
            .iter()
            .map(|i| match i {
                I::Hit(h) => h.kind.as_str(),
                I::Session(_) => "session",
                _ => "?",
            })
            .collect();
        assert_eq!(
            kinds.iter().filter(|k| **k != "session").count(),
            2,
            "{kinds:?}"
        );
        let r = app.search(&q("borrow kind:chat"), false, None).unwrap();
        assert_eq!(r.items.len(), 1);
        assert!(
            app.search(&q("borrow since:2027-01-01"), false, None)
                .unwrap()
                .items
                .is_empty()
        );

        // Sessions with their own filters.
        assert_eq!(
            app.search(&q("@ status:posted"), false, None)
                .unwrap()
                .items
                .len(),
            1
        );
        assert!(
            app.search(&q("@ status:live"), false, None)
                .unwrap()
                .items
                .is_empty()
        );
        assert_eq!(
            app.search(&q("@ steps:none rust"), false, None)
                .unwrap()
                .items
                .len(),
            1
        );

        // Series, values for completion, totals.
        assert_eq!(app.search(&q("#"), false, None).unwrap().items.len(), 1);
        assert_eq!(app.values("series", "i")[0].value, "idd");
        assert_eq!(app.values("in", "ep001")[0].value, "2026-11-19_ep001");
        assert_eq!(app.totals().episodes, 1);

        // Actions for a session include delete (which asks) and reading.
        let session = app.search(&q("@"), false, None).unwrap().items.remove(0);
        let acts = app.search(&q(">"), false, Some(&session)).unwrap();
        let titles: Vec<String> = acts
            .items
            .iter()
            .filter_map(|i| {
                if let I::Command(c) = i {
                    Some(c.title.clone())
                } else {
                    None
                }
            })
            .collect();
        assert!(
            titles.iter().any(|t| t == "Run post")
                && titles.iter().any(|t| t.starts_with("Delete")),
            "{titles:?}"
        );
        let narrowed = app.search(&q("> delete"), false, Some(&session)).unwrap();
        assert!(matches!(&narrowed.items[0], I::Command(c) if c.title.starts_with("Delete")));
    }
}
