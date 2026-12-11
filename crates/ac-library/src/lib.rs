//! Cross-session index in `<home>/library/index.sqlite` (specs/11-post-pipeline.md, stage
//! 14): sessions, chapters, segment totals, the transcript (FTS5), suggestions and rendered
//! outputs. Everything comes from a session's files, so the index can always be rebuilt.

pub mod assets;
pub mod query;

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

use ac_core::Home;
use ac_core::config::Config;
use ac_core::session::Session;
use rusqlite::{Connection, params};
use serde::Deserialize;

pub type Result<T> = std::result::Result<T, String>;

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS sessions(
    name TEXT PRIMARY KEY, episode INTEGER, created_at TEXT, title TEXT, status TEXT,
    duration_s REAL, totals TEXT, stamp TEXT);
CREATE TABLE IF NOT EXISTS chapters(session TEXT, at TEXT, title TEXT);
CREATE TABLE IF NOT EXISTS suggestions(session TEXT, id TEXT, kind TEXT, title TEXT, json TEXT);
CREATE TABLE IF NOT EXISTS outputs(session TEXT, kind TEXT, dir TEXT);
DROP TABLE IF EXISTS vectors;
CREATE TABLE IF NOT EXISTS passage_vectors(
    session TEXT, kind TEXT, who TEXT, start REAL, end REAL, text TEXT, vec BLOB);
CREATE INDEX IF NOT EXISTS passage_vectors_session ON passage_vectors(session);
CREATE VIRTUAL TABLE IF NOT EXISTS docs USING fts5(
    text, kind UNINDEXED, who UNINDEXED, session UNINDEXED, start UNINDEXED, end UNINDEXED);
CREATE TABLE IF NOT EXISTS vector_state(session TEXT PRIMARY KEY, stamp TEXT);
CREATE VIRTUAL TABLE IF NOT EXISTS transcript USING fts5(
    text, context UNINDEXED, session UNINDEXED, start UNINDEXED, end UNINDEXED);
";

/// Every session folder (`sessions/<year>/<name>/session.toml`), oldest first.
pub fn session_dirs(home: &Home, config: &Config) -> Vec<PathBuf> {
    let root = ac_core::session::sessions_dir(home, config);
    let mut dirs: Vec<PathBuf> = fs::read_dir(&root)
        .into_iter()
        .flatten()
        .flatten()
        .flat_map(|year| fs::read_dir(year.path()).into_iter().flatten().flatten())
        .map(|d| d.path())
        .filter(|d| d.join("session.toml").exists())
        .collect();
    dirs.sort_by_key(|d| d.file_name().map(|n| n.to_owned()));
    dirs
}

/// A session by folder name (`2026-11-19_ep042`), episode (`42`, `ep042`) or `rehearse`
/// (episode 0). The newest match wins.
pub fn find_session(home: &Home, config: &Config, arg: &str) -> Option<PathBuf> {
    let dirs = session_dirs(home, config);
    if let Some(d) = dirs.iter().find(|d| name(d) == arg) {
        return Some(d.clone());
    }
    if arg.eq_ignore_ascii_case("rehearse") {
        return dirs
            .into_iter()
            .rev()
            .find(|d| Session::open(d).is_ok_and(|s| s.meta.is_rehearse()));
    }
    let episode: u32 = arg
        .trim_start_matches(|c: char| c.is_ascii_alphabetic())
        .parse()
        .ok()?;
    // Episode numbers repeat across series: the series used last wins, then any.
    let state = ac_core::state::State::load(&home.state_file()).unwrap_or_default();
    let current = state.series_current(config).slug;
    let matching: Vec<Session> = dirs
        .iter()
        .rev()
        .filter_map(|d| Session::open(d).ok())
        .filter(|s| s.meta.episode == episode)
        .collect();
    matching
        .iter()
        .find(|s| state.series_of(config, &s.meta.series).slug == current)
        .or(matching.first())
        .map(|s| s.dir.clone())
}

/// The newest real (not rehearse) session, else the rehearse.
pub fn latest_session(home: &Home, config: &Config) -> Option<PathBuf> {
    let dirs = session_dirs(home, config);
    dirs.iter()
        .rev()
        .find(|d| Session::open(d).is_ok_and(|s| !s.meta.is_rehearse()))
        .or(dirs.last())
        .cloned()
}

