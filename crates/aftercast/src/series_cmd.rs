//! `aftercast series`, `aftercast rm` and `aftercast find`.

use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};

use ac_core::config::Config;
use ac_core::session::Session;
use ac_core::state::State;
use ac_core::{Home, exit};
use chrono::{Duration, Local, NaiveDate};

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
            let eps = Session::of_series(home, &config, &state, &s.slug);
            let bytes: u64 = eps.iter().map(|e| dir_size(&e.dir)).sum();
            println!(
                "WARNING: this deletes every episode of the series {:?}:",
                s.name
            );
            for e in &eps {
                println!(
                    "  {:<34} {}",
                    e.name(),
                    e.meta.title_at_start.as_deref().unwrap_or("")
                );
            }
            println!(
                "{} episodes, {} in all, deleted from disk (transcripts, keystrokes, renders, \
                 everything in the folders). This cannot be undone.",
                eps.len(),
                size(bytes)
            );
            println!("Numbering starts over at #1.");
            if drop && s.slug != ac_core::series::default_slug(&config) {
                println!("The series itself is forgotten too.");
            }
            println!("Videos on YouTube are NOT touched.");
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

fn sync_library(home: &Home, config: &Config) {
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

fn dir_size(dir: &Path) -> u64 {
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

fn size(bytes: u64) -> String {
    match bytes {
        b if b >= 1 << 30 => format!("{:.1} GB", b as f64 / (1u64 << 30) as f64),
        b if b >= 1 << 20 => format!("{:.1} MB", b as f64 / (1u64 << 20) as f64),
        b => format!("{} KB", b >> 10),
    }
}

/// `2026-11-20`, `today`, `yesterday`, `7d` or `2w` (that long ago), as a local date.
pub fn parse_when(text: &str, today: NaiveDate) -> Option<NaiveDate> {
    let t = text.trim().to_lowercase();
    match t.as_str() {
        "today" => return Some(today),
        "yesterday" => return today.pred_opt(),
        _ => {}
    }
    if let Ok(d) = NaiveDate::parse_from_str(&t, "%Y-%m-%d") {
        return Some(d);
    }
    let n: i64 = t.get(..t.len().checked_sub(1)?)?.parse().ok()?;
    match t.chars().last()? {
        'd' => Some(today - Duration::days(n)),
        'w' => Some(today - Duration::weeks(n)),
        'm' => Some(today - Duration::days(30 * n)),
        _ => None,
    }
}

/// How well `query` matches `hay`, or none. Every word must match: as a part of the text
/// (best) or as letters in order (`rstprs` finds "rust parser").
pub fn fuzzy(query: &str, hay: &str) -> Option<i32> {
    let hay = hay.to_lowercase();
    let mut score = 0;
    for word in query.to_lowercase().split_whitespace() {
        if let Some(at) = hay.find(word) {
            let starts_word = at == 0 || !hay[..at].ends_with(|c: char| c.is_alphanumeric());
            score += 100 + if starts_word { 20 } else { 0 };
            continue;
        }
        let mut letters = hay.chars().enumerate();
        let mut last = None;
        let mut gaps = 0;
        for c in word.chars() {
            let (i, _) = letters.find(|(_, h)| *h == c)?;
            if let Some(l) = last {
                gaps += i - l - 1;
            }
            last = Some(i);
        }
        score += 50 - gaps.min(40) as i32;
    }
    Some(score)
}

pub struct FindOptions {
    pub query: Option<String>,
    pub series: Option<String>,
    pub since: Option<String>,
    pub until: Option<String>,
    pub text: bool,
    pub semantic: bool,
    pub limit: usize,
    pub json: bool,
}

pub fn find(home: &Home, config_path: &Path, o: FindOptions) -> Result<u8> {
    let config = Config::load(config_path)?;
    let state = State::load(&home.state_file())?;
    let today = Local::now().date_naive();
    let when = |v: &Option<String>, what: &str| -> Result<Option<NaiveDate>> {
        v.as_deref()
            .map(|s| {
                parse_when(s, today).ok_or_else(|| {
                    usage(format!(
                        "{what} {s:?}: use 2026-11-20, 7d, 2w, today or yesterday"
                    ))
                })
            })
            .transpose()
    };
    let (since, until) = (when(&o.since, "--since")?, when(&o.until, "--until")?);
    let series = o
        .series
        .as_deref()
        .map(|a| {
            state
                .series_find(&config, a)
                .ok_or_else(|| ac_core::Error::NoSeries(a.into()))
        })
        .transpose()?;
    let query = o.query.as_deref().map(str::trim).filter(|q| !q.is_empty());

    let mut found: Vec<(i32, Session, String)> = Vec::new();
    for s in Session::list(home, &config) {
        let of = state.series_of(&config, &s.meta.series);
        let date = s
            .meta
            .created_at
            .datetime()
            .with_timezone(&Local)
            .date_naive();
        if series.as_ref().is_some_and(|x| x.slug != of.slug)
            || since.is_some_and(|d| date < d)
            || until.is_some_and(|d| date > d)
        {
            continue;
        }
        let hay = format!(
            "{} {} {} {} {}",
            s.meta.title_at_start.as_deref().unwrap_or(""),
            s.name(),
            of.name,
            of.short,
            date
        );
        let score = match query {
            Some(q) => match fuzzy(q, &hay) {
                Some(sc) => sc,
                None => continue,
            },
            None => 0,
        };
        found.push((score, s, of.slug));
    }
    found.sort_by(|a, b| b.0.cmp(&a.0).then(b.1.name().cmp(&a.1.name())));
    found.truncate(o.limit);

    let mut hits = Vec::new();
    let mut meaning = Vec::new();
    if o.semantic {
        let Some(q) = query else {
            return Err(usage("--semantic needs words to look for"));
        };
        let mut lib = ac_library::Library::open(home).map_err(AppError::Usage)?;
        lib.sync(home, &config).map_err(AppError::Usage)?;
        if lib.vector_count() == 0 {
            return Err(usage(
                "no vectors yet: sessions need a transcript (`aftercast post`), then `aftercast library embed`",
            ));
        }
        let allowed: std::collections::HashSet<String> = Session::list(home, &config)
            .into_iter()
            .filter(|s| {
                let date = s
                    .meta
                    .created_at
                    .datetime()
                    .with_timezone(&Local)
                    .date_naive();
                series
                    .as_ref()
                    .is_none_or(|x| state.series_of(&config, &s.meta.series).slug == x.slug)
                    && since.is_none_or(|d| date >= d)
                    && until.is_none_or(|d| date <= d)
            })
            .map(|s| s.name())
            .collect();
        let v = crate::semantic::embed(home, &config, &[q.to_owned()])?;
        meaning = lib
            .semantic(&v[0], Some(&allowed), o.limit)
            .map_err(AppError::Usage)?;
        let stale = Session::list(home, &config)
            .iter()
            .filter(|s| lib.vectors_stale(&s.dir) && !ac_library::chunks(&s.dir).is_empty())
            .count();
        if stale > 0 {
            eprintln!(
                "note: {stale} sessions have no (current) vectors; `aftercast library embed` adds them"
            );
        }
    }
    if let (true, Some(q)) = (o.text, query) {
        let mut lib = ac_library::Library::open(home).map_err(AppError::Usage)?;
        lib.sync(home, &config).map_err(AppError::Usage)?;
        let allowed: std::collections::HashSet<String> = Session::list(home, &config)
            .into_iter()
            .filter(|s| {
                let date = s
                    .meta
                    .created_at
                    .datetime()
                    .with_timezone(&Local)
                    .date_naive();
                series
                    .as_ref()
                    .is_none_or(|x| state.series_of(&config, &s.meta.series).slug == x.slug)
                    && since.is_none_or(|d| date >= d)
                    && until.is_none_or(|d| date <= d)
            })
            .map(|s| s.name())
            .collect();
        hits = lib
            .search(q, None, o.limit * 5)
            .map_err(AppError::Usage)?
            .into_iter()
            .filter(|h| allowed.contains(&h.session))
            .take(o.limit)
            .collect();
    }

    if o.json {
        let sessions: Vec<_> = found
            .iter()
            .map(|(_, s, slug)| {
                serde_json::json!({
                    "name": s.name(), "series": slug, "episode": s.meta.episode,
                    "title": s.meta.title_at_start, "created_at": s.meta.created_at,
                    "path": s.dir,
                })
            })
            .collect();
        let hits: Vec<_> = hits
            .iter()
            .map(|h| serde_json::json!({"session": h.session, "start": h.start, "text": h.text}))
            .collect();
        let meaning: Vec<_> = meaning
            .iter()
            .map(|h| {
                serde_json::json!({
                    "session": h.session, "start": h.start, "end": h.end,
                    "text": h.text, "score": h.score,
                })
            })
            .collect();
        println!(
            "{}",
            serde_json::to_string_pretty(&serde_json::json!({
                "sessions": sessions, "transcript": hits, "semantic": meaning,
            }))
            .unwrap_or_default()
        );
        return Ok(exit::OK);
    }
    if o.semantic {
        // By meaning the passages are the answer; name matches would only be noise.
        if meaning.is_empty() {
            println!("nothing close in meaning");
        }
        for h in meaning {
            println!(
                "{:.2}  {}  {}  {}",
                h.score,
                h.session,
                ac_core::time::hms(h.start),
                h.text
            );
        }
        return Ok(exit::OK);
    }
    if found.is_empty() {
        println!("no matching sessions");
    }
    for (_, s, slug) in &found {
        let date = s
            .meta
            .created_at
            .datetime()
            .with_timezone(&Local)
            .format("%Y-%m-%d");
        println!(
            "{date}  {:<34} {:<12} {}",
            s.name(),
            slug,
            s.meta.title_at_start.as_deref().unwrap_or("")
        );
    }
    if !hits.is_empty() {
        println!("\ntranscript:");
    }
    for h in hits {
        println!(
            "  {}  {}  {}",
            h.session,
            ac_core::time::hms(h.start),
            h.text
        );
    }
    Ok(exit::OK)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_and_fuzzy() {
        let today = NaiveDate::from_ymd_opt(2026, 11, 24).unwrap();
        let d = |s| parse_when(s, today).map(|d| d.to_string());
        assert_eq!(d("7d").as_deref(), Some("2026-11-17"));
        assert_eq!(d("2w").as_deref(), Some("2026-11-10"));
        assert_eq!(d("yesterday").as_deref(), Some("2026-11-23"));
        assert_eq!(d("2026-01-02").as_deref(), Some("2026-01-02"));
        assert_eq!(d("soon"), None);
        assert!(fuzzy("rust parser", "IDD #004 Writing a Rust parser").is_some());
        assert!(fuzzy("rstprs", "writing a rust parser").is_some());
        assert!(fuzzy("python", "writing a rust parser").is_none());
        assert!(fuzzy("parser", "parser").unwrap() > fuzzy("prsr", "parser").unwrap());
    }
}
