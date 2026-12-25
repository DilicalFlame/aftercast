//! What the session list shows (`aftercast sessions` and the browser's Sessions tab): one
//! row per session with its series, status, length and how far the after-stream steps got,
//! and a detail text for one session.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use ac_core::Home;
use ac_core::config::Config;
use ac_core::session::Session;
use ac_core::state::State;
use ac_library::query::parse_when;
use chrono::Local;

use crate::error::{AppError, Result};

#[derive(Debug, Clone)]
pub struct SessionInfo {
    pub name: String,
    pub dir: PathBuf,
    pub episode: u32,
    pub series: String,
    pub series_name: String,
    pub status: String,
    pub date: String,
    pub title: String,
    pub video_id: String,
    pub duration_s: Option<f64>,
    pub processed: bool,
    pub has_suggestions: bool,
    pub rendered: bool,
    /// `derived/.stages.json`: stages done, and the first that failed.
    pub stages_done: usize,
    pub stage_failed: Option<String>,
    pub rehearse: bool,
}

impl SessionInfo {
    /// `post clips render`: how far the after-stream steps got.
    pub fn steps(&self) -> String {
        let mut done: Vec<&str> = [
            (self.processed, "post"),
            (self.has_suggestions, "clips"),
            (self.rendered, "render"),
        ]
        .iter()
        .filter(|(on, _)| *on)
        .map(|(_, l)| *l)
        .collect();
        if self.stage_failed.is_some() {
            done.push("FAILED");
        }
        done.join(" ")
    }

    pub fn length(&self) -> String {
        self.duration_s.map_or("-".into(), ac_core::time::hms)
    }
}

#[derive(Debug, Clone, Default)]
pub struct Filter {
    pub series: Option<String>,
    pub since: Option<String>,
    pub until: Option<String>,
    /// `created`, `live`, `ended`, `finalized` or `posted`.
    pub status: Option<String>,
    pub rehearse: bool,
}

/// The sessions passing `f`, newest first.
pub fn list(home: &Home, config: &Config, f: &Filter) -> Result<Vec<SessionInfo>> {
    let state = State::load(&home.state_file())?;
    let today = Local::now().date_naive();
    let day = |v: &Option<String>, what: &str| {
        v.as_deref()
            .map(|x| {
                parse_when(x, today).ok_or_else(|| {
                    AppError::Usage(format!("{what} {x:?}: use 2026-11-20, 7d, 2w, today"))
                })
            })
            .transpose()
    };
    let (since, until) = (day(&f.since, "--since")?, day(&f.until, "--until")?);
    let wanted = f
        .series
        .as_deref()
        .map(|a| {
            state
                .series_find(config, a)
                .ok_or_else(|| ac_core::Error::NoSeries(a.into()))
        })
        .transpose()?;
    let mut out = Vec::new();
    for s in Session::list(home, config).into_iter().rev() {
        let of = state.series_of(config, &s.meta.series);
        let created = s.meta.created_at.datetime().with_timezone(&Local);
        let status = serde_json::to_value(s.meta.status)
            .ok()
            .and_then(|v| v.as_str().map(str::to_owned))
            .unwrap_or_default();
        let wants_rehearse = wanted
            .as_ref()
            .is_some_and(|w| w.slug == ac_core::session::REHEARSE_SERIES);
        if (s.meta.is_rehearse() && !f.rehearse && !wants_rehearse)
            || wanted
                .as_ref()
                .is_some_and(|w| w.slug != of.slug && !(s.meta.is_rehearse() && wants_rehearse))
            || since.is_some_and(|d| created.date_naive() < d)
            || until.is_some_and(|d| created.date_naive() > d)
            || f.status.as_deref().is_some_and(|w| w != status)
        {
            continue;
        }
        out.push(info(
            &s,
            of.slug,
            of.name,
            status,
            created.format("%Y-%m-%d").to_string(),
        ));
    }
    Ok(out)
}