/// A transcript search hit; times are master seconds.
#[derive(Debug, Clone, PartialEq)]
pub struct Hit {
    pub session: String,
    pub start: f64,
    pub end: f64,
    pub text: String,
    /// The segments before and after.
    pub context: String,
}

pub struct Library {
    conn: Connection,
}

#[derive(Deserialize)]
struct Words {
    segments: Vec<Segment>,
}

#[derive(Deserialize)]
struct Segment {
    start: f64,
    end: f64,
    text: String,
}

#[derive(Deserialize)]
struct Suggestions {
    items: Vec<serde_json::Value>,
}

#[derive(Deserialize)]
struct Master {
    duration_s: f64,
}

fn db(e: rusqlite::Error) -> String {
    format!("library: {e}")
}

impl Library {
    pub fn open(home: &Home) -> Result<Self> {
        let dir = home.join("library");
        fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        let conn = Connection::open(dir.join("index.sqlite")).map_err(db)?;
        conn.execute_batch(SCHEMA).map_err(db)?;
        Ok(Self { conn })
    }

    /// Re-indexes every session whose files changed since it was indexed; drops sessions
    /// that no longer exist. Returns how many were (re)indexed.
    pub fn sync(&mut self, home: &Home, config: &Config) -> Result<usize> {
        let dirs = session_dirs(home, config);
        let names: Vec<String> = dirs.iter().map(|d| name(d)).collect();
        let known: Vec<(String, String)> = {
            let mut stmt = self
                .conn
                .prepare("SELECT name, stamp FROM sessions")
                .map_err(db)?;
            stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
                .map_err(db)?
                .collect::<std::result::Result<_, _>>()
                .map_err(db)?
        };
        for (gone, _) in known.iter().filter(|(n, _)| !names.contains(n)) {
            self.remove(gone)?;
            for table in ["passage_vectors", "vector_state"] {
                self.conn
                    .execute(&format!("DELETE FROM {table} WHERE session = ?1"), [gone])
                    .map_err(db)?;
            }
        }
        let mut count = 0;
        for dir in &dirs {
            let stamp = stamp(dir);
            if !known.iter().any(|(n, s)| *n == name(dir) && *s == stamp) {
                self.upsert(dir)?;
                count += 1;
            }
        }
        Ok(count)
    }

    #[cfg(test)]
    fn upsert_docs_for_test(&mut self, dir: &Path) {
        for p in passages(dir) {
            self.conn
                .execute(
                    "INSERT INTO docs(text, kind, who, session, start, end) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                    params![p.text, p.kind, p.who, name(dir), p.start, p.end],
                )
                .unwrap();
        }
    }

    /// Drops everything and indexes every session again.
    pub fn rebuild(&mut self, home: &Home, config: &Config) -> Result<usize> {
        self.conn
            .execute_batch(
                "DELETE FROM sessions; DELETE FROM chapters; DELETE FROM suggestions;
                 DELETE FROM outputs; DELETE FROM transcript; DELETE FROM docs;",
            )
            .map_err(db)?;
        self.sync(home, config)
    }

    fn remove(&mut self, session: &str) -> Result<()> {
        for table in [
            "sessions",
            "chapters",
            "suggestions",
            "outputs",
            "transcript",
            "docs",
        ] {
            let column = if table == "sessions" {
                "name"
            } else {
                "session"
            };
            self.conn
                .execute(
                    &format!("DELETE FROM {table} WHERE {column} = ?1"),
                    [session],
                )
                .map_err(db)?;
        }
        Ok(())
    }

    /// (Re)indexes one session folder.
    pub fn upsert(&mut self, dir: &Path) -> Result<()> {
        let session = Session::open(dir).map_err(|e| e.to_string())?;
        let name = name(dir);
        let read = |rel: &str| fs::read_to_string(dir.join(rel)).ok();
        let duration = read("media/master.json")
            .and_then(|t| serde_json::from_str::<Master>(&t).ok())
            .map(|m| m.duration_s);
        let segments = read("derived/segments.json")
            .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok());
        let totals = segments.as_ref().map(|v| v["totals"].to_string());
        let words = transcript(dir);
        let suggestions = read("ai/suggestions.json")
            .and_then(|t| serde_json::from_str::<Suggestions>(&t).ok())
            .map_or_else(Vec::new, |s| s.items);
        let chapters = read("derived/index.md").map_or_else(Vec::new, |md| chapters(&md));

