//! Session folders and `session.toml` (specs/04-session-and-folders.md).

use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::Home;
use crate::config::Config;
use crate::error::{Error, Result, parse_toml};
use crate::event::{EventLog, read_events};
use crate::series::Series;
use crate::session_state::SessionState;
use crate::state::State;
use crate::time::{Recording, Timestamp};

/// Contents of `session.toml` (schemas/session.schema.json).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SessionMeta {
    pub schema_version: u32,
    pub id: String,
    pub episode: u32,
    /// Slug of the series (empty: the channel's own, from before there were series).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub series: String,
    pub platform: String,
    pub video_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub live_chat_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title_at_start: Option<String>,
    /// Transcription language for this session (set on a project), over `post.language`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub language: Option<String>,
    /// Whisper model for this session (set on a project), over `post.whisper_model`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub whisper_model: Option<String>,
    pub created_at: Timestamp,
    pub status: Status,
    pub anchors: Anchors,
}

/// Session lifecycle: created, live, ended, finalized, posted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    Created,
    Live,
    Ended,
    Finalized,
    Posted,
}

/// Time anchors, all UTC (specs/05-time-sync.md). Unknown anchors are omitted.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Anchors {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session_start_wall: Option<Timestamp>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub yt_actual_start: Option<Timestamp>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub yt_actual_end: Option<Timestamp>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub obs_stream_start: Option<Timestamp>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub obs_record_start: Option<Timestamp>,
    #[serde(default)]
    pub vod_offset_ms: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub latency_s: Option<f64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub recordings: Vec<Recording>,
}

/// What the platform reports about the broadcast when a session is created.
#[derive(Debug, Clone, Default)]
pub struct NewSession {
    pub video_id: String,
    pub live_chat_id: Option<String>,
    pub title: Option<String>,
    /// Slug or name of the series; none: the one used last.
    pub series: Option<String>,
}

/// An open session folder.
#[derive(Debug)]
pub struct Session {
    pub dir: PathBuf,
    pub meta: SessionMeta,
}

/// Episode number of the rehearse sessions of the first rehearse versions; they are still
/// recognised (and `series prune rehearse` removes them).
pub const REHEARSE_EPISODE: u32 = 0;

/// The series `aftercast rehearse` makes its sessions in.
pub const REHEARSE_SERIES: &str = "rehearse";

impl SessionMeta {
    /// Made by `aftercast rehearse`.
    pub fn is_rehearse(&self) -> bool {
        self.series == REHEARSE_SERIES || self.episode == REHEARSE_EPISODE
    }

    /// Made by `aftercast record`: OBS recorded, nothing was streamed (a project is
    /// `local`). Its times run on the recording, whose pauses OBS never wrote.
    pub fn is_recording(&self) -> bool {
        self.video_id.is_empty() && self.platform != "local"
    }
}

impl Session {
    /// Creates the folder for a new stream: allocates the next episode number, copies the
    /// seed README and writes `session.toml`.
    pub fn create(home: &Home, config: &Config, new: NewSession, now: Timestamp) -> Result<Self> {
        let state_path = home.state_file();
        let mut state = State::load(&state_path)?;
        let mut series = pick_series(&state, config, new.series.as_deref())?;
        let (session, rel) = Self::create_at(home, config, new, now, series.next_episode, &series)?;
        series.next_episode = session.meta.episode + 1;
        series.last_session = Some(config.paths.sessions.join(rel));
        state.series_put(config, &series);
        state.current_series = Some(series.slug);
        state.save(&state_path)?;
        Ok(session)
    }

    /// A draft of a new session: the folder exists so the session can be tried, but no
    /// episode number is used up and it is not the last session until [`Session::commit`].
    /// Quitting before that deletes the folder and leaves everything as it was. An episode
    /// whose folder is still there (a draft left by a crash) is skipped.
    pub fn create_draft(
        home: &Home,
        config: &Config,
        new: NewSession,
        now: Timestamp,
    ) -> Result<Self> {
        let state = State::load(&home.state_file())?;
        let series = pick_series(&state, config, new.series.as_deref())?;
        let mut episode = series.next_episode;
        while Self::name_taken(home, config, now, &series, episode) {
            episode += 1;
        }
        Self::create_at(home, config, new, now, episode, &series).map(|(s, _)| s)
    }

