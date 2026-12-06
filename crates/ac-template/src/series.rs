//! What a series adds to templates: its names, its `vars.toml`, and the files copied into
//! each new session (`session/`). Lookup is always the series' own folder first, then the
//! shared `templates/` (docs/templates.md).

use std::fs;
use std::path::{Path, PathBuf};

use ac_core::Home;
use ac_core::config::Config;
use ac_core::session::SessionMeta;
use ac_core::session_state::SessionState;
use ac_core::state::State;
use ac_core::time::Timestamp;
use serde_json::{Value, json};

use crate::{ContextInput, Renderer, context};

/// A session's series as templates see it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SeriesCtx {
    pub slug: String,
    pub name: String,
    pub short: String,
    /// `templates/<slug>/vars.toml`, merged over `[vars]`.
    pub vars: Option<Value>,
}

/// The series a session belongs to (`session_series` is `session.toml`'s `series`).
pub fn series_ctx(home: &Home, config: &Config, session_series: &str) -> SeriesCtx {
    let state = State::load(&home.state_file()).unwrap_or_default();
    let s = state.series_of(config, session_series);
    let path = templates_dir(home, config).join(&s.slug).join("vars.toml");
    // A broken vars.toml gives no vars here; `aftercast template check` reports it.
    let vars = fs::read_to_string(&path)
        .ok()
        .and_then(|text| toml::from_str::<toml::Table>(&text).ok())
        .and_then(|t| serde_json::to_value(t).ok());
    SeriesCtx {
        slug: s.slug,
        name: s.name,
        short: s.short,
        vars,
    }
}

/// Why `templates/<slug>/vars.toml` cannot be read, if it is there and broken.
pub fn vars_error(home: &Home, config: &Config, slug: &str) -> Option<String> {
    let text = fs::read_to_string(templates_dir(home, config).join(slug).join("vars.toml")).ok()?;
    toml::from_str::<toml::Table>(&text)
        .err()
        .map(|e| e.to_string())
}

pub fn templates_dir(home: &Home, config: &Config) -> PathBuf {
    home.path(&config.paths.templates)
}

/// `over` on top of `base`: tables merge key by key, anything else is replaced.
pub fn merge(base: &mut Value, over: &Value) {
    match (base, over) {
        (Value::Object(b), Value::Object(o)) => {
            for (k, v) in o {
                merge(b.entry(k.clone()).or_insert(Value::Null), v);
            }
        }
        (b, o) => *b = o.clone(),
    }
}

/// Every file under `dir`, as `/`-separated paths relative to it, sorted.
pub fn walk(dir: &Path) -> Vec<String> {
    fn go(root: &Path, dir: &Path, out: &mut Vec<String>) {
        for e in fs::read_dir(dir).into_iter().flatten().flatten() {
            let p = e.path();
            if p.is_dir() {
                go(root, &p, out);
            } else if let Ok(rel) = p.strip_prefix(root) {
                out.push(
                    rel.components()
                        .map(|c| c.as_os_str().to_string_lossy().into_owned())
                        .collect::<Vec<_>>()
                        .join("/"),
                );
            }
        }
    }
    let mut out = Vec::new();
    go(dir, dir, &mut out);
    out.sort();
    out
}

/// Copies the files of `templates/session/` and `templates/<slug>/session/` (the series
/// wins on the same name) into a new session folder. A file ending in `.j2` is rendered
/// first and saved without the suffix. Existing files are never touched. Returns the files
/// written, relative to the session folder.
pub fn seed_files(
    home: &Home,
    config: &Config,
    session_dir: &Path,
    meta: &SessionMeta,
    series: &SeriesCtx,
) -> Result<Vec<String>, String> {
    let templates = templates_dir(home, config);
    let mut sources: Vec<(String, PathBuf)> = Vec::new();
    for root in [
        templates.join("session"),
        templates.join(&series.slug).join("session"),
    ] {
        for rel in walk(&root) {
            sources.retain(|(r, _)| *r != rel);
            sources.push((rel.clone(), root.join(&rel)));
        }
    }
    sources.sort();
    let renderer = Renderer::for_series(&templates, Some(&series.slug));
    let (ctx, _) = context(&ContextInput {
        config,
        meta,
        state: &SessionState::default(),
        now: meta.created_at,
        series: Some(series),
    });
    let mut written = Vec::new();
    for (rel, src) in sources {
        let (dest_rel, render) = match rel.strip_suffix(".j2") {
            Some(plain) => (plain.to_owned(), true),
            None => (rel.clone(), false),
        };
        let dest = session_dir.join(&dest_rel);
        if dest.exists() {
            continue;
        }
        if let Some(parent) = dest.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
        }
        if render {
            let text = fs::read_to_string(&src).map_err(|e| format!("{}: {e}", src.display()))?;
            let out = renderer
                .render_str(&format!("session/{rel}"), &text, &ctx)
                .map_err(|e| e.to_string())?;
            fs::write(&dest, out).map_err(|e| format!("{}: {e}", dest.display()))?;
        } else {
            fs::copy(&src, &dest).map_err(|e| format!("{}: {e}", src.display()))?;
        }
        written.push(dest_rel);
    }
    Ok(written)
}

/// A made-up session in `series`, for trying a template without a real one: episode 1,
/// today, a quest, three chapters and an answered question.
pub fn sample_context(config: &Config, series: &SeriesCtx, now: Timestamp) -> Value {
    sample_context_for(config, series, 1, now)
}

