//! The asset library: pictures, videos, GIFs and sounds a video can be made of, kept in
//! `<home>/library/assets.sqlite`. Files stay where they are; downloads land in
//! `<home>/library/assets/<branch>/`. A branch is the folder path of a file under its root,
//! so the folders are the tree. A row is a whole file or, for a long video split into
//! scenes, a stretch of one (`start`, `end`, `parent`).

use std::path::{Path, PathBuf};

use ac_core::Home;
use rusqlite::{Connection, OptionalExtension, Row, Transaction, TransactionBehavior, params};

use crate::{Result, db, normalize};

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS assets(
    id INTEGER PRIMARY KEY, path TEXT NOT NULL, start REAL, end REAL, parent INTEGER,
    branch TEXT NOT NULL, kind TEXT NOT NULL, source TEXT, source_id TEXT, page TEXT,
    author TEXT, license TEXT, credit TEXT, title TEXT, tags TEXT, bytes INTEGER,
    duration REAL, width INTEGER, height INTEGER, caption TEXT, vec BLOB,
    state INTEGER NOT NULL DEFAULT 0, added TEXT NOT NULL DEFAULT (datetime('now')),
    UNIQUE(source, source_id));
CREATE UNIQUE INDEX IF NOT EXISTS assets_place ON assets(path, coalesce(start, -1));
CREATE INDEX IF NOT EXISTS assets_branch ON assets(branch);
CREATE TABLE IF NOT EXISTS roots(path TEXT PRIMARY KEY);
";

/// What opening a catalog has already done to it, once: raised with [`SCHEMA`].
const VERSION: i64 = 1;

/// Steps done on a row ([`Asset::state`]).
pub const PROBED: i64 = 1;
pub const THUMB: i64 = 2;
pub const VECTOR: i64 = 4;
pub const CAPTION: i64 = 8;
/// A long video whose scenes are rows of their own; it is not found itself.
pub const SPLIT: i64 = 16;
/// The file could not be read; left out of every later step.
pub const BROKEN: i64 = 32;

/// What a file is, from its extension.
pub fn kind_of(path: &Path) -> Option<&'static str> {
    let ext = path.extension()?.to_str()?.to_ascii_lowercase();
    Some(match ext.as_str() {
        "mp4" | "mov" | "webm" | "mkv" | "m4v" | "avi" | "ogv" | "mpg" | "mpeg" => "video",
        "jpg" | "jpeg" | "png" | "webp" | "bmp" | "tif" | "tiff" => "image",
        "gif" | "apng" => "gif",
        "mp3" | "wav" | "flac" | "ogg" | "m4a" | "aac" | "opus" => "audio",
        _ => return None,
    })
}

/// True when a license asks for no credit line.
pub fn free(license: &str) -> bool {
    let l = license.to_ascii_lowercase();
    [
        "cc0",
        "pdm",
        "public domain",
        "publicdomain",
        "pexels",
        "pixabay",
    ]
    .iter()
    .any(|f| l.contains(f))
}

/// A file to put in the catalog.
#[derive(Debug, Clone, Default)]
pub struct NewAsset {
    pub path: PathBuf,
    pub branch: String,
    pub kind: String,
    pub source: Option<String>,
    pub source_id: Option<String>,
    pub page: Option<String>,
    pub author: Option<String>,
    pub license: Option<String>,
    /// The credit line to print when the license asks for one.
    pub credit: Option<String>,
    pub title: Option<String>,
    pub tags: Option<String>,
    pub bytes: u64,
}

#[derive(Debug, Clone, Default)]
pub struct Asset {
    pub id: i64,
    pub path: PathBuf,
    pub start: Option<f64>,
    pub end: Option<f64>,
    pub parent: Option<i64>,
    pub branch: String,
    pub kind: String,
    pub source: Option<String>,
    pub page: Option<String>,
    pub author: Option<String>,
    pub license: Option<String>,
    pub credit: Option<String>,
    pub title: Option<String>,
    pub tags: Option<String>,
    pub duration: Option<f64>,
    pub width: Option<i64>,
    pub height: Option<i64>,
    pub caption: Option<String>,
    pub state: i64,
}