        self.remove(&name)?;
        let tx = self.conn.transaction().map_err(db)?;
        let meta = &session.meta;
        tx.execute(
            "INSERT INTO sessions VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                name,
                meta.episode,
                serde_json::to_value(meta.created_at)
                    .ok()
                    .and_then(|v| v.as_str().map(String::from)),
                meta.title_at_start,
                serde_json::to_value(meta.status)
                    .ok()
                    .and_then(|v| v.as_str().map(String::from)),
                duration,
                totals,
                stamp(dir),
            ],
        )
        .map_err(db)?;
        for (at, title) in chapters {
            tx.execute(
                "INSERT INTO chapters VALUES (?1, ?2, ?3)",
                params![name, at, title],
            )
            .map_err(db)?;
        }
        for (i, s) in words.iter().enumerate() {
            let near =
                |j: Option<usize>| j.and_then(|j| words.get(j)).map_or("", |s| s.text.as_str());
            let context = format!("{} / {}", near(i.checked_sub(1)), near(Some(i + 1)));
            tx.execute(
                "INSERT INTO transcript(text, context, session, start, end) VALUES (?1, ?2, ?3, ?4, ?5)",
                params![s.text, context.trim_matches([' ', '/']), name, s.start, s.end],
            )
            .map_err(db)?;
        }
        for p in passages(dir) {
            tx.execute(
                "INSERT INTO docs(text, kind, who, session, start, end) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![p.text, p.kind, p.who, name, p.start, p.end],
            )
            .map_err(db)?;
        }
        for item in &suggestions {
            tx.execute(
                "INSERT INTO suggestions VALUES (?1, ?2, ?3, ?4, ?5)",
                params![
                    name,
                    item["id"].as_str(),
                    item["kind"].as_str(),
                    item["title"].as_str(),
                    item.to_string()
                ],
            )
            .map_err(db)?;
        }
        for (kind, out) in outputs(dir) {
            tx.execute(
                "INSERT INTO outputs VALUES (?1, ?2, ?3)",
                params![name, kind, out],
            )
            .map_err(db)?;
        }
        tx.commit().map_err(db)
    }

    /// True when `dir` has no vectors yet, or its transcript or passages changed since.
    pub fn vectors_stale(&self, dir: &Path) -> bool {
        let stored: Option<String> = self
            .conn
            .query_row(
                "SELECT stamp FROM vector_state WHERE session = ?1",
                [name(dir)],
                |r| r.get(0),
            )
            .ok();
        stored.as_deref() != Some(vector_stamp(dir).as_str())
    }

    /// Replaces the vectors of a session (one per passage, any length: they are normalized).
    pub fn store_vectors(
        &mut self,
        dir: &Path,
        passages: &[Passage],
        vectors: &[Vec<f32>],
    ) -> Result<()> {
        if passages.len() != vectors.len() {
            return Err(format!(
                "{} passages but {} vectors",
                passages.len(),
                vectors.len()
            ));
        }
        let session = name(dir);
        let tx = self.conn.transaction().map_err(db)?;
        tx.execute("DELETE FROM passage_vectors WHERE session = ?1", [&session])
            .map_err(db)?;
        for (p, v) in passages.iter().zip(vectors) {
            let mut v = v.clone();
            normalize(&mut v);
            let blob: Vec<u8> = v.iter().flat_map(|x| x.to_le_bytes()).collect();
            tx.execute(
                "INSERT INTO passage_vectors VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![session, p.kind, p.who, p.start, p.end, p.text, blob],
            )
            .map_err(db)?;
        }
        tx.execute(
            "INSERT OR REPLACE INTO vector_state VALUES (?1, ?2)",
            params![session, vector_stamp(dir)],
        )
        .map_err(db)?;
        tx.commit().map_err(db)
    }

    /// How many passages have vectors.
    pub fn vector_count(&self) -> usize {
        self.conn
            .query_row("SELECT count(*) FROM passage_vectors", [], |r| {
                r.get::<_, i64>(0)
            })
            .map_or(0, |n| n as usize)
    }

    /// The passages closest in meaning to `query` (any length; normalized here), best first.
    pub fn semantic(&self, query: &[f32], filter: &Filter, limit: usize) -> Result<Vec<Found>> {
        let mut q = query.to_vec();
        normalize(&mut q);
        let mut stmt = self
            .conn
            .prepare("SELECT session, kind, who, start, end, text, vec FROM passage_vectors")
            .map_err(db)?;
        let mut rows = stmt.query([]).map_err(db)?;
        let mut best: Vec<Found> = Vec::new();
        while let Some(r) = rows.next().map_err(db)? {
            let session: String = r.get(0).map_err(db)?;
            let kind: String = r.get(1).map_err(db)?;
            if !filter.allows(&session, &kind) {
                continue;
            }
            let blob: Vec<u8> = r.get(6).map_err(db)?;
            if blob.len() != q.len() * 4 {
                continue; // made by another model
            }
            let score: f32 = blob
                .chunks_exact(4)
                .zip(&q)
                .map(|(b, x)| f32::from_le_bytes([b[0], b[1], b[2], b[3]]) * x)
                .sum();
            if best.len() < limit || best.last().is_some_and(|w| score > w.score) {
                best.push(Found {
                    session,
                    kind,
                    who: r.get(2).map_err(db)?,
                    start: r.get(3).map_err(db)?,
                    end: r.get(4).map_err(db)?,
                    text: r.get(5).map_err(db)?,
                    score,
                    by_words: false,
                    by_meaning: true,
                });
                best.sort_by(|a, b| b.score.total_cmp(&a.score));
                best.truncate(limit);
            }
        }
        Ok(best)
    }

    /// Passages containing the words of `query` (all of them; any of them when no passage
    /// has all), best first.
    pub fn find_words(&self, query: &str, filter: &Filter, limit: usize) -> Result<Vec<Found>> {
        let words: Vec<String> = query
            .split_whitespace()
            .map(|w| format!("\"{}\"", w.replace('"', "\"\"")))
            .collect();
        if words.is_empty() {
            return Ok(Vec::new());
        }
        let mut stmt = self
            .conn
            .prepare(
                "SELECT session, kind, who, start, end, text FROM docs
                 WHERE docs MATCH ?1 ORDER BY rank LIMIT ?2",
            )
            .map_err(db)?;
        let mut run = |q: String| -> Result<Vec<Found>> {
            // Filters apply after the match, so look at more than `limit` rows.
            let rows = stmt
                .query_map(params![q, (limit * 40) as i64], |r| {
                    Ok(Found {
                        session: r.get(0)?,
                        kind: r.get(1)?,
                        who: r.get(2)?,
                        start: r.get(3)?,
                        end: r.get(4)?,
                        text: r.get(5)?,
                        score: 0.0,
                        by_words: true,
                        by_meaning: false,
                    })
                })
                .map_err(db)?;
            let mut out = Vec::new();
            for f in rows {
                let f = f.map_err(db)?;
                if filter.allows(&f.session, &f.kind) {
                    out.push(f);
                    if out.len() == limit {
                        break;
                    }
                }
            }
            Ok(out)
        };
        let all = run(words.join(" "))?;
        if all.is_empty() && words.len() > 1 {
            return run(words.join(" OR "));
        }
        Ok(all)
    }

    /// Every passage of a session in time order (for reading around a hit).
    pub fn session_passages(&self, session: &str) -> Result<Vec<Found>> {
        let mut stmt = self
            .conn
            .prepare("SELECT kind, who, start, end, text FROM docs WHERE session = ?1")
            .map_err(db)?;
        let mut out: Vec<Found> = stmt
            .query_map([session], |r| {
                Ok(Found {
                    session: session.to_owned(),
                    kind: r.get(0)?,
                    who: r.get(1)?,
                    start: r.get(2)?,
                    end: r.get(3)?,
                    text: r.get(4)?,
                    score: 0.0,
                    by_words: false,
                    by_meaning: false,
                })
            })
            .map_err(db)?
            .collect::<std::result::Result<_, _>>()
            .map_err(db)?;
        out.sort_by(|a, b| a.start.total_cmp(&b.start));
        Ok(out)
    }

    /// Transcript segments matching every word of `query`, best first.
    pub fn search(&self, query: &str, session: Option<&str>, limit: usize) -> Result<Vec<Hit>> {
        // Each word as a quoted FTS5 string, so punctuation in the query is not syntax.
        let q: Vec<String> = query
            .split_whitespace()
            .map(|w| format!("\"{}\"", w.replace('"', "\"\"")))
            .collect();
        if q.is_empty() {
            return Ok(Vec::new());
        }
        let mut stmt = self
            .conn
            .prepare(
                "SELECT session, start, end, text, context FROM transcript
                 WHERE transcript MATCH ?1 AND (?2 IS NULL OR session = ?2)
                 ORDER BY rank LIMIT ?3",
            )
            .map_err(db)?;
        stmt.query_map(params![q.join(" "), session, limit as i64], |r| {
            Ok(Hit {
                session: r.get(0)?,
                start: r.get(1)?,
                end: r.get(2)?,
                text: r.get(3)?,
                context: r.get(4)?,
            })
        })
        .map_err(db)?
        .collect::<std::result::Result<_, _>>()
        .map_err(db)
    }
}

