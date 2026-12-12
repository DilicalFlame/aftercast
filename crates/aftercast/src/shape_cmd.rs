//! `aftercast shape`: drawings (shapes, paths, merged) made from JSON, to a picture or onto
//! the timeline, as the editor's canvas makes them.

use std::fs;
use std::path::Path;

use ac_core::Home;
use ac_core::config::Config;
use ac_post::Ctx;
use ac_render::draw::{self, Drawing};
use ac_render::seq::{self, Clip, TrackKind};
use sha2::{Digest, Sha256};

use crate::cli::{FavoriteAction, ShapeAction as A};
use crate::error::{AppError, Result};
use crate::favorites::{self, recorded_at};

/// A drawing from a file, or from the text itself.
fn read(what: &str) -> std::result::Result<Drawing, String> {
    let text = if what.trim_start().starts_with('{') {
        what.to_owned()
    } else {
        fs::read_to_string(what).map_err(|e| format!("{what}: {e}"))?
    };
    serde_json::from_str(&text)
        .map_err(|e| format!("not a drawing: {e} (see `aftercast shape format`)"))
}

/// Keeps a drawing's picture in the project; the path a clip plays it by.
pub fn keep(dir: &Path, drawing: &Drawing) -> std::result::Result<String, String> {
    let bytes = draw::png(drawing)?;
    let name: String = Sha256::digest(&bytes)
        .iter()
        .take(8)
        .map(|b| format!("{b:02x}"))
        .collect();
    let file = format!("elements/{name}.png");
    fs::create_dir_all(dir.join("elements")).map_err(|e| e.to_string())?;
    fs::write(dir.join(&file), bytes).map_err(|e| e.to_string())?;
    Ok(file)
}

pub fn run(home: &Home, config_path: &Path, session: Option<&str>, action: A) -> Result<u8> {
    let usage = AppError::Usage;
    match action {
        A::Format => println!("{}", draw::HELP),
        A::Make { drawing, out } => {
            let bytes = read(&drawing).and_then(|d| draw::png(&d)).map_err(usage)?;
            fs::write(&out, bytes).map_err(|e| usage(format!("{}: {e}", out.display())))?;
            println!("{}", out.display());
        }
        A::Add {
            drawing,
            at,
            seconds,
            track,
            x,
            y,
            scale,
        } => {
            let config = Config::load(config_path)?;
            let dir = crate::session_dir(home, &config, session)?;
            let d = read(&drawing).map_err(usage)?;
            let mut ctx = Ctx::open(home.clone(), config, &dir).map_err(usage)?;
            let mut s = seq::load(&dir).map_err(usage)?;
            let plan = favorites::plan(&mut ctx, &dir).map_err(usage)?;
            let track = match track {
                Some(t)
                    if s.tracks
                        .iter()
                        .any(|x| x.id == t && x.kind == TrackKind::Video) =>
                {
                    t
                }
                Some(t) => return Err(usage(format!("no video track {t}"))),
                None => s
                    .tracks
                    .iter()
                    .find(|t| t.kind == TrackKind::Video)
                    .map(|t| t.id.clone())
                    .ok_or_else(|| usage("the timeline has no video track".into()))?,
            };
            let file = keep(&dir, &d).map_err(usage)?;
            let [fw, fh] = s.size.map(f64::from);
            // Sizes are of a frame 1920 wide.
            let k = scale * fw / 1920.0;
            let (w, h) = (f64::from(d.w) * k / fw, f64::from(d.h) * k / fh);
            let id = (1..)
                .map(|n| format!("draw{n}"))
                .find(|id| s.clips.iter().all(|c| &c.id != id))
                .expect("a free id");
            let (start, end) = (recorded_at(&plan, at), recorded_at(&plan, at + seconds));
            let mut clip = Clip::new(&id, track, start, end);
            clip.file = Some(file);
            clip.place = Some([x - w / 2.0, y - h / 2.0, w, h]);
            clip.label = "drawing".into();
            clip.style = Some(serde_json::json!({ "kind": "draw", "w": w, "drawing": d }));
            s.clips.push(clip);
            seq::save(&dir, &s).map_err(usage)?;
            println!(
                "added {id}: {at:.2} s to {:.2} s of the video",
                at + seconds
            );
        }
    }
    Ok(ac_core::exit::OK)
}

pub fn favorite(
    home: &Home,
    config_path: &Path,
    session: Option<&str>,
    action: FavoriteAction,
) -> Result<u8> {
    let usage = AppError::Usage;
    let root = home.root();
    if let FavoriteAction::List = action {
        for f in favorites::list(root) {
            let png = favorites::preview(root, &f.name);
            let png = png.map_or(String::new(), |p| format!("  {}", p.display()));
            println!("{} ({} clips){png}", f.name, f.clips.len());
        }
        return Ok(ac_core::exit::OK);
    }
    if let FavoriteAction::Remove { name } = &action {
        favorites::remove(root, name).map_err(usage)?;
        return Ok(ac_core::exit::OK);
    }
    let config = Config::load(config_path)?;
    let dir = crate::session_dir(home, &config, session)?;
    let mut ctx = Ctx::open(home.clone(), config, &dir).map_err(usage)?;
    let plan = favorites::plan(&mut ctx, &dir).map_err(usage)?;
    match action {
        FavoriteAction::Save { name, ids } => {
            favorites::save(root, &dir, &plan, &name, &ids, &ctx.config.paths.ffmpeg)
                .map_err(usage)?;
            println!("saved {name:?}");
        }
        FavoriteAction::Add { name, at } => {
            let ids = favorites::put(root, &dir, &plan, &name, at).map_err(usage)?;
            println!("added {} at {at:.2} s", ids.join(", "));
        }
        FavoriteAction::List | FavoriteAction::Remove { .. } => {}
    }
    Ok(ac_core::exit::OK)
}