impl Asset {
    /// Seconds it lasts: the stretch for a scene, the file otherwise.
    pub fn length(&self) -> Option<f64> {
        match (self.start, self.end) {
            (Some(s), Some(e)) => Some(e - s),
            _ => self.duration,
        }
    }
}

const COLUMNS: &str = "id, path, start, end, parent, branch, kind, source, page, author, \
    license, credit, title, tags, duration, width, height, caption, state";

fn row(r: &Row) -> rusqlite::Result<Asset> {
    Ok(Asset {
        id: r.get(0)?,
        path: PathBuf::from(r.get::<_, String>(1)?),
        start: r.get(2)?,
        end: r.get(3)?,
        parent: r.get(4)?,
        branch: r.get(5)?,
        kind: r.get(6)?,
        source: r.get(7)?,
        page: r.get(8)?,
        author: r.get(9)?,
        license: r.get(10)?,
        credit: r.get(11)?,
        title: r.get(12)?,
        tags: r.get(13)?,
        duration: r.get(14)?,
        width: r.get(15)?,
        height: r.get(16)?,
        caption: r.get(17)?,
        state: r.get(18)?,
    })
}

/// What `find` keeps.
#[derive(Debug, Clone, Default)]
pub struct Filter {
    /// Empty: every kind.
    pub kinds: Vec<String>,
    /// Branch prefixes (`city` keeps `city/night`); empty: every branch.
    pub branches: Vec<String>,
    pub min_s: Option<f64>,
    pub max_s: Option<f64>,
    /// Only licenses that ask for no credit.
    pub free: bool,
}

impl Filter {
    fn allows(&self, a: &Asset) -> bool {
        (self.kinds.is_empty() || self.kinds.contains(&a.kind))
            && (self.branches.is_empty()
                || self.branches.iter().any(|b| {
                    let b = b.trim_end_matches('/');
                    a.branch == b || a.branch.starts_with(&format!("{b}/"))
                }))
            && self
                .min_s
                .is_none_or(|m| a.length().is_some_and(|l| l >= m))
            && self
                .max_s
                .is_none_or(|m| a.length().is_some_and(|l| l <= m))
            && (!self.free || a.license.as_deref().is_some_and(free))
    }
}

pub struct Catalog {
    conn: Connection,
}

/// A path in one form: separators the system's own (`a/b` and `a\\b` are one file on Windows).
fn key(p: &Path) -> String {
    p.components()
        .collect::<PathBuf>()
        .to_string_lossy()
        .into_owned()
}

impl Catalog {
    pub fn open(home: &Home) -> Result<Self> {
        let dir = home.join("library");
        std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        Self::open_at(&dir.join("assets.sqlite"))
    }

    pub fn open_at(path: &Path) -> Result<Self> {
        let conn = Connection::open(path).map_err(db)?;
        // The command line and the editor may write at the same time: wait for the other.
        conn.busy_timeout(std::time::Duration::from_secs(30))
            .map_err(db)?;
        let mut cat = Self { conn };
        let version: i64 = cat
            .conn
            .pragma_query_value(None, "user_version", |r| r.get(0))
            .map_err(db)?;
        if version < VERSION {
            // Who reads does not wait for who writes (the folders being taken in).
            // Refused while another program is in it: then it stays as it was.
            let _ = cat.conn.pragma_update(None, "journal_mode", "WAL");
            cat.conn.execute_batch(SCHEMA).map_err(db)?;
            cat.mend_paths()?;
            cat.conn
                .pragma_update(None, "user_version", VERSION)
                .map_err(db)?;
        }
        // With WAL a power cut may take the last rows, never the file: a scan finds them again.
        cat.conn
            .pragma_update(None, "synchronous", "NORMAL")
            .map_err(db)?;
        Ok(cat)
    }

    /// Rows written before paths were made one form: a file a download put in as
    /// `assets\a/b.jpg` and a scan found again as `assets\a\b.jpg`. The download's rows
    /// (they carry the credit) take the one form; the scan's rows go.
    fn mend_paths(&mut self) -> Result<()> {
        let odd: Vec<String> = {
            let mut s = self
                .conn
                .prepare("SELECT DISTINCT path FROM assets")
                .map_err(db)?;
            s.query_map([], |r| r.get::<_, String>(0))
                .map_err(db)?
                .filter_map(|p| p.ok())
                .filter(|p| key(Path::new(p)) != *p)
                .collect()
        };
        if odd.is_empty() {
            return Ok(());
        }
        let tx = self.conn.transaction().map_err(db)?;
        for p in odd {
            let k = key(Path::new(&p));
            tx.execute("DELETE FROM assets WHERE path = ?1", [&k])
                .map_err(db)?;
            tx.execute("UPDATE assets SET path = ?1 WHERE path = ?2", [&k, &p])
                .map_err(db)?;
        }
        tx.commit().map_err(db)
    }