/// The transcript segments of a session, nothing from redacted ranges (even if words.json
/// predates the redaction).
fn transcript(dir: &Path) -> Vec<Segment> {
    let read = |rel: &str| fs::read_to_string(dir.join(rel)).ok();
    let segments = read("derived/segments.json")
        .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok());
    let redacted: Vec<(f64, f64)> = segments
        .as_ref()
        .and_then(|v| v["segments"].as_array().cloned())
        .unwrap_or_default()
        .iter()
        .filter(|s| s["kind"] == "redacted")
        .filter_map(|s| Some((s["start"].as_f64()?, s["end"].as_f64()?)))
        .collect();
    read("derived/words.json")
        .and_then(|t| serde_json::from_str::<Words>(&t).ok())
        .map_or_else(Vec::new, |w| w.segments)
        .into_iter()
        .filter(|s| !redacted.iter().any(|(a, b)| s.end > *a && s.start < *b))
        .collect()
}

/// Something that can be found: a stretch of speech (neighbouring segments joined up to
/// about 300 characters, so it stands for a thought), a chat message, a shell command,
/// typed text, screen text, a commit, a chapter, a note or a quest. Times are master seconds.
#[derive(Debug, Clone, PartialEq)]
pub struct Passage {
    pub kind: String,
    pub start: f64,
    pub end: f64,
    pub who: String,
    pub text: String,
}

