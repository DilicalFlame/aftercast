//! Projects: a video or audio made outside a stream, as the next episode of a series. Its
//! folder is an ordinary session folder (same numbering, README, `post`, `render`, MCP),
//! not tied to a YouTube video, whose media are files you bring instead of OBS recordings.

use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};

use ac_core::config::Config;
use ac_core::recordings::Recordings;
use ac_core::session::{NewSession, Session, Status};
use ac_core::state::State;
use ac_core::time::{Recording, Timestamp};
use ac_core::{Home, exit};

use crate::error::{AppError, Result};

/// What a project is called and how it is transcribed (none: the config's defaults).
#[derive(Default)]
pub struct Meta {
    pub title: Option<String>,
    pub language: Option<String>,
    pub whisper_model: Option<String>,
}

/// Makes a project in `series` (default: the current one) and adds `files` to it.
pub fn new(
    home: &Home,
    config_path: &Path,
    series: Option<&str>,
    meta: Meta,
    files: &[PathBuf],
) -> Result<Session> {
    let config = Config::load(config_path)?;
    let now = Timestamp::now();
    let mut session = Session::create(
        home,
        &config,
        NewSession {
            title: meta.title,
            series: series.map(str::to_owned),
            ..NewSession::default()
        },
        now,
    )?;
    session.meta.platform = "local".into();
    session.meta.status = Status::Ended;
    session.meta.language = meta.language;
    session.meta.whisper_model = meta.whisper_model;
    session.save()?;
    let ctx = ac_template::series_ctx(home, &config, &session.meta.series);
    if let Err(e) =
        ac_template::series::seed_files(home, &config, &session.dir, &session.meta, &ctx)
    {
        tracing::warn!("seeding the project folder: {e}");
    }
    add(&session, files)?;
    Ok(session)
}

/// Adds media files to a project, in order, where they are (nothing is copied).
pub fn add(session: &Session, files: &[PathBuf]) -> Result<()> {
    let path = session.recordings_file();
    let mut recs = Recordings::load(&path)?;
    let now = Timestamp::now();
    for f in files {
        let abs = std::path::absolute(f)?;
        if !abs.is_file() {
            return Err(AppError::Usage(format!("no file {}", abs.display())));
        }
        recs.files.push(Recording {
            path: abs.to_string_lossy().into_owned(),
            start: now,
            stop: None,
            pauses: Vec::new(),
        });
    }
    recs.save(&path)?;
    Ok(())
}

/// Takes a media file out of a project's list; `post --only ingest --force` joins the rest.
pub fn drop_file(session: &Session, file: &Path) -> Result<()> {
    let path = session.recordings_file();
    let mut recs = Recordings::load(&path)?;
    let abs = std::path::absolute(file)?;
    let before = recs.files.len();
    recs.files.retain(|r| Path::new(&r.path) != abs);
    if recs.files.len() == before {
        let has: Vec<_> = recs.files.iter().map(|r| r.path.as_str()).collect();
        return Err(AppError::Usage(format!(
            "{} is not in the project, which has: {}",
            abs.display(),
            has.join(", ")
        )));
    }
    recs.save(&path)?;
    Ok(())
}

/// `aftercast project new`: prints the folder and what to do next.
pub fn new_cmd(
    home: &Home,
    config_path: &Path,
    series: Option<&str>,
    meta: Meta,
    files: &[PathBuf],
) -> Result<u8> {
    let s = new(home, config_path, series, meta, files)?;
    println!("project {} made: {}", s.name(), s.dir.display());
    hint(&s, !files.is_empty());
    Ok(exit::OK)
}

fn hint(s: &Session, has_media: bool) {
    if !has_media {
        println!(
            "add media with: aftercast project add <files> --project {}",
            s.name()
        );
    }
    println!(
        "transcribe with: aftercast post {}   (then clips: aftercast render)",
        s.name()
    );
}

/// The start menu's project flow, once the series is chosen: asks a title and the media
/// files, makes the project and offers to transcribe it now. Returns the folder to post, if
/// the answer was yes.
pub fn ask(home: &Home, config_path: &Path, series: &str) -> Result<Option<PathBuf>> {
    let title = line("Title (Enter for none): ")?;
    let language = line("Spoken language, e.g. hi or en (Enter for the default): ")?;
    let files = split_paths(&line("Media files (drop them here, Enter for none): ")?);
    let some = |s: String| Some(s).filter(|s| !s.is_empty());
    let meta = Meta {
        title: some(title),
        language: some(language),
        whisper_model: None,
    };
    let s = new(home, config_path, Some(series), meta, &files)?;
    println!("project {} made: {}", s.name(), s.dir.display());
    if files.is_empty() {
        hint(&s, false);
        return Ok(None);
    }
    let yes = line("Transcribe it now? [Y/n] ")?;
    if yes.is_empty() || yes.eq_ignore_ascii_case("y") {
        return Ok(Some(s.dir));
    }
    hint(&s, true);
    Ok(None)
}

fn line(prompt: &str) -> Result<String> {
    print!("{prompt}");
    std::io::stdout().flush()?;
    let mut text = String::new();
    std::io::stdin().lock().read_line(&mut text)?;
    Ok(text.trim().to_owned())
}

/// Paths as a terminal pastes dropped files: separated by spaces, quoted when they hold one
/// (`"a b.mp4" c.wav`, PowerShell's `& 'a b.mp4'` too).
fn split_paths(text: &str) -> Vec<PathBuf> {
    let text = text.trim().trim_start_matches("& ");
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut quote = None;
    for c in text.chars() {
        match (quote, c) {
            (None, '"' | '\'') => quote = Some(c),
            (Some(q), c) if c == q => quote = None,
            (None, c) if c.is_whitespace() => {
                if !cur.is_empty() {
                    out.push(PathBuf::from(std::mem::take(&mut cur)));
                }
            }
            _ => cur.push(c),
        }
    }
    if !cur.is_empty() {
        out.push(PathBuf::from(cur));
    }
    out
}

/// Slugs, and (name, detail) items for the picker.
type Choices = (Vec<String>, Vec<(String, String)>);

/// The series to pick from in the start menu, the current one first and selected.
pub fn series_choices(home: &Home, config: &Config) -> Result<Choices> {
    let state = State::load(&home.state_file())?;
    let current = state.series_current(config).slug;
    let mut list: Vec<_> = state
        .series_list(config)
        .into_iter()
        .filter(|s| s.slug != ac_core::session::REHEARSE_SERIES)
        .collect();
    list.sort_by_key(|s| s.slug != current);
    let items = list
        .iter()
        .map(|s| {
            let last = if s.slug == current { ", used last" } else { "" };
            (
                s.name.clone(),
                format!("{}, next #{}{last}", s.slug, s.next_episode),
            )
        })
        .collect();
    Ok((list.into_iter().map(|s| s.slug).collect(), items))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dropped_paths_split_on_spaces_outside_quotes() {
        let p = |v: &[&str]| v.iter().map(PathBuf::from).collect::<Vec<_>>();
        assert_eq!(
            split_paths(r#""P:\My Videos\a b.mp4" C:\c.wav"#),
            p(&[r"P:\My Videos\a b.mp4", r"C:\c.wav"])
        );
        assert_eq!(split_paths("& 'D:\\x y.mkv'"), p(&["D:\\x y.mkv"]));
        assert!(split_paths("  ").is_empty());
    }
}