    pub fn add_root(&self, dir: &Path) -> Result<()> {
        // Asked at every opening: only a new one is a write, which waits for other writers.
        if self.roots()?.iter().any(|r| key(r) == key(dir)) {
            return Ok(());
        }
        self.conn
            .execute("INSERT OR IGNORE INTO roots VALUES (?1)", [key(dir)])
            .map(drop)
            .map_err(db)
    }

    pub fn roots(&self) -> Result<Vec<PathBuf>> {
        let mut s = self.conn.prepare("SELECT path FROM roots").map_err(db)?;
        s.query_map([], |r| r.get::<_, String>(0).map(PathBuf::from))
            .map_err(db)?
            .collect::<rusqlite::Result<_>>()
            .map_err(db)
    }

    /// True when this item of a source is in the catalog already.
    pub fn has_source(&self, source: &str, id: &str) -> bool {
        self.conn
            .query_row(
                "SELECT 1 FROM assets WHERE source = ?1 AND source_id = ?2",
                [source, id],
                |_| Ok(()),
            )
            .optional()
            .ok()
            .flatten()
            .is_some()
    }

    pub fn has_path(&self, path: &Path) -> bool {
        self.conn
            .query_row("SELECT 1 FROM assets WHERE path = ?1", [key(path)], |_| {
                Ok(())
            })
            .optional()
            .ok()
            .flatten()
            .is_some()
    }

    /// Adds a file; one already there (same path) is left as it is. Returns its id.
    pub fn add(&self, a: &NewAsset) -> Result<i64> {
        let path = key(&a.path);
        self.conn
            .execute(
                "INSERT OR IGNORE INTO assets(path, branch, kind, source, source_id, page, \
                 author, license, credit, title, tags, bytes) \
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
                params![
                    path,
                    a.branch,
                    a.kind,
                    a.source,
                    a.source_id,
                    a.page,
                    a.author,
                    a.license,
                    a.credit,
                    a.title,
                    a.tags,
                    a.bytes as i64
                ],
            )
            .map_err(db)?;
        self.conn
            .query_row(
                "SELECT id FROM assets WHERE path = ?1 AND start IS NULL",
                [path],
                |r| r.get(0),
            )
            .map_err(db)
    }

    /// Runs `work` as one write: thousands of rows take no longer than a few.
    pub fn together<T>(&self, work: impl FnOnce() -> Result<T>) -> Result<T> {
        // The turn to write is taken first: one who has read before cannot wait for it.
        let tx =
            Transaction::new_unchecked(&self.conn, TransactionBehavior::Immediate).map_err(db)?;
        let done = work()?;
        tx.commit().map_err(db)?;
        Ok(done)
    }

    /// Bytes of the files under `dir` (what the downloads take).
    pub fn bytes_under(&self, dir: &Path) -> u64 {
        let prefix = format!("{}%", key(dir));
        self.conn
            .query_row(
                "SELECT coalesce(sum(bytes), 0) FROM assets WHERE start IS NULL AND path LIKE ?1",
                [prefix],
                |r| r.get::<_, i64>(0),
            )
            .map_or(0, |n| n as u64)
    }

    pub fn get(&self, id: i64) -> Result<Option<Asset>> {
        self.conn
            .query_row(
                &format!("SELECT {COLUMNS} FROM assets WHERE id = ?1"),
                [id],
                row,
            )
            .optional()
            .map_err(db)
    }

    /// Every findable row, by branch then age.
    pub fn list(&self) -> Result<Vec<Asset>> {
        self.list_but(SPLIT | BROKEN)
    }

    /// Every readable file, a split video too (whole, beside its parts).
    pub fn files(&self) -> Result<Vec<Asset>> {
        self.list_but(BROKEN)
    }