#[derive(Deserialize)]
struct Extra {
    kind: String,
    start: f64,
    end: f64,
    #[serde(default)]
    who: String,
    text: String,
}

/// Everything searchable in a session: the speech, then what `derived/passages.jsonl`
/// (written by the post pipeline) lists, in time order.
pub fn passages(dir: &Path) -> Vec<Passage> {
    let mut out: Vec<Passage> = Vec::new();
    for s in transcript(dir) {
        let text = s.text.trim();
        if text.is_empty() {
            continue;
        }
        match out.last_mut() {
            Some(c) if c.text.chars().count() < 300 && s.start - c.end < 8.0 => {
                c.end = s.end;
                c.text.push(' ');
                c.text.push_str(text);
            }
            _ => out.push(Passage {
                kind: "spoken".into(),
                start: s.start,
                end: s.end,
                who: String::new(),
                text: text.to_owned(),
            }),
        }
    }
    let extra = fs::read_to_string(dir.join("derived/passages.jsonl")).unwrap_or_default();
    out.extend(
        extra
            .lines()
            .filter_map(|l| serde_json::from_str::<Extra>(l).ok())
            .map(|e| Passage {
                kind: e.kind,
                start: e.start,
                end: e.end,
                who: e.who,
                text: e.text,
            }),
    );
    out.sort_by(|a, b| a.start.total_cmp(&b.start));
    out
}

/// A passage found by a search.
#[derive(Debug, Clone, PartialEq)]
pub struct Found {
    pub session: String,
    pub kind: String,
    pub who: String,
    pub start: f64,
    pub end: f64,
    pub text: String,
    /// Higher is better; only comparable within one result list.
    pub score: f32,
    /// Found by its words / by its meaning.
    pub by_words: bool,
    pub by_meaning: bool,
}

/// Limits a search to some sessions and kinds.
#[derive(Debug, Clone, Default)]
pub struct Filter {
    pub sessions: Option<HashSet<String>>,
    /// Empty: every kind.
    pub kinds: Vec<String>,
}

impl Filter {
    fn allows(&self, session: &str, kind: &str) -> bool {
        self.sessions.as_ref().is_none_or(|s| s.contains(session))
            && (self.kinds.is_empty() || self.kinds.iter().any(|k| k == kind))
    }
}

