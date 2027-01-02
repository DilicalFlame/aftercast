//! `aftercast board`: a storyboard (`ai/storyboard.json`, written by Claude or by hand) made
//! into the timeline (`ai/timeline.json`) without a model: each scene's picture is found in
//! the project's branches of the library, then in the whole library, then online (it is
//! downloaded into `found/<project>`); its sounds the same way, or made by the sound kit;
//! a music bed under it all, ducking under the voice. Then the timeline renders, low
//! resolution to watch or full size to keep.

mod fill;
mod media;
mod paste;
mod voice;

pub(crate) use fill::*;
pub(crate) use media::*;
pub(crate) use paste::*;
pub(crate) use voice::*;

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use ac_core::config::Config;
use ac_core::home::Home;
use ac_library::assets::{self as lib, Asset, Catalog, Filter};
use ac_post::Ctx;
use ac_render::edit::{self, Chunks, Seg};
use ac_render::seq::{self, Clip, Fit, Media, MediaKind, Move};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::assets_cmd::{self, Report};
use crate::cli::BoardAction as A;
use crate::error::{AppError, Result};
use crate::fetch::{self, Source};

pub const BOARD: &str = "ai/storyboard.json";
/// A picture scoring below this against its scene's words is no match (SigLIP's
/// picture-text likeness).
const MIN_SCORE: f32 = 0.06;
/// The longest sound effect laid in, in seconds.
const SOUND_MAX_S: f64 = 6.0;
/// What the sound kit makes (`motion.py synth`), by the words that ask for it.
const KIT: &[(&str, &str)] = &[
    ("whoosh", "whoosh 2"),
    ("swish", "whoosh 1"),
    ("swoosh", "whoosh 2"),
    ("pass", "whoosh 3"),
    ("pop", "pop"),
    ("tick", "tick"),
    ("click", "tick"),
    ("hit", "soft hit"),
    ("thud", "soft hit"),
    ("boom", "soft hit"),
    ("shutter", "shutter"),
    ("camera", "shutter"),
    ("riser", "riser"),
    ("rise", "riser"),
    ("air", "air bed"),
    ("wind", "air bed"),
];

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Board {
    /// The look of the whole, in a few words.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub style: String,
    /// What to look for as the music under it all.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub music: Option<String>,
    #[serde(default)]
    pub scenes: Vec<Scene>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Scene {
    /// The line it starts on (`aftercast edit text` numbers them: C12 is 12).
    pub line: usize,
    /// The line it ends with, when it ends before the next scene (over a video the
    /// recording shows again after it). None: it runs to the next scene.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub until: Option<usize>,
    /// What is seen, for the owner.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub look: String,
    /// The words to find its picture by (English, what is in the picture).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub find: String,
    #[serde(default, rename = "move")]
    pub motion: Move,
    /// The transition into it (see `aftercast board transitions`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub into: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fit: Option<Fit>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sounds: Vec<Sound>,
    /// An animation made for it (`ai/motion/<name>`): its latest render is the picture.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub make: Option<String>,
    /// The asset chosen, by hand or by `fill`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub asset: Option<i64>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Sound {
    pub find: String,
    /// Seconds after the scene starts (less than 0: before it, leading into it).
    #[serde(default)]
    pub at: f64,
    #[serde(default = "sound_gain")]
    pub gain: f64,
}

fn sound_gain() -> f64 {
    0.7
}

fn usage(msg: impl Into<String>) -> AppError {
    AppError::Usage(msg.into())
}

pub fn load(dir: &Path) -> std::result::Result<Board, String> {
    let path = dir.join(BOARD);
    match std::fs::read_to_string(&path) {
        Ok(t) => serde_json::from_str(&t).map_err(|e| format!("{}: {e}", path.display())),
        Err(_) => Ok(Board::default()),
    }
}

fn save(dir: &Path, board: &Board) -> std::result::Result<(), String> {
    let text = serde_json::to_string_pretty(board).map_err(|e| e.to_string())?;
    std::fs::write(dir.join(BOARD), text).map_err(|e| e.to_string())
}

pub fn run(home: &Home, config_path: &Path, session: Option<&str>, action: A) -> Result<u8> {
    let config = Config::load(config_path)?;
    let dir = crate::session_dir(home, &config, session)?;
    match action {
        A::Show => show(&dir)?,
        A::Swap { clip, asset } => {
            let found = assets_cmd::open(home)
                .map_err(usage)?
                .get(asset)
                .map_err(|e| usage(e.to_string()))?;
            let found = found.ok_or_else(|| usage(format!("no asset {asset} in the library")))?;
            let mut s = seq::load(&dir).map_err(usage)?;
            let name = found.caption.or(found.title).unwrap_or_default();
            swap(&mut s, &clip, asset, &name).map_err(usage)?;
            seq::save(&dir, &s).map_err(usage)?;
            println!("{clip} now plays a{asset} {name}");
        }
        A::Transitions => {
            println!("{}", seq::TRANSITIONS.join("  "));
            println!("moves: none in out left right up down");
        }
        A::Fill {
            again,
            offline,
            videos,
        } => {
            let ctx = Ctx::open(home.clone(), Config::load(config_path)?, &dir).map_err(usage)?;
            let opts = Fill {
                again,
                online: !offline,
                videos,
            };
            let lines =
                assets_cmd::with_bars(|r| fill(home, &config, &ctx, &opts, r)).map_err(usage)?;
            for l in lines {
                println!("{l}");
            }
        }
        A::Paste {
            source,
            from,
            to,
            at,
        } => {
            let time = |t: &str| {
                clock(t).ok_or_else(|| usage(format!("{t:?} is not a time: seconds, or 1:02:03")))
            };
            let from = from.as_deref().map(time).transpose()?.unwrap_or(0.0);
            let to = to.as_deref().map(time).transpose()?;
            let at = at
                .as_deref()
                .filter(|a| *a != "end")
                .map(time)
                .transpose()?;
            let ctx = Ctx::open(home.clone(), config, &dir).map_err(usage)?;
            let part = [(from, to.unwrap_or(f64::MAX))];
            let (at, length) = paste(home, config_path, &ctx, &source, &part, at).map_err(usage)?;
            println!("{length:.2} s laid on the timeline at {at:.2} s of the recording");
        }
        A::Tail { seconds } => {
            let mut s = seq::load(&dir).map_err(usage)?;
            s.tail = seconds.clamp(0.0, 3600.0);
            seq::save(&dir, &s).map_err(usage)?;
            println!("the video goes on {:.2} s after the recording", s.tail);
        }
        A::Reverse { id } => {
            let mut ctx = Ctx::open(home.clone(), config, &dir).map_err(usage)?;
            let plan = crate::favorites::plan(&mut ctx).map_err(usage)?;
            reverse(home, &ctx, &plan, &id).map_err(usage)?;
            println!("turned {id}");
        }
        A::Render { draft: false } => {
            let mut ctx = Ctx::open(home.clone(), config, &dir).map_err(usage)?;
            let ask = crate::export::wanted(&ctx);
            let (c, _) =
                crate::export::run(home, &mut ctx, ac_render::FULL, ask, false).map_err(usage)?;
            let out = ac_render::exported(&ac_render::out_dir(&ctx.dir, &c.item), false);
            println!(
                "{}",
                out.map_or_else(String::new, |o| o.1.display().to_string())
            );
        }
        A::Render { draft: true } => {
            let mut ctx = Ctx::open(home.clone(), config, &dir).map_err(usage)?;
            let (out, missing) = preview(home, &mut ctx).map_err(usage)?;
            for m in missing {
                println!("not found, left out: {m}");
            }
            println!("{}", out.display());
        }
    }
    Ok(ac_core::exit::OK)
}

/// Clip `id` plays the asset from its start, in place of what it played.
fn swap(
    s: &mut seq::Sequence,
    id: &str,
    asset: i64,
    name: &str,
) -> std::result::Result<(), String> {
    let c = s.clips.iter_mut().find(|c| c.id == id);
    let c = c.ok_or_else(|| format!("no clip {id} on the timeline"))?;
    (c.asset, c.file, c.from) = (Some(asset), None, 0.0);
    (c.unreversed, c.style) = (None, None);
    c.text.clear();
    c.label = name.chars().take(80).collect();
    Ok(())
}

/// The timeline in a line a clip: what Claude reads to check a fill.
fn show(dir: &Path) -> Result<()> {
    let s = seq::load(dir).map_err(usage)?;
    if s.clips.is_empty() {
        println!("the timeline is empty");
    }
    let mut clips: Vec<&Clip> = s.clips.iter().collect();
    clips.sort_by(|a, b| a.track.cmp(&b.track).then(a.start.total_cmp(&b.start)));
    for c in clips {
        let what = c
            .asset
            .map(|a| format!("a{a}"))
            .or(c.file.clone())
            .unwrap_or_default();
        println!(
            "{:<8} {:<3} {} to {}  {what}  {}{}",
            c.id,
            c.track,
            edit::clock(c.start),
            edit::clock(c.end),
            c.label,
            c.into
                .as_deref()
                .map(|i| format!("  into {i}"))
                .unwrap_or_default()
        );
    }
    Ok(())
}

/// The edit as one file, with the timeline's sounds and the voice at its level.
pub fn sound(home: &Home, ctx: &mut Ctx) -> std::result::Result<PathBuf, String> {
    let _alone = ac_render::edit::alone(ctx)?;
    if !seq::mixes(ctx) {
        return ac_render::edit::render(ctx);
    }
    let out = ctx.part(0.0, 0.4, ac_render::edit::render)?;
    let plan = ac_render::edit::plan_for(ctx)?;
    let found = media(home, &ctx.dir, &seq::load(&ctx.place)?);
    let voice = ctx.part(0.4, 0.7, ac_render::edit::voice_raw)?;
    let missing = ctx.part(0.7, 1.0, |ctx| {
        seq::mix(ctx, &out, &plan, Some(voice), &|c: &Clip| {
            found.get(&c.id).cloned()
        })
    })?;
    if !missing.is_empty() {
        return Err(format!("left out, not found: {}", missing.join(", ")));
    }
    Ok(out)
}

/// What the videos `ids` (all when empty) are made with, by [`ac_render::Options::made`]: what
/// the clips of their timelines play, and for a recording of sound alone its made video in the
/// stretches they need, at full size, where it is small or from before the timeline changed, or
/// where a video has a timeline of its own. Those files are for the caller to remove.
pub fn made_for(
    home: &Home,
    ctx: &mut Ctx,
    ids: &[String],
    plan: Option<&ac_render::export::Plan>,
) -> std::result::Result<HashMap<String, ac_render::Made>, String> {
    let wanted = |id: &String| ids.is_empty() || ids.contains(id);
    let films: Vec<String> = seq::films::ids(&ctx.dir)
        .into_iter()
        .filter(wanted)
        .collect();
    let others: Vec<String> = (ac_render::listed_ids(ctx)?.into_iter())
        .filter(|id| wanted(id) && !films.contains(id))
        .collect();
    let mut jobs: Vec<(String, Vec<String>)> = films
        .iter()
        .map(|id| (id.clone(), vec![id.clone()]))
        .collect();
    if !others.is_empty() {
        jobs.push((String::new(), others));
    }
    let n = jobs.len() as f64;
    let mut out = HashMap::new();
    for (i, (film, ids)) in jobs.into_iter().enumerate() {
        let place = match film.as_str() {
            "" => ctx.dir.clone(),
            id => seq::films::place(&ctx.dir, id),
        };
        let made = ctx.part(i as f64 / n, (i + 1) as f64 / n, |ctx| {
            ctx.at(place, |ctx| made_here(home, ctx, &ids, plan))
        })?;
        out.insert(film, made);
    }
    Ok(out)
}

/// The same of the videos that are made with the timeline worked on.
fn made_here(
    home: &Home,
    ctx: &mut Ctx,
    ids: &[String],
    plan: Option<&ac_render::export::Plan>,
) -> std::result::Result<ac_render::Made, String> {
    let media = media(home, &ctx.dir, &seq::load(&ctx.place)?);
    // An export by a plan is made from the timeline itself, whatever was made before.
    let own = ctx.film().is_some() || ctx.shown_draft() || plan.is_some();
    let mut slices = None;
    let seen = plan.is_none_or(|p| !p.sound_only());
    if seen && (seq::made_stale(ctx) || (ctx.master()?.width == 0 && own)) {
        let want = ac_render::cuts(ctx, ids, plan)?;
        slices = Some(seq::slices(ctx, &want, &|c: &Clip| {
            media.get(&c.id).cloned()
        })?);
    }
    Ok(ac_render::Made { media, slices })
}

/// The timeline in low resolution, to look at.
pub fn preview(home: &Home, ctx: &mut Ctx) -> std::result::Result<(PathBuf, Vec<String>), String> {
    let s = seq::load(&ctx.place)?;
    let found = media(home, &ctx.dir, &s);
    seq::preview(ctx, &|c: &Clip| found.get(&c.id).cloned())
}

#[cfg(test)]
mod tests;