    fn list_but(&self, state: i64) -> Result<Vec<Asset>> {
        let mut s = self
            .conn
            .prepare(&format!(
                "SELECT {COLUMNS} FROM assets WHERE state & ?1 = 0 ORDER BY branch, id"
            ))
            .map_err(db)?;
        s.query_map([state], row)
            .map_err(db)?
            .collect::<rusqlite::Result<_>>()
            .map_err(db)
    }

    /// Takes a row out: a scene alone, or a whole file with its scenes. Returns the ids
    /// gone and, for a whole file, its path (for the caller to delete).
    pub fn remove(&mut self, id: i64) -> Result<(Vec<i64>, Option<PathBuf>)> {
        let Some(a) = self.get(id)? else {
            return Ok((vec![], None));
        };
        if a.parent.is_some() {
            self.conn
                .execute("DELETE FROM assets WHERE id = ?1", [id])
                .map_err(db)?;
            return Ok((vec![id], None));
        }
        let ids = self.drop_path(&a.path)?;
        Ok((ids, Some(a.path)))
    }

    /// Notes that a file is somewhere else now, with all of its scenes. Its ids stay, so the
    /// timelines that use it still find it.
    pub fn moved(&self, from: &Path, to: &Path, branch: &str) -> Result<()> {
        self.conn
            .execute(
                "UPDATE assets SET path = ?1, branch = ?2 WHERE path = ?3",
                [key(to).as_str(), branch, key(from).as_str()],
            )
            .map(drop)
            .map_err(db)
    }

    pub fn set_tags(&self, id: i64, tags: &str) -> Result<()> {
        self.conn
            .execute(
                "UPDATE assets SET tags = nullif(?1, '') WHERE id = ?2",
                params![tags, id],
            )
            .map(drop)
            .map_err(db)
    }

    fn drop_path(&mut self, path: &Path) -> Result<Vec<i64>> {
        let path = key(path);
        let tx = self.conn.transaction().map_err(db)?;
        let ids = {
            let mut s = tx
                .prepare("SELECT id FROM assets WHERE path = ?1")
                .map_err(db)?;
            s.query_map([&path], |r| r.get(0))
                .map_err(db)?
                .collect::<rusqlite::Result<Vec<i64>>>()
                .map_err(db)?
        };
        tx.execute("DELETE FROM assets WHERE path = ?1", [&path])
            .map_err(db)?;
        tx.commit().map_err(db)?;
        Ok(ids)
    }

    /// Takes out the rows of files that are gone from the disk; returns their ids.
    pub fn prune(&mut self) -> Result<Vec<i64>> {
        let paths: Vec<String> = {
            let mut s = self
                .conn
                .prepare("SELECT path FROM assets WHERE start IS NULL")
                .map_err(db)?;
            s.query_map([], |r| r.get(0))
                .map_err(db)?
                .collect::<rusqlite::Result<_>>()
                .map_err(db)?
        };
        let mut gone = Vec::new();
        for p in paths {
            let p = PathBuf::from(p);
            if !p.exists() {
                gone.extend(self.drop_path(&p)?);
            }
        }
        Ok(gone)
    }

    /// Rows of these kinds that lack `step`, oldest first; broken and split ones never.
    pub fn pending(&self, step: i64, kinds: &[&str]) -> Result<Vec<Asset>> {
        let mut s = self
            .conn
            .prepare(&format!(
                "SELECT {COLUMNS} FROM assets WHERE state & ?1 = 0 AND state & ?2 = 0 ORDER BY id"
            ))
            .map_err(db)?;
        let rows = s
            .query_map(params![step, BROKEN | SPLIT], row)
            .map_err(db)?
            .collect::<rusqlite::Result<Vec<_>>>()
            .map_err(db)?;
        Ok(rows
            .into_iter()
            .filter(|a| kinds.contains(&a.kind.as_str()))
            .collect())
    }

    pub fn mark(&self, id: i64, step: i64) -> Result<()> {
        self.conn
            .execute(
                "UPDATE assets SET state = state | ?2 WHERE id = ?1",
                params![id, step],
            )
            .map(drop)
            .map_err(db)
    }

    pub fn set_probe(
        &self,
        id: i64,
        duration: Option<f64>,
        w: Option<i64>,
        h: Option<i64>,
    ) -> Result<()> {
        self.conn
            .execute(
                "UPDATE assets SET duration = ?2, width = ?3, height = ?4, state = state | ?5 \
                 WHERE id = ?1",
                params![id, duration, w, h, PROBED],
            )
            .map(drop)
            .map_err(db)
    }

