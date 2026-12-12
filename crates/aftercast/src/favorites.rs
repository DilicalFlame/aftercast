//! Favourites: clips kept in the aftercast folder, to put on any project's video again.
//! `<home>/favorites/<name>.json` holds them, timed from where the first came on, and
//! `favorites/files/` the pictures and sounds they were made with.

use std::fs;
use std::path::{Path, PathBuf};

use ac_post::Ctx;
use ac_render::edit::{self, Seg};
use ac_render::seq::{self, Clip, Sequence, TrackKind};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Favorite {
    pub name: String,
    pub clips: Vec<Kept>,
}

/// A clip and the kind of track it lay on. Its `start` and `end` are seconds of video from
/// the start of the favourite.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Kept {
    pub kind: TrackKind,
    pub clip: Clip,
}

/// The second of the recording that plays at second `at` of the video, and back.
pub fn recorded_at(plan: &[Seg], at: f64) -> f64 {
    let mut left = at.max(0.0);
    for s in plan {
        let plays = (s.end - s.start) / s.speed;
        if left < plays {
            return s.start + left * s.speed;
        }
        left -= plays;
    }
    plan.last().map_or(at, |s| s.end)
}

pub fn played_at(plan: &[Seg], recorded: f64) -> f64 {
    plan.iter()
        .map(|s| (recorded.clamp(s.start, s.end) - s.start) / s.speed)
        .sum()
}

/// The segments the project's video is made of, with what it goes on for after the recording.
pub fn plan(ctx: &mut Ctx, dir: &Path) -> Result<Vec<Seg>, String> {
    let s = seq::load(dir)?;
    let recorded = ctx.master().map_err(|e| e.to_string())?.duration_s;
    let plan = edit::plan_for(ctx).map_err(|e| e.to_string())?;
    Ok(seq::with_tail(plan, recorded, s.tail))
}

fn folder(home: &Path) -> PathBuf {
    home.join("favorites")
}

fn file_of(home: &Path, name: &str) -> Result<PathBuf, String> {
    let slug: String = name
        .trim()
        .chars()
        .map(|c| {
            if c.is_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .take(60)
        .collect();
    if slug.trim_matches('-').is_empty() {
        return Err("a favourite needs a name".into());
    }
    Ok(folder(home).join(format!("{slug}.json")))
}

pub fn list(home: &Path) -> Vec<Favorite> {
    let mut out: Vec<Favorite> = fs::read_dir(folder(home))
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x == "json"))
        .filter_map(|e| serde_json::from_str(&fs::read_to_string(e.path()).ok()?).ok())
        .collect();
    out.sort_by_key(|f| f.name.to_lowercase());
    out
}

/// Keeps the clips `ids` of the project at `dir` under `name`, over one of that name.
pub fn save(
    home: &Path,
    dir: &Path,
    plan: &[Seg],
    name: &str,
    ids: &[String],
) -> Result<(), String> {
    let s = seq::load(dir)?;
    let chosen: Vec<&Clip> = s.clips.iter().filter(|c| ids.contains(&c.id)).collect();
    let first = chosen
        .iter()
        .map(|c| played_at(plan, c.start))
        .fold(f64::MAX, f64::min);
    if chosen.is_empty() {
        return Err("no such clips on the timeline".into());
    }
    let files = folder(home).join("files");
    fs::create_dir_all(&files).map_err(|e| e.to_string())?;
    let mut clips = Vec::new();
    for c in chosen {
        let mut clip = c.clone();
        if let Some(file) = &c.file {
            // Kept beside the favourites, whatever becomes of the project.
            let from = dir.join(file);
            let name = from
                .file_name()
                .ok_or_else(|| format!("{file}: not a file"))?;
            fs::copy(&from, files.join(name)).map_err(|e| format!("{file}: {e}"))?;
            clip.file = Some(name.to_string_lossy().into_owned());
        }
        clip.start = played_at(plan, c.start) - first;
        clip.end = played_at(plan, c.end) - first;
        clip.into = None;
        clip.scene = None;
        let kind = s
            .tracks
            .iter()
            .find(|t| t.id == c.track)
            .map_or(TrackKind::Video, |t| t.kind);
        clips.push(Kept { kind, clip });
    }
    let kept = Favorite {
        name: name.trim().into(),
        clips,
    };
    let text = serde_json::to_string_pretty(&kept).map_err(|e| e.to_string())?;
    fs::write(file_of(home, name)?, text).map_err(|e| e.to_string())
}

pub fn remove(home: &Path, name: &str) -> Result<(), String> {
    fs::remove_file(file_of(home, name)?).map_err(|e| format!("{name}: {e}"))
}

/// The video track new elements go on: the first that is not the scenes', made when needed.
fn over(s: &mut Sequence) -> String {
    let video: Vec<_> = s
        .tracks
        .iter()
        .filter(|t| t.kind == TrackKind::Video)
        .collect();
    if video.len() > 1
        && let Some(t) = video[..video.len() - 1].iter().find(|t| !t.lock)
    {
        return t.id.clone();
    }
    let id = format!("v{}", video.len() + 1);
    s.tracks.insert(
        0,
        seq::Track {
            id: id.clone(),
            kind: TrackKind::Video,
            name: "Elements".into(),
            off: false,
            lock: false,
            gain: 1.0,
        },
    );
    id
}

/// Puts a favourite on the project's timeline at second `at` of the video, as a group.
/// Returns the new clips' ids.
pub fn put(
    home: &Path,
    dir: &Path,
    plan: &[Seg],
    name: &str,
    at: f64,
) -> Result<Vec<String>, String> {
    let text =
        fs::read_to_string(file_of(home, name)?).map_err(|_| format!("no favourite {name:?}"))?;
    let kept: Favorite = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    let mut s = seq::load(dir)?;
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis());
    let group = (kept.clips.len() > 1).then(|| format!("g{stamp:x}"));
    let mut ids = Vec::new();
    for (n, k) in kept.clips.into_iter().enumerate() {
        let mut clip = k.clip;
        let same = s
            .tracks
            .iter()
            .any(|t| t.id == clip.track && t.kind == k.kind && !t.lock);
        if !same {
            clip.track = match k.kind {
                TrackKind::Video => over(&mut s),
                TrackKind::Audio => s
                    .tracks
                    .iter()
                    .find(|t| t.kind == TrackKind::Audio)
                    .map(|t| t.id.clone())
                    .ok_or("the timeline has no audio track")?,
            };
        }
        if let Some(file) = &clip.file {
            let here = format!("elements/{file}");
            fs::create_dir_all(dir.join("elements")).map_err(|e| e.to_string())?;
            fs::copy(folder(home).join("files").join(file), dir.join(&here))
                .map_err(|e| format!("{file}: {e}"))?;
            clip.file = Some(here);
        }
        clip.id = format!("f{stamp:x}{n}");
        (clip.start, clip.end) = (
            recorded_at(plan, at + clip.start),
            recorded_at(plan, at + clip.end),
        );
        clip.group = group.clone();
        ids.push(clip.id.clone());
        s.clips.push(clip);
    }
    seq::save(dir, &s)?;
    Ok(ids)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn video_and_recording_seconds_cross_a_cut() {
        let seg = |start, end| Seg {
            start,
            end,
            speed: 1.0,
        };
        let plan = [seg(0.0, 2.0), seg(5.0, 9.0)];
        assert_eq!(recorded_at(&plan, 3.0), 6.0);
        assert_eq!(played_at(&plan, 6.0), 3.0);
        assert_eq!(recorded_at(&plan, 99.0), 9.0);
    }
}