    fn name_taken(
        home: &Home,
        config: &Config,
        now: Timestamp,
        series: &Series,
        episode: u32,
    ) -> bool {
        let (year, name) = folder_name(config, now, series, episode);
        sessions_dir(home, config)
            .join(year)
            .join(name)
            .join("session.toml")
            .exists()
    }

    /// Makes a draft (or a resumed session) count: its episode number is used up and it
    /// becomes the last session.
    pub fn commit(&self, home: &Home, config: &Config) -> Result<()> {
        let state_path = home.state_file();
        let mut state = State::load(&state_path)?;
        let mut series = state.series_of(config, &self.meta.series);
        series.next_episode = series.next_episode.max(self.meta.episode + 1);
        if let Ok(rel) = self.dir.strip_prefix(sessions_dir(home, config)) {
            series.last_session = Some(config.paths.sessions.join(rel));
        }
        state.series_put(config, &series);
        state.current_series = Some(series.slug);
        state.save(&state_path)
    }

    /// A rehearse session: the next episode of the `rehearse` series (made when first
    /// needed). The series used last stays the same, so real commands never pick it.
    pub fn create_rehearse(
        home: &Home,
        config: &Config,
        new: NewSession,
        now: Timestamp,
    ) -> Result<Self> {
        let state_path = home.state_file();
        let mut state = State::load(&state_path)?;
        let mut series = match state.series_find(config, REHEARSE_SERIES) {
            Some(s) => s,
            None => state
                .series_add(config, "Rehearse", Some("REH"), Some("rehearse-ep"))
                .map_err(|_| Error::NoSeries(REHEARSE_SERIES.into()))?,
        };
        let mut episode = series.next_episode;
        while Self::name_taken(home, config, now, &series, episode) {
            episode += 1;
        }
        let (session, rel) = Self::create_at(home, config, new, now, episode, &series)?;
        series.next_episode = episode + 1;
        series.last_session = Some(config.paths.sessions.join(rel));
        state.series_put(config, &series);
        state.save(&state_path)?;
        Ok(session)
    }

    /// The sessions of series `slug`, oldest first.
    pub fn of_series(home: &Home, config: &Config, state: &State, slug: &str) -> Vec<Self> {
        Self::list(home, config)
            .into_iter()
            .filter(|s| {
                if s.meta.episode == REHEARSE_EPISODE && s.meta.series.is_empty() {
                    slug == REHEARSE_SERIES
                } else {
                    state.series_of(config, &s.meta.series).slug == slug
                }
            })
            .collect()
    }

    /// Deletes every session of series `slug` and starts its numbering over (`drop` also
    /// forgets the series, unless it is the channel's own). Returns how many were deleted.
    pub fn prune(home: &Home, config: &Config, slug: &str, drop: bool) -> Result<usize> {
        let state_path = home.state_file();
        let mut state = State::load(&state_path)?;
        let Some(mut series) = state.series_find(config, slug) else {
            return Err(Error::NoSeries(slug.into()));
        };
        let doomed = Self::of_series(home, config, &state, &series.slug);
        for s in &doomed {
            fs::remove_dir_all(&s.dir).map_err(Error::io(&s.dir))?;
        }
        series.next_episode = 1;
        series.last_session = None;
        state.series_put(config, &series);
        if drop && series.slug != crate::series::default_slug(config) {
            state.series.remove(&series.slug);
            if state.current_series.as_deref() == Some(series.slug.as_str()) {
                state.current_series = None;
            }
        }
        state.save(&state_path)?;
        Ok(doomed.len())
    }