/// Merges ranked lists (reciprocal rank fusion): a passage near the top of several lists
/// beats one at the top of a single list. List 0 is by words, list 1 by meaning.
pub fn fuse(lists: Vec<Vec<Found>>, limit: usize) -> Vec<Found> {
    const K: f32 = 60.0;
    let mut merged: Vec<Found> = Vec::new();
    for (which, list) in lists.into_iter().enumerate() {
        for (rank, mut f) in list.into_iter().enumerate() {
            let add = 1.0 / (K + rank as f32 + 1.0);
            let same = |m: &Found| {
                m.session == f.session && m.kind == f.kind && (m.start - f.start).abs() < 0.001
            };
            match merged.iter_mut().find(|m| same(m)) {
                Some(m) => {
                    m.score += add;
                    m.by_words |= which == 0;
                    m.by_meaning |= which == 1;
                }
                None => {
                    f.score = add;
                    f.by_words = which == 0;
                    f.by_meaning = which == 1;
                    merged.push(f);
                }
            }
        }
    }
    merged.sort_by(|a, b| b.score.total_cmp(&a.score));
    merged.truncate(limit);
    merged
}

/// Scales `v` to length 1, so that similarity is a dot product.
pub fn normalize(v: &mut [f32]) {
    let n = v.iter().map(|x| x * x).sum::<f32>().sqrt();
    if n > 0.0 {
        v.iter_mut().for_each(|x| *x /= n);
    }
}

fn name(dir: &Path) -> String {
    dir.file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}

/// Size and modification time of the transcript files (what the vectors come from).
fn vector_stamp(dir: &Path) -> String {
    [
        "derived/words.json",
        "derived/segments.json",
        "derived/passages.jsonl",
    ]
    .iter()
    .map(|rel| {
        fs::metadata(dir.join(rel)).map_or_else(
            |_| "-".to_owned(),
            |m| format!("{}:{:?}", m.len(), m.modified().ok()),
        )
    })
    .collect::<Vec<_>>()
    .join("|")
}

/// Size and modification time of the files the index reads, plus the rendered outputs.
fn stamp(dir: &Path) -> String {
    let mut parts: Vec<String> = [
        "session.toml",
        "media/master.json",
        "derived/words.json",
        "derived/segments.json",
        "derived/passages.jsonl",
        "derived/index.md",
        "ai/suggestions.json",
    ]
    .iter()
    .map(|rel| {
        fs::metadata(dir.join(rel)).map_or_else(
            |_| "-".to_owned(),
            |m| format!("{}:{:?}", m.len(), m.modified().ok()),
        )
    })
    .collect();
    parts.extend(outputs(dir).into_iter().map(|(_, d)| d));
    parts.join("|")
}

/// Rendered items: (`kind` folder, path relative to the session) for each `out/*/*/meta.json`.
fn outputs(dir: &Path) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for kind in fs::read_dir(dir.join("out"))
        .into_iter()
        .flatten()
        .flatten()
    {
        for item in fs::read_dir(kind.path()).into_iter().flatten().flatten() {
            if item.path().join("meta.json").exists() {
                let k = kind.file_name().to_string_lossy().into_owned();
                let i = item.file_name().to_string_lossy().into_owned();
                out.push((k.clone(), format!("out/{k}/{i}")));
            }
        }
    }
    out.sort();
    out
}