fn info(
    s: &Session,
    series: String,
    series_name: String,
    status: String,
    date: String,
) -> SessionInfo {
    let dir = &s.dir;
    let stages = stages(dir);
    SessionInfo {
        name: s.name(),
        dir: dir.clone(),
        episode: s.meta.episode,
        series,
        series_name,
        status,
        date,
        title: s.meta.title_at_start.clone().unwrap_or_default(),
        video_id: s.meta.video_id.clone(),
        duration_s: duration(dir),
        processed: dir.join("derived/index.md").exists(),
        has_suggestions: dir.join("ai/suggestions.json").exists(),
        rendered: dir.join("out").is_dir(),
        stages_done: stages
            .values()
            .filter(|v| v["status"] == "done" || v["status"] == "skipped")
            .count(),
        stage_failed: failed(dir),
        rehearse: s.meta.is_rehearse(),
    }
}

fn stages(dir: &Path) -> BTreeMap<String, serde_json::Value> {
    std::fs::read_to_string(dir.join("derived/.stages.json"))
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default()
}

/// The first of the after-stream steps that failed.
pub fn failed(dir: &Path) -> Option<String> {
    stages(dir)
        .into_iter()
        .find(|(_, v)| v["status"] == "failed")
        .map(|(k, _)| k)
}

pub fn duration(dir: &Path) -> Option<f64> {
    std::fs::read_to_string(dir.join("media/master.json"))
        .ok()
        .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
        .and_then(|m| m["duration_s"].as_f64())
}

pub fn dir_size(dir: &Path) -> u64 {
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

pub fn size(bytes: u64) -> String {
    match bytes {
        b if b >= 1 << 30 => format!("{:.1} GB", b as f64 / (1u64 << 30) as f64),
        b if b >= 1 << 20 => format!("{:.1} MB", b as f64 / (1u64 << 20) as f64),
        b => format!("{} KB", b >> 10),
    }
}

/// Everything about one session, as text.
pub fn detail(home: &Home, config: &Config, name: &str) -> String {
    let Ok(sessions) = list(
        home,
        config,
        &Filter {
            rehearse: true,
            ..Filter::default()
        },
    ) else {
        return String::new();
    };
    let Some(s) = sessions.into_iter().find(|s| s.name == name) else {
        return format!("{name}: not found");
    };
    let mut t = format!(
        "{}\n{}\n\nseries   {} (episode {})\nstatus   {}\nlength   {}\nvideo    https://youtu.be/{}\nfolder   {}\nsize     {}\n",
        s.title,
        s.name,
        s.series_name,
        s.episode,
        s.status,
        s.length(),
        s.video_id,
        s.dir.display(),
        size(dir_size(&s.dir)),
    );
    t.push_str(&format!(
        "\nafter the stream: {}\n",
        if s.steps().is_empty() {
            "nothing run yet (p runs post)".into()
        } else {
            s.steps()
        }
    ));
    if let Some(stage) = &s.stage_failed {
        t.push_str(&format!(
            "  stage {stage} failed; p resumes there (see derived/logs)\n"
        ));
    } else if s.stages_done > 0 {
        t.push_str(&format!("  {} pipeline stages done\n", s.stages_done));
    }
    let mut kinds: BTreeMap<String, usize> = BTreeMap::new();
    for p in ac_library::passages(&s.dir) {
        *kinds.entry(p.kind).or_default() += 1;
    }
    if !kinds.is_empty() {
        let list: Vec<String> = kinds.iter().map(|(k, n)| format!("{k} {n}")).collect();
        t.push_str(&format!("\nsearchable: {}\n", list.join(", ")));
    } else if s.processed {
        t.push_str("\nnothing searchable yet: run post again\n");
    }
    if let Ok(items) = std::fs::read_to_string(s.dir.join("ai/suggestions.json"))
        && let Ok(v) = serde_json::from_str::<serde_json::Value>(&items)
        && let Some(n) = v["items"].as_array().map(Vec::len)
    {
        t.push_str(&format!("clip suggestions: {n}\n"));
    }
    if let Ok(entries) = std::fs::read_dir(s.dir.join("out")) {
        let n = entries.flatten().count();
        t.push_str(&format!("rendered: {n} items in out/\n"));
    }
    t.push_str("\nEnter description  t transcript  i digest\n");
    t
}