    /// Creates the folder for episode `episode`; returns it with its path under the
    /// sessions folder (`<year>/<name>`).
    fn create_at(
        home: &Home,
        config: &Config,
        new: NewSession,
        now: Timestamp,
        episode: u32,
        series: &Series,
    ) -> Result<(Self, PathBuf)> {
        let (year, name) = folder_name(config, now, series, episode);
        let rel = PathBuf::from(year).join(&name);
        let dir = sessions_dir(home, config).join(&rel);
        fs::create_dir_all(dir.join(".render")).map_err(Error::io(&dir))?;

        // The series' own seed (`templates/<slug>/session-readme.md`) wins over the shared one.
        let templates = home.path(&config.paths.templates);
        let shared = templates.join(&config.readme.seed_template);
        let own = templates
            .join(&series.slug)
            .join(&config.readme.seed_template);
        let seed = if own.is_file() { own } else { shared };
        let readme = dir.join("README.md");
        if !readme.exists() {
            fs::copy(&seed, &readme).map_err(Error::io(&seed))?;
        }

        let session = Self {
            dir,
            meta: SessionMeta {
                schema_version: 1,
                id: ulid::Ulid::generate().to_string(),
                episode,
                series: series.slug.clone(),
                platform: "youtube".into(),
                video_id: new.video_id,
                live_chat_id: new.live_chat_id,
                title_at_start: new.title,
                language: None,
                whisper_model: None,
                created_at: now,
                status: Status::Created,
                anchors: Anchors {
                    session_start_wall: Some(now),
                    ..Anchors::default()
                },
            },
        };
        session.save()?;
        Ok((session, rel))
    }

    /// Opens an existing session folder.
    pub fn open(dir: &Path) -> Result<Self> {
        let path = dir.join("session.toml");
        let text = fs::read_to_string(&path).map_err(Error::io(&path))?;
        Ok(Self {
            dir: dir.to_path_buf(),
            meta: parse_toml(&path, &text)?,
        })
    }

    /// Finds the session for `video_id` under the sessions folder.
    pub fn find(home: &Home, config: &Config, video_id: &str) -> Result<Option<Self>> {
        let root = sessions_dir(home, config);
        for year in read_dirs(&root)? {
            for dir in read_dirs(&year)? {
                if !dir.join("session.toml").is_file() {
                    continue;
                }
                match Self::open(&dir) {
                    Ok(s) if s.meta.video_id == video_id => return Ok(Some(s)),
                    Ok(_) => {}
                    Err(e) => tracing::warn!("skipping session: {e}"),
                }
            }
        }
        Ok(None)
    }

    /// Every session, oldest first.
    pub fn list(home: &Home, config: &Config) -> Vec<Self> {
        let years = read_dirs(&sessions_dir(home, config)).unwrap_or_default();
        years
            .iter()
            .flat_map(|y| read_dirs(y).unwrap_or_default())
            .filter(|d| d.join("session.toml").is_file())
            .filter_map(|d| Self::open(&d).ok())
            .collect()
    }

    /// Deletes the session folder, then sets its series straight: the next episode is the
    /// one after the highest left (1 when none), and the last session the newest left.
    pub fn remove(self, home: &Home, config: &Config) -> Result<()> {
        fs::remove_dir_all(&self.dir).map_err(Error::io(&self.dir))?;
        let state_path = home.state_file();
        let mut state = State::load(&state_path)?;
        let series = state.series_of(config, &self.meta.series);
        Self::recount(home, config, &mut state, series);
        state.save(&state_path)
    }

    /// Moves the session to series `to`, as its next episode: the folder keeps its date and
    /// takes the series' prefix and number, the paths inside it follow, and both series are
    /// counted again. The YouTube video is not touched.
    pub fn move_to(mut self, home: &Home, config: &Config, to: &str) -> Result<Self> {
        let state_path = home.state_file();
        let mut state = State::load(&state_path)?;
        let from = state.series_of(config, &self.meta.series);
        let to = pick_series(&state, config, Some(to))?;
        if from.slug == to.slug {
            return Err(Error::CannotMove(format!("already in {}", to.slug)));
        }
        if self.meta.status == Status::Live {
            return Err(Error::CannotMove("the session is live".into()));
        }
        let old_name = self.name();
        // Was it the one commands pick when none is named?
        let was_current = state.series_current(config).slug == from.slug
            && from
                .last_session
                .as_ref()
                .is_some_and(|p| p.ends_with(&old_name));
        let created = self.meta.created_at;
        let mut episode = to.next_episode;
        while Self::name_taken(home, config, created, &to, episode) {
            episode += 1;
        }
        let (year, name) = folder_name(config, created, &to, episode);
        let dir = sessions_dir(home, config).join(year).join(&name);
        // The rename goes first: if something holds the folder open, nothing has changed.
        fs::rename(&self.dir, &dir).map_err(Error::io(&self.dir))?;
        self.dir = dir;
        repath(&self.dir, &old_name, &name)?;
        self.meta = Self::open(&self.dir)?.meta;
        self.meta.series = to.slug.clone();
        self.meta.episode = episode;
        self.save()?;

        Self::recount(home, config, &mut state, from);
        let slug = to.slug.clone();
        Self::recount(home, config, &mut state, to);
        if was_current {
            state.current_series = Some(slug);
        }
        state.save(&state_path)?;
        Ok(self)
    }