/// `(HH:MM:SS, title)` pairs from the chapters line of `index.md`.
fn chapters(index: &str) -> Vec<(String, String)> {
    index
        .lines()
        .skip_while(|l| !l.starts_with("## Chapters"))
        .nth(1)
        .map_or_else(Vec::new, |line| {
            line.split(" · ")
                .filter_map(|c| c.split_once(' '))
                .map(|(at, title)| (at.to_owned(), title.to_owned()))
                .collect()
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use ac_core::session::NewSession;
    use ac_core::time::Timestamp;

    #[test]
    fn rehearse_is_episode_zero_and_never_latest() {
        let tmp = tempfile::tempdir().unwrap();
        let home = Home::new(tmp.path());
        home.init().unwrap();
        let config = Config::default();
        let new = |id: &str| NewSession {
            video_id: id.into(),
            ..NewSession::default()
        };
        let t: Timestamp = "2026-11-20T10:00:00Z".parse().unwrap();
        let real = Session::create(&home, &config, new("realvideo01"), t).unwrap();
        let rehearse = Session::create_rehearse(&home, &config, new("rehearse01"), t).unwrap();
        let rehearse2 = Session::create_rehearse(&home, &config, new("rehearse02"), t).unwrap();
        assert_eq!((rehearse.meta.episode, rehearse2.meta.episode), (1, 2));
        assert!(name(&rehearse.dir).ends_with("_rehearse-ep001"));

        assert_eq!(latest_session(&home, &config), Some(real.dir.clone()));
        assert_eq!(
            find_session(&home, &config, "rehearse"),
            Some(rehearse2.dir.clone())
        );
        assert_eq!(
            find_session(&home, &config, "ep001"),
            Some(real.dir.clone())
        );
        assert_eq!(find_session(&home, &config, "nope"), None);
        // The next real stream is still #2; wiping removes only the rehearse.
        let state = ac_core::state::State::load(&home.state_file()).unwrap();
        assert_eq!(state.next_episode, 2);
        assert_eq!(
            Session::prune(&home, &config, "rehearse", false).unwrap(),
            2
        );
        assert_eq!(session_dirs(&home, &config), [real.dir]);
    }

    #[test]
    fn passages_join_speech_and_search_by_words_and_meaning() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("s1");
        fs::create_dir_all(dir.join("derived")).unwrap();
        let segs: Vec<serde_json::Value> = [
            (0.0, 3.0, "hello there"),
            (3.0, 6.0, "borrow checker"),
            (60.0, 63.0, "lunch time"),
        ]
        .iter()
        .map(|(s, e, t)| serde_json::json!({"start": s, "end": e, "text": t}))
        .collect();
        fs::write(
            dir.join("derived/words.json"),
            serde_json::json!({ "segments": segs }).to_string(),
        )
        .unwrap();
        fs::write(
            dir.join("derived/passages.jsonl"),
            "{\"kind\":\"chat\",\"start\":61.0,\"end\":61.0,\"who\":\"@a\",\"text\":\"what about lunch\"}\n",
        )
        .unwrap();
        let ps = passages(&dir);
        assert_eq!(ps.len(), 3);
        assert_eq!(ps[0].text, "hello there borrow checker");
        assert_eq!((ps[2].kind.as_str(), ps[2].who.as_str()), ("chat", "@a"));

        let home = Home::new(tmp.path());
        let mut lib = Library::open(&home).unwrap();
        lib.upsert_docs_for_test(&dir);
        let all = Filter::default();
        let words = lib.find_words("lunch", &all, 5).unwrap();
        assert_eq!(words.len(), 2);
        let chat_only = Filter {
            kinds: vec!["chat".into()],
            ..Filter::default()
        };
        assert_eq!(lib.find_words("lunch", &chat_only, 5).unwrap().len(), 1);
        assert_eq!(
            lib.find_words("lunch borrow", &all, 5).unwrap().len(),
            3,
            "any, when none has all"
        );

        assert!(lib.vectors_stale(&dir));
        lib.store_vectors(&dir, &ps, &[vec![3.0, 0.0], vec![0.0, 2.0], vec![0.0, 1.0]])
            .unwrap();
        assert!(!lib.vectors_stale(&dir));
        let meaning = lib.semantic(&[0.1, 5.0], &all, 5).unwrap();
        assert_eq!(meaning[0].text, "lunch time");
        let none = Filter {
            sessions: Some(HashSet::new()),
            ..Filter::default()
        };
        assert!(lib.semantic(&[1.0, 0.0], &none, 5).unwrap().is_empty());
        assert!(lib.semantic(&[1.0, 0.0, 0.0], &all, 5).unwrap().is_empty());

        // "lunch time" is first by meaning and second by words: fusing keeps it on top.
        let fused = fuse(vec![words, meaning], 5);
        assert_eq!(fused[0].text, "lunch time");
        assert!(fused[0].by_words && fused[0].by_meaning);
        assert_eq!(fused.len(), 3);
    }

    #[test]
    fn chapters_come_from_the_index_line() {
        let md = "# x\n\n## Chapters (as published)\n00:00:00 Start · 00:12:40 Project setup\n\n## Marks";
        assert_eq!(
            chapters(md),
            [
                ("00:00:00".into(), "Start".into()),
                ("00:12:40".into(), "Project setup".into())
            ]
        );
    }
}