/// A made-up session in `series` with a given episode number, for trying a template or
/// previewing the next session when no previous session exists.
pub fn sample_context_for(
    config: &Config,
    series: &SeriesCtx,
    episode: u32,
    now: Timestamp,
) -> Value {
    let meta = SessionMeta {
        schema_version: 1,
        id: "sample".into(),
        episode,
        series: series.slug.clone(),
        platform: "youtube".into(),
        video_id: "sampleVideo".into(),
        live_chat_id: None,
        title_at_start: Some("Sample stream title".into()),
        language: None,
        whisper_model: None,
        created_at: now,
        status: ac_core::session::Status::Live,
        anchors: ac_core::session::Anchors {
            session_start_wall: Some(now),
            yt_actual_start: Some(now),
            ..Default::default()
        },
    };
    let (mut ctx, _) = context(&ContextInput {
        config,
        meta: &meta,
        state: &SessionState::default(),
        now,
        series: Some(series),
    });
    let chapters = [
        (0.0, "Intro"),
        (750.0, "Setting up the project"),
        (2710.0, "The first bug"),
    ];
    ctx["quest"] = json!({ "title": "Sample quest", "id": null, "source": "manual" });
    ctx["chapters"] = chapters
        .iter()
        .map(|(t, title)| {
            json!({
                "ts": ac_core::time::chapter_ts(*t, false), "title": title,
                "vod_t": t, "kind": "checkpoint",
            })
        })
        .collect();
    ctx["chapters_block"] = chapters
        .iter()
        .map(|(t, title)| format!("{} {title}", ac_core::time::chapter_ts(*t, false)))
        .collect::<Vec<_>>()
        .join("\n")
        .into();
    ctx["questions_answered"] =
        json!([{ "author": "viewer", "text": "Why Rust over Go?", "ts": "12:30" }]);
    ctx
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vars_merge_by_key() {
        let mut base = json!({ "tagline": "a", "support": { "kofi": "k", "upi": "u" } });
        merge(
            &mut base,
            &json!({ "tagline": "b", "support": { "kofi": "k2" }, "new": 1 }),
        );
        assert_eq!(
            base,
            json!({ "tagline": "b", "support": { "kofi": "k2", "upi": "u" }, "new": 1 })
        );
    }

    #[test]
    fn series_folder_wins_and_seed_files_render() {
        let tmp = tempfile::tempdir().unwrap();
        let home = Home::new(tmp.path());
        home.init().unwrap();
        let config = Config::default();
        let t = home.join("templates");
        fs::create_dir_all(t.join("session")).unwrap();
        fs::create_dir_all(t.join("idd/session")).unwrap();
        fs::write(t.join("session/notes.md.j2"), "shared {{ channel.short }}").unwrap();
        fs::write(t.join("session/todo.md"), "- [ ] {{ untouched }}").unwrap();
        fs::write(
            t.join("idd/session/notes.md.j2"),
            "idd #{{ stream.episode }} {{ vars.tagline }}",
        )
        .unwrap();
        fs::write(t.join("idd/vars.toml"), "tagline = \"mine\"").unwrap();
        fs::write(t.join("partials/links.md"), "shared links").unwrap();

        let series = series_ctx(&home, &config, "");
        assert_eq!(series.slug, "idd");
        assert_eq!(series.vars, Some(json!({ "tagline": "mine" })));

        let now: Timestamp = "2026-11-24T10:00:00Z".parse().unwrap();
        let ctx = sample_context(&config, &series, now);
        assert_eq!(ctx["vars"]["tagline"], "mine");
        assert_eq!(ctx["channel"]["short"], "IDD");

        let dir = tmp.path().join("s");
        fs::create_dir_all(&dir).unwrap();
        let meta = sample_meta(now);
        let written = seed_files(&home, &config, &dir, &meta, &series).unwrap();
        assert_eq!(written, ["notes.md", "todo.md"]);
        assert_eq!(
            fs::read_to_string(dir.join("notes.md")).unwrap(),
            "idd #1 mine"
        );
        assert_eq!(
            fs::read_to_string(dir.join("todo.md")).unwrap(),
            "- [ ] {{ untouched }}"
        );
        assert!(
            seed_files(&home, &config, &dir, &meta, &series)
                .unwrap()
                .is_empty()
        );

        // The series' own partial wins in includes.
        fs::create_dir_all(t.join("idd/partials")).unwrap();
        fs::write(t.join("idd/partials/links.md"), "idd links").unwrap();
        let r = Renderer::for_series(&t, Some("idd"));
        let out = r
            .render_str("x", "{% include 'partials/links.md' %}", &json!({}))
            .unwrap();
        assert_eq!(out, "idd links");
        let out = Renderer::new(&t)
            .render_str("x", "{% include 'partials/links.md' %}", &json!({}))
            .unwrap();
        assert_eq!(out, "shared links");
    }

    fn sample_meta(now: Timestamp) -> SessionMeta {
        SessionMeta {
            schema_version: 1,
            id: "s".into(),
            episode: 1,
            series: "idd".into(),
            platform: "youtube".into(),
            video_id: "v".into(),
            live_chat_id: None,
            title_at_start: None,
            language: None,
            whisper_model: None,
            created_at: now,
            status: ac_core::session::Status::Created,
            anchors: Default::default(),
        }
    }
}