    /// A copy of the session as the next episode of its series, to edit another way: a
    /// project of its own, also when this is a stream. The clips are held once by both (they
    /// are never written to); what was exported and the edit's history stay behind.
    pub fn copy(&self, home: &Home, config: &Config) -> Result<Self> {
        let mut title = self.meta.title_at_start.clone().unwrap_or_default();
        title = format!("{} copy", title.trim()).trim().to_owned();
        let mut copy = Self::create(
            home,
            config,
            NewSession {
                title: Some(title),
                series: Some(self.meta.series.clone()).filter(|s| !s.is_empty()),
                ..NewSession::default()
            },
            Timestamp::now(),
        )?;
        let skip = [
            ".history",
            ".render",
            ".trash",
            "out",
            "session.toml",
            "media/scrub.mp4",
        ];
        let done = copy_files(&self.dir, &copy.dir, "", &skip)
            .and_then(|()| repath(&copy.dir, &self.name(), &copy.name()));
        if let Err(e) = done {
            // Nothing half copied stays behind.
            let _ = copy.remove(home, config);
            return Err(e);
        }
        copy.meta = SessionMeta {
            platform: "local".into(),
            video_id: String::new(),
            live_chat_id: None,
            language: self.meta.language.clone(),
            whisper_model: self.meta.whisper_model.clone(),
            status: Status::Ended,
            anchors: self.meta.anchors.clone(),
            ..copy.meta
        };
        copy.save()?;
        Ok(copy)
    }

    /// Sets a series' counters from the sessions it has on disk.
    fn recount(home: &Home, config: &Config, state: &mut State, mut series: Series) {
        let left = Self::of_series(home, config, state, &series.slug);
        series.next_episode = left.iter().map(|s| s.meta.episode).max().unwrap_or(0) + 1;
        series.last_session = left.last().and_then(|s| {
            s.dir
                .strip_prefix(sessions_dir(home, config))
                .ok()
                .map(|rel| config.paths.sessions.join(rel))
        });
        state.series_put(config, &series);
    }

    /// Rewrites `session.toml` atomically.
    pub fn save(&self) -> Result<()> {
        let text = toml::to_string(&self.meta).expect("session serializes to TOML");
        crate::write_atomic(&self.dir.join("session.toml"), text)
    }

    pub fn name(&self) -> String {
        self.dir
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned()
    }

    pub fn readme(&self) -> PathBuf {
        self.dir.join("README.md")
    }

    pub fn recordings_file(&self) -> PathBuf {
        self.dir.join("media/recordings.json")
    }

    pub fn events_file(&self) -> PathBuf {
        self.dir.join("events.jsonl")
    }

    pub fn render_dir(&self) -> PathBuf {
        self.dir.join(".render")
    }

    /// Replays `events.jsonl` into state and opens the log for appending (resume).
    pub fn replay(&self) -> Result<(SessionState, EventLog)> {
        let path = self.events_file();
        let state = SessionState::from_events(&read_events(&path)?);
        Ok((state, EventLog::open(&path)?))
    }
}

/// Copies what is in `from` to `to`, but for `skip` (relative to the session's folder, `rel`
/// being where these two are in it). Clips are linked, where the disk can.
fn copy_files(from: &Path, to: &Path, rel: &str, skip: &[&str]) -> Result<()> {
    fs::create_dir_all(to).map_err(Error::io(to))?;
    for entry in fs::read_dir(from).map_err(Error::io(from))? {
        let entry = entry.map_err(Error::io(from))?;
        let (path, name) = (entry.path(), entry.file_name());
        let inside = format!("{rel}{}", name.to_string_lossy());
        if skip.contains(&inside.as_str()) {
            continue;
        }
        let dest = to.join(&name);
        if path.is_dir() {
            copy_files(&path, &dest, &format!("{inside}/"), skip)?;
        } else if rel != "media/clips/" || fs::hard_link(&path, &dest).is_err() {
            fs::copy(&path, &dest).map_err(Error::io(&path))?;
        }
    }
    Ok(())
}