    pub fn set_vector(&self, id: i64, v: &[f32]) -> Result<()> {
        let mut v = v.to_vec();
        normalize(&mut v);
        let blob: Vec<u8> = v.iter().flat_map(|x| x.to_le_bytes()).collect();
        self.conn
            .execute(
                "UPDATE assets SET vec = ?2, state = state | ?3 WHERE id = ?1",
                params![id, blob, VECTOR],
            )
            .map(drop)
            .map_err(db)
    }

    pub fn set_caption(&self, id: i64, caption: &str) -> Result<()> {
        self.conn
            .execute(
                "UPDATE assets SET caption = ?2, state = state | ?3 WHERE id = ?1",
                params![id, caption, CAPTION],
            )
            .map(drop)
            .map_err(db)
    }

    /// Splits a long video into scenes: one row a stretch, sharing the file's details.
    pub fn split(&mut self, id: i64, stretches: &[(f64, f64)]) -> Result<()> {
        let tx = self.conn.transaction().map_err(db)?;
        for (n, (s, e)) in stretches.iter().enumerate() {
            tx.execute(
                "INSERT OR IGNORE INTO assets(path, start, end, parent, branch, kind, source, \
                 source_id, page, author, license, credit, title, tags, duration, width, \
                 height, state) \
                 SELECT path, ?2, ?3, id, branch, kind, source, \
                 CASE WHEN source_id IS NULL THEN NULL ELSE source_id || '#' || ?4 END, page, \
                 author, license, credit, title, tags, duration, width, height, ?5 \
                 FROM assets WHERE id = ?1",
                params![id, s, e, n as i64 + 1, PROBED],
            )
            .map_err(db)?;
        }
        tx.execute(
            "UPDATE assets SET state = state | ?2 WHERE id = ?1",
            params![id, SPLIT],
        )
        .map_err(db)?;
        tx.commit().map_err(db)
    }

