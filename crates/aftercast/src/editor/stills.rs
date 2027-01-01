//! What the page shows of files that it cannot make itself: one exact frame, a small picture,
//! one of several sound tracks. Each is made once and kept.

use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::process::Command;

use ac_render::seq::{self, MediaKind};

use super::{App, fs};
use crate::board_cmd;

/// The frame as a JPEG of the project, made the first time it is asked for. A picture is
/// itself. `at`: seconds into the clip's source.
pub(super) fn still(app: &App, clip: &str, at: f64) -> Result<PathBuf, String> {
    let ctx = app.ctx()?;
    let s = seq::load(&ctx.place)?;
    let cat = crate::assets_cmd::open(&app.home).ok();
    let media = board_cmd::media_in(cat.as_ref(), &ctx.dir, &s).remove(clip);
    let m = media.ok_or("The clip's file is not there")?;
    match m.kind {
        MediaKind::Image | MediaKind::Gif => return Ok(m.path),
        MediaKind::Audio => return Err("A sound has no picture".into()),
        MediaKind::Video => {}
    }
    let at = m.at(at).max(0.0);
    let way = m.read.filters() + "scale='min(1280,iw)':-2";
    let ffmpeg = |to: &Path| {
        let mut c = Command::new(&ctx.config.paths.ffmpeg);
        c.args(["-v", "error", "-y", "-ss", &format!("{at:.4}"), "-i"])
            .arg(&m.path)
            .args(["-frames:v", "1", "-vf", &way, "-q:v", "3"])
            .arg(to);
        c
    };
    let name = format!("{:016x}-{:.0}.jpg", of(&m.path, &way), at * 1e4);
    once(&ctx.derived("frames/cuts"), &name, ffmpeg)
}

/// A small picture of a file, for a list of them: of a video, a second into it.
pub(super) fn small(app: &App, path: &Path, at: f64) -> Result<PathBuf, String> {
    let ctx = app.ctx()?;
    let kind = ac_library::assets::kind_of(path);
    let way = "scale='min(320,iw)':-2";
    let ffmpeg = |to: &Path| {
        let mut c = Command::new(&ctx.config.paths.ffmpeg);
        c.args(["-v", "error", "-y"]);
        if kind == Some("video") {
            c.args(["-ss", &format!("{at:.3}")]);
        }
        c.arg("-i")
            .arg(path)
            .args(["-frames:v", "1", "-vf", way, "-q:v", "5"])
            .arg(to);
        c
    };
    let name = format!("{:016x}-{:.0}.jpg", of(path, way), at * 1e3);
    once(&ctx.derived("frames/files"), &name, ffmpeg)
}

/// One sound track of a file by itself.
pub(super) fn track(app: &App, path: &Path, n: u32) -> Result<PathBuf, String> {
    let ctx = app.ctx()?;
    let ffmpeg = |to: &Path| {
        let mut c = Command::new(&ctx.config.paths.ffmpeg);
        c.args(["-v", "error", "-y", "-i"]).arg(path);
        c.args([
            "-vn",
            "-map",
            &format!("0:a:{n}"),
            "-c:a",
            "aac",
            "-b:a",
            "192k",
        ])
        .arg(to);
        c
    };
    once(
        &ctx.derived("tracks"),
        &format!("{:016x}-{n}.m4a", of(path, "")),
        ffmpeg,
    )
}

/// What a file is, and what is done to it, in a number: another file there is another number.
fn of(path: &Path, way: &str) -> u64 {
    let mut h = DefaultHasher::new();
    (path, way).hash(&mut h);
    let about = path.metadata().ok();
    about.map(|d| (d.len(), d.modified().ok())).hash(&mut h);
    h.finish()
}

/// A file of the project made by ffmpeg the first time it is asked for.
fn once(dir: &Path, name: &str, ffmpeg: impl FnOnce(&Path) -> Command) -> Result<PathBuf, String> {
    let to = dir.join(name);
    if to.is_file() {
        return Ok(to);
    }
    fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    // Its own name until it is whole: two asks at once do not meet.
    let part = dir.join(format!("part-{}-{name}", own_name()));
    let made = (ffmpeg(&part).output()).map_err(|e| format!("ffmpeg did not start: {e}"))?;
    if !part.is_file() {
        let why = String::from_utf8_lossy(&made.stderr).trim().to_owned();
        return Err(if why.is_empty() {
            "There is nothing there".into()
        } else {
            why
        });
    }
    fs::rename(&part, &to).map_err(|e| e.to_string())?;
    Ok(to)
}

/// A name no other ask has while this program runs.
fn own_name() -> String {
    use std::sync::atomic::{AtomicU64, Ordering};
    static N: AtomicU64 = AtomicU64::new(0);
    format!(
        "{}-{}",
        std::process::id(),
        N.fetch_add(1, Ordering::Relaxed)
    )
}