/// Renames `old` to `new` in the records that hold full paths into the session folder
/// (recordings, events, master.json and the like). README and media are left alone.
fn repath(dir: &Path, old: &str, new: &str) -> Result<()> {
    for sub in ["", "media", "derived", "ai"] {
        let Ok(entries) = fs::read_dir(dir.join(sub)) else {
            continue;
        };
        for path in entries.filter_map(|e| e.ok().map(|e| e.path())) {
            let ext = path.extension().and_then(|e| e.to_str());
            if !matches!(ext, Some("toml" | "json" | "jsonl")) {
                continue;
            }
            let text = fs::read_to_string(&path).map_err(Error::io(&path))?;
            if text.contains(old) {
                crate::write_atomic(&path, text.replace(old, new))?;
            }
        }
    }
    Ok(())
}

/// The series `arg` names, else the one used last.
fn pick_series(state: &State, config: &Config, arg: Option<&str>) -> Result<Series> {
    match arg {
        None => Ok(state.series_current(config)),
        Some(a) => state
            .series_find(config, a)
            .ok_or_else(|| Error::NoSeries(a.into())),
    }
}

/// A session folder's year and name: `2026`, `2026-11-19_ep042` (the series' prefix).
fn folder_name(config: &Config, now: Timestamp, series: &Series, episode: u32) -> (String, String) {
    let local = now.datetime().with_timezone(&chrono::Local);
    let name = format!(
        "{}_{}{:0pad$}",
        local.format("%Y-%m-%d"),
        series.prefix,
        episode,
        pad = config.channel.episode_pad
    );
    (local.format("%Y").to_string(), name)
}

pub fn sessions_dir(home: &Home, config: &Config) -> PathBuf {
    home.path(&config.paths.sessions)
}