    /// An asset's own picture vector, to find others like it.
    pub fn vector(&self, id: i64) -> Result<Option<Vec<f32>>> {
        let blob: Option<Vec<u8>> = self
            .conn
            .query_row("SELECT vec FROM assets WHERE id = ?1", [id], |r| r.get(0))
            .optional()
            .map_err(db)?
            .flatten();
        Ok(blob.map(|b| {
            b.chunks_exact(4)
                .map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]]))
                .collect()
        }))
    }

    /// The rows closest to `query` (a picture-text vector), best first.
    pub fn find(&self, query: &[f32], filter: &Filter, limit: usize) -> Result<Vec<(Asset, f32)>> {
        let mut q = query.to_vec();
        normalize(&mut q);
        let mut s = self
            .conn
            .prepare(&format!(
                "SELECT {COLUMNS}, vec FROM assets WHERE vec IS NOT NULL AND state & ?1 = 0"
            ))
            .map_err(db)?;
        let mut rows = s.query([SPLIT | BROKEN]).map_err(db)?;
        let mut best: Vec<(Asset, f32)> = Vec::new();
        while let Some(r) = rows.next().map_err(db)? {
            let a = row(r).map_err(db)?;
            if !filter.allows(&a) {
                continue;
            }
            let blob: Vec<u8> = r.get(19).map_err(db)?;
            if blob.len() != q.len() * 4 {
                continue;
            }
            let score: f32 = blob
                .chunks_exact(4)
                .zip(&q)
                .map(|(b, x)| f32::from_le_bytes([b[0], b[1], b[2], b[3]]) * x)
                .sum();
            if best.len() < limit || best.last().is_some_and(|w| score > w.1) {
                best.push((a, score));
                best.sort_by(|a, b| b.1.total_cmp(&a.1));
                best.truncate(limit);
            }
        }
        Ok(best)
    }

    /// Rows whose title, tags, caption or branch hold the words of `query` (sounds have no
    /// picture vector), most words first.
    pub fn find_words(
        &self,
        query: &str,
        filter: &Filter,
        limit: usize,
    ) -> Result<Vec<(Asset, f32)>> {
        let words: Vec<String> = query.split_whitespace().map(|w| w.to_lowercase()).collect();
        let mut s = self
            .conn
            .prepare(&format!(
                "SELECT {COLUMNS}, lower(coalesce(title,'') || ' ' || coalesce(tags,'') || ' ' \
                 || coalesce(caption,'') || ' ' || branch) FROM assets WHERE state & ?1 = 0"
            ))
            .map_err(db)?;
        let mut rows = s.query([SPLIT | BROKEN]).map_err(db)?;
        let mut hits = Vec::new();
        while let Some(r) = rows.next().map_err(db)? {
            let a = row(r).map_err(db)?;
            if !filter.allows(&a) {
                continue;
            }
            let text: String = r.get(19).map_err(db)?;
            let n = words.iter().filter(|w| text.contains(w.as_str())).count();
            if n > 0 {
                hits.push((a, n as f32 / words.len() as f32));
            }
        }
        hits.sort_by(|a, b| b.1.total_cmp(&a.1));
        hits.truncate(limit);
        Ok(hits)
    }

    /// Every branch with how many findable rows it holds, by name.
    pub fn branches(&self) -> Result<Vec<(String, i64)>> {
        let mut s = self
            .conn
            .prepare(
                "SELECT branch, count(*) FROM assets WHERE state & ?1 = 0 \
                 GROUP BY branch ORDER BY branch",
            )
            .map_err(db)?;
        s.query_map([SPLIT | BROKEN], |r| Ok((r.get(0)?, r.get(1)?)))
            .map_err(db)?
            .collect::<rusqlite::Result<_>>()
            .map_err(db)
    }

    /// Findable rows by kind: (kind, rows, with vector, with caption).
    pub fn counts(&self) -> Result<Vec<(String, i64, i64, i64)>> {
        let mut s = self
            .conn
            .prepare(
                "SELECT kind, count(*), sum(state & ?2 != 0), sum(state & ?3 != 0) FROM assets \
                 WHERE state & ?1 = 0 GROUP BY kind ORDER BY kind",
            )
            .map_err(db)?;
        s.query_map(params![SPLIT | BROKEN, VECTOR, CAPTION], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))
        })
        .map_err(db)?
        .collect::<rusqlite::Result<_>>()
        .map_err(db)
    }
}

