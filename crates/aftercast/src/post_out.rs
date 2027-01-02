//! An exported video put where people watch it: what each place takes, its words, and YouTube,
//! where it goes up as private.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use ac_core::Home;
use ac_post::Ctx;
use ac_render::export::{self, Ask, Plan};
use ac_youtube::NewVideo;
use serde_json::{Value, json};

type Res<T> = std::result::Result<T, String>;

/// Written beside a file that went up: where it is.
const POSTED: &str = "posted.json";

/// Every place for video `id`: what does not fit there, its words, and the file that is ready.
pub fn told(home: &Home, ctx: &Ctx, id: &str) -> Res<Vec<Value>> {
    let c = ac_render::checked(ctx, id)?;
    let seconds: f64 = c.cuts.iter().map(ac_render::Cut::out_len).sum();
    let size = ac_render::export::frame_of(ctx, &c);
    let of = |p: export::Place| {
        let file = file(home, ctx, id, &p.preset).ok();
        let up = file.as_deref().and_then(posted);
        json!({
            "id": p.id, "name": p.name, "preset": p.preset, "site": p.site, "login": p.login,
            "wrong": p.wrong(&c.item, seconds, size),
            "words": p.words(&c.item),
            "ready": file.is_some(),
            "up": up.map(|u| u["id"].clone()),
        })
    };
    Ok(export::places(home).into_iter().map(of).collect())
}

/// Where a file went up; none: it did not, or it was made again since.
fn posted(file: &Path) -> Option<Value> {
    let said = file.with_file_name(POSTED);
    let when = |p: &Path| p.metadata().and_then(|m| m.modified()).ok();
    (when(&said)? >= when(file)?).then(|| ac_post::read_json(&said).ok())?
}

/// The whole video as `preset` made it, when it is there.
fn file(home: &Home, ctx: &Ctx, id: &str, preset: &str) -> Res<PathBuf> {
    let ask = Ask {
        preset: preset.to_owned(),
        ..Ask::default()
    };
    let plan = Plan::new(home, ask, Vec::new())?;
    let c = ac_render::checked(ctx, id)?;
    let dir = plan.folder(&ac_render::out_dir(&ctx.dir, &c.item));
    let (_, file) = ac_render::exported_in(&dir).ok_or("Export it first")?;
    Ok(file)
}

/// The words a video goes up with, and what that costs of the day's allowance.
pub fn what(home: &Home, ctx: &Ctx, id: &str, place: &str) -> Res<(NewVideo, PathBuf)> {
    let all = export::places(home);
    let p = all.iter().find(|p| p.id == place && p.login);
    let p = p.ok_or("It is put there by hand")?;
    let c = ac_render::checked(ctx, id)?;
    let file = file(home, ctx, id, &p.preset)?;
    let title = c.item.title.trim();
    // YouTube takes neither sign, in a title nor under it.
    let safe = |s: &str| s.replace(['<', '>'], "");
    Ok((
        NewVideo {
            title: safe(title).chars().take(p.title.unwrap_or(100)).collect(),
            description: safe(&p.words(&c.item)),
            tags: c.item.tags.clone(),
        },
        file,
    ))
}

/// The owner's YouTube, or in plain words that it is not connected yet.
pub fn youtube(ctx: &Ctx) -> Res<ac_youtube::Client> {
    let secret = ctx.home.path(&ctx.config.youtube.client_secret_file);
    if !secret.is_file() {
        return Err("Connect YouTube first, in Settings, YouTube".into());
    }
    let clock = Arc::new(ac_core::time::Clock::new());
    crate::live::client(&ctx.home, &ctx.config, None, clock).map_err(|e| e.to_string())
}

/// Puts video `id` on YouTube as private. Only after the owner said yes to this one.
pub fn to_youtube(ctx: &mut Ctx, about: &NewVideo, file: &Path) -> Res<String> {
    let yt = youtube(ctx)?;
    let run = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| e.to_string())?;
    ctx.begin_task("sending", ctx.derived("logs/post.log"));
    let stop = ctx.stop.clone();
    let done = run.block_on(yt.put_video(file, about, |far| {
        ctx.set_progress(far);
        !stop
            .as_ref()
            .is_some_and(|s| s.load(std::sync::atomic::Ordering::Relaxed))
    }));
    ctx.end();
    let id = done.map_err(|e| e.to_string())?;
    let said = json!({ "id": id, "title": about.title });
    ac_post::write_json(&file.with_file_name(POSTED), &said)?;
    Ok(id)
}