/// Subfolders of `dir`, sorted; a missing folder has none.
fn read_dirs(dir: &Path) -> Result<Vec<PathBuf>> {
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(Error::io(dir)(e)),
    };
    let mut dirs: Vec<PathBuf> = entries
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.is_dir())
        .collect();
    dirs.sort();
    Ok(dirs)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn setup() -> (tempfile::TempDir, Home, Config) {
        let dir = tempfile::tempdir().unwrap();
        let home = Home::new(dir.path());
        home.init().unwrap();
        (dir, home, Config::default())
    }

    fn new(id: &str) -> NewSession {
        NewSession {
            video_id: id.into(),
            live_chat_id: Some("chat".into()),
            title: Some("IDD #001".into()),
            series: None,
        }
    }

    #[test]
    fn create_allocates_episodes_and_find_locates_them() {
        let (_tmp, home, config) = setup();
        let now: Timestamp = "2026-11-19T09:30:02.114Z".parse().unwrap();
        let a = Session::create(&home, &config, new("aaaaaaaaaaa"), now).unwrap();
        let b = Session::create(&home, &config, new("bbbbbbbbbbb"), now).unwrap();
        assert_eq!((a.meta.episode, b.meta.episode), (1, 2));
        assert!(a.name().ends_with("_ep001"), "{}", a.name());
        assert!(a.readme().is_file());
        assert!(a.render_dir().is_dir());

        let state = State::load(&home.state_file()).unwrap();
        assert_eq!(state.next_episode, 3);
        assert!(state.last_session.unwrap().ends_with(b.name()));

        let found = Session::find(&home, &config, "bbbbbbbbbbb")
            .unwrap()
            .unwrap();
        assert_eq!(found.meta, b.meta);
        assert!(
            Session::find(&home, &config, "ccccccccccc")
                .unwrap()
                .is_none()
        );
    }

    #[test]
    fn series_count_apart_and_removing_resets_the_counter() {
        let (_tmp, home, config) = setup();
        let now: Timestamp = "2026-11-19T09:30:02.114Z".parse().unwrap();
        let state_path = home.state_file();
        let mut state = State::load(&state_path).unwrap();
        state
            .series_add(&config, "Rust Deep Dives", None, None)
            .unwrap();
        state.save(&state_path).unwrap();

        let a = Session::create(&home, &config, new("aaaaaaaaaaa"), now).unwrap();
        let mut other = new("bbbbbbbbbbb");
        other.series = Some("rdd".into());
        let b = Session::create(&home, &config, other, now).unwrap();
        let c = Session::create(&home, &config, new("ccccccccccc"), now).unwrap();
        assert_eq!((a.meta.episode, b.meta.episode, c.meta.episode), (1, 1, 2));
        assert_eq!(b.name(), "2026-11-19_rust-deep-dives-ep001");
        // The series used last is the default for the next one.
        assert_eq!(c.meta.series, "rust-deep-dives");
        assert!(
            Session::create(
                &home,
                &config,
                NewSession {
                    series: Some("nope".into()),
                    ..new("d")
                },
                now
            )
            .is_err()
        );

        let d = Session::create(&home, &config, new("ddddddddddd"), now).unwrap();
        assert_eq!(d.meta.episode, 3);
        d.remove(&home, &config).unwrap();
        c.remove(&home, &config).unwrap();
        let state = State::load(&state_path).unwrap();
        let rdd = state.series_find(&config, "rdd").unwrap();
        assert_eq!(rdd.next_episode, 2);
        assert!(rdd.last_session.unwrap().ends_with(b.name()));
        assert_eq!(state.next_episode, 2); // the channel's series is untouched
        b.remove(&home, &config).unwrap();
        let state = State::load(&state_path).unwrap();
        let rdd = state.series_find(&config, "rdd").unwrap();
        assert_eq!((rdd.next_episode, rdd.last_session), (1, None));
        assert_eq!(Session::list(&home, &config).len(), 1);
    }

    #[test]
    fn moving_renames_renumbers_and_recounts() {
        let (_tmp, home, config) = setup();
        let now: Timestamp = "2026-11-19T09:30:02.114Z".parse().unwrap();
        let state_path = home.state_file();
        let mut state = State::load(&state_path).unwrap();
        state
            .series_add(&config, "Rust Deep Dives", None, None)
            .unwrap();
        state.save(&state_path).unwrap();
        let mut first = new("aaaaaaaaaaa");
        first.series = Some("rdd".into());
        let a = Session::create(&home, &config, first, now).unwrap();
        let b = Session::create(&home, &config, new("bbbbbbbbbbb"), now).unwrap();
        fs::create_dir_all(b.dir.join("media")).unwrap();
        fs::write(b.recordings_file(), format!("x/{}/media/v.mp4", b.name())).unwrap();

        let old_dir = b.dir.clone();
        let moved = b.move_to(&home, &config, "idd").unwrap();
        assert_eq!(moved.name(), "2026-11-19_ep001");
        assert_eq!((moved.meta.episode, moved.meta.series.as_str()), (1, "idd"));
        assert!(!old_dir.exists());
        assert_eq!(
            fs::read_to_string(moved.recordings_file()).unwrap(),
            "x/2026-11-19_ep001/media/v.mp4"
        );
        let state = State::load(&state_path).unwrap();
        let rdd = state.series_find(&config, "rdd").unwrap();
        assert_eq!(rdd.next_episode, 2);
        assert!(rdd.last_session.unwrap().ends_with(a.name()));
        assert_eq!(state.next_episode, 2);
        assert_eq!(state.series_current(&config).slug, "idd");
        assert!(moved.move_to(&home, &config, "idd").is_err());
    }

    #[test]
    fn session_toml_validates_against_schema() {
        let (_tmp, home, config) = setup();
        let mut s = Session::create(
            &home,
            &config,
            new("abcdefghijk"),
            "2026-11-19T09:30:02.114Z".parse().unwrap(),
        )
        .unwrap();
        s.meta.anchors.yt_actual_start = Some("2026-11-19T09:28:55Z".parse().unwrap());
        s.meta.anchors.latency_s = Some(4.2);
        s.save().unwrap();

        let reopened = Session::open(&s.dir).unwrap();
        assert_eq!(reopened.meta, s.meta);

        let text = fs::read_to_string(s.dir.join("session.toml")).unwrap();
        let json = serde_json::to_value(toml::from_str::<toml::Value>(&text).unwrap()).unwrap();
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../schemas/session.schema.json"
        );
        let schema = serde_json::from_str(&fs::read_to_string(path).unwrap()).unwrap();
        let v = jsonschema::options()
            .should_validate_formats(true)
            .build(&schema)
            .unwrap();
        let errors: Vec<String> = v.iter_errors(&json).map(|e| e.to_string()).collect();
        assert!(errors.is_empty(), "{json}: {errors:?}");
    }
}