/// Scenes of a video from its cut times: pieces shorter than `min` join the one before,
/// longer than `max` are split evenly.
pub fn scenes(cuts: &[f64], duration: f64, min: f64, max: f64) -> Vec<(f64, f64)> {
    let mut edges: Vec<f64> = vec![0.0];
    for &c in cuts {
        if c > 0.0 && c < duration && c - edges[edges.len() - 1] >= min {
            edges.push(c);
        }
    }
    if duration - edges[edges.len() - 1] < min && edges.len() > 1 {
        edges.pop();
    }
    edges.push(duration);
    let mut out = Vec::new();
    for w in edges.windows(2) {
        let (s, e) = (w[0], w[1]);
        let n = ((e - s) / max).ceil().max(1.0) as usize;
        let step = (e - s) / n as f64;
        for i in 0..n {
            out.push((s + step * i as f64, s + step * (i + 1) as f64));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scenes_join_short_and_split_long() {
        let s = scenes(&[1.0, 5.0, 5.5, 50.0], 51.5, 2.0, 20.0);
        // 0-1 too short to stand (1.0 dropped), 5.5 too close to 5, 50-51.5 joins the one
        // before, and 5-51.5 is split in three.
        assert_eq!(s.first(), Some(&(0.0, 5.0)));
        assert_eq!(s.len(), 4);
        assert!(s.iter().all(|(a, b)| b - a <= 20.0 + 1e-9 && b > a));
        assert_eq!(s.last().unwrap().1, 51.5);
    }

    #[test]
    fn add_find_split_and_filter() {
        let tmp = tempfile::tempdir().unwrap();
        let mut c = Catalog::open_at(&tmp.path().join("a.sqlite")).unwrap();
        let rain = c
            .add(&NewAsset {
                path: "x/rain.jpg".into(),
                branch: "weather/rain".into(),
                kind: "image".into(),
                license: Some("cc0 1.0".into()),
                source: Some("openverse".into()),
                source_id: Some("1".into()),
                ..Default::default()
            })
            .unwrap();
        let film = c
            .add(&NewAsset {
                path: "x/film.mp4".into(),
                branch: "films".into(),
                kind: "video".into(),
                license: Some("by 2.0".into()),
                ..Default::default()
            })
            .unwrap();
        assert_eq!(
            c.add(&NewAsset {
                path: "x/rain.jpg".into(),
                ..Default::default()
            })
            .unwrap(),
            rain
        );
        assert!(c.has_source("openverse", "1"));
        c.moved(Path::new("x/rain.jpg"), Path::new("y/rain.jpg"), "sky")
            .unwrap();
        assert_eq!(c.get(rain).unwrap().unwrap().branch, "sky");
        assert!(c.has_path(Path::new("y/rain.jpg")) && !c.has_path(Path::new("x/rain.jpg")));
        c.moved(
            Path::new("y/rain.jpg"),
            Path::new("x/rain.jpg"),
            "weather/rain",
        )
        .unwrap();
        c.set_probe(film, Some(40.0), Some(640), Some(480)).unwrap();
        c.split(film, &[(0.0, 20.0), (20.0, 40.0)]).unwrap();
        assert!(
            c.pending(VECTOR, &["video"])
                .unwrap()
                .iter()
                .all(|a| a.parent == Some(film))
        );
        c.set_vector(rain, &[1.0, 0.0]).unwrap();
        for a in c.pending(VECTOR, &["video"]).unwrap() {
            c.set_vector(a.id, &[0.0, 1.0]).unwrap();
        }
        let hits = c.find(&[0.0, 3.0], &Filter::default(), 5).unwrap();
        assert_eq!(hits.len(), 3, "the split film itself is not found");
        assert_eq!(hits[0].0.length(), Some(20.0));
        let only = Filter {
            branches: vec!["weather".into()],
            free: true,
            ..Default::default()
        };
        let hits = c.find(&[0.0, 3.0], &only, 5).unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].0.id, rain);
        let words = c.find_words("RAIN", &Filter::default(), 5).unwrap();
        assert_eq!(words[0].0.id, rain);
        assert_eq!(c.branches().unwrap().len(), 2);
        assert_eq!(c.list().unwrap().len(), 3);
        // A scene goes alone; the file goes with its scenes; a file gone from the disk too.
        let scene = hits_scene(&c);
        assert_eq!(c.remove(scene).unwrap(), (vec![scene], None));
        let (ids, path) = c.remove(film).unwrap();
        assert_eq!((ids.len(), path), (2, Some(PathBuf::from("x/film.mp4"))));
        assert_eq!(
            c.prune().unwrap(),
            vec![rain],
            "x/rain.jpg is not on the disk"
        );
        assert!(c.list().unwrap().is_empty());
    }

    fn hits_scene(c: &Catalog) -> i64 {
        c.list()
            .unwrap()
            .iter()
            .find(|a| a.parent.is_some())
            .unwrap()
            .id
    }

    #[cfg(windows)]
    #[test]
    fn one_file_is_one_row_whatever_its_separators() {
        let tmp = tempfile::tempdir().unwrap();
        let db = tmp.path().join("c.sqlite");
        let cat = Catalog::open_at(&db).unwrap();
        let mixed = format!("{}/a/b.jpg", tmp.path().display());
        let id = cat
            .add(&NewAsset {
                path: PathBuf::from(&mixed),
                kind: "image".into(),
                source: Some("s".into()),
                ..Default::default()
            })
            .unwrap();
        let clean = tmp.path().join("a").join("b.jpg");
        assert!(cat.has_path(&clean));
        // A catalog and a row written before: the same file under its other spelling, found by a scan.
        cat.conn
            .execute(
                "UPDATE assets SET path = ?1 WHERE id = ?2",
                params![mixed, id],
            )
            .unwrap();
        cat.conn
            .execute(
                "INSERT INTO assets(path, branch, kind) VALUES (?1, 'a', 'image')",
                [clean.to_string_lossy()],
            )
            .unwrap();
        cat.conn.pragma_update(None, "user_version", 0).unwrap();
        drop(cat);
        let cat = Catalog::open_at(&db).unwrap();
        let rows = cat.list().unwrap();
        assert_eq!(rows.len(), 1);
        assert!(rows.iter().any(|a| a.id == id && a.path == clean));
    }
}
