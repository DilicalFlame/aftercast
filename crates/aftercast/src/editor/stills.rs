//! One exact frame of what a clip plays, as the export shows it: for looking at a cut.

use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::path::PathBuf;
use std::process::Command;

use ac_render::seq::{self, MediaKind};

use super::{App, fs};
use crate::board_cmd;

/// The frame as a JPEG of the project, made the first time it is asked for. A picture is
/// itself. `at`: seconds into the clip's source.
pub(super) fn still(app: &App, clip: &str, at: f64) -> Result<PathBuf, String> {
    let ctx = app.ctx()?;
    let s = seq::load(&ctx.dir)?;
    let cat = crate::assets_cmd::open(&app.home).ok();
    let media = board_cmd::media_in(cat.as_ref(), &ctx.dir, &s).remove(clip);
    let m = media.ok_or("The clip's file is not there")?;
    match m.kind {
        MediaKind::Image | MediaKind::Gif => return Ok(m.path),
        MediaKind::Audio => return Err("A sound has no picture".into()),
        MediaKind::Video => {}
    }
    let at = (m.from + at).max(0.0);
    let mut h = DefaultHasher::new();
    m.path.hash(&mut h);
    m.path
        .metadata()
        .ok()
        .map(|d| (d.len(), d.modified().ok()))
        .hash(&mut h);
    let dir = ctx.derived("frames/cuts");
    let to = dir.join(format!("{:016x}-{:.0}.jpg", h.finish(), at * 1e4));
    if to.is_file() {
        return Ok(to);
    }
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    // Its own name until it is whole: two asks at once do not meet.
    let part = dir.join(format!("{}.part.jpg", own_name()));
    let made = Command::new(&ctx.config.paths.ffmpeg)
        .args(["-v", "error", "-y", "-ss", &format!("{at:.4}"), "-i"])
        .arg(&m.path)
        .args([
            "-frames:v",
            "1",
            "-vf",
            "scale='min(1280,iw)':-2",
            "-q:v",
            "3",
        ])
        .arg(&part)
        .output()
        .map_err(|e| format!("ffmpeg did not start: {e}"))?;
    if !part.is_file() {
        let why = String::from_utf8_lossy(&made.stderr).trim().to_owned();
        return Err(if why.is_empty() {
            "There is no picture there".into()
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
