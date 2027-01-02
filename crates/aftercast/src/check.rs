//! A video checked before it is exported: `aftercast edit check` and the app's Check.

use ac_core::Home;
use ac_post::Ctx;
use ac_render::check::{self, Fault};
use ac_render::export::Ask;
use ac_render::{FULL, seq};

use crate::board_cmd;

type Res<T> = std::result::Result<T, String>;

/// What may be wrong with the video worked on, and whether it was looked through as it is.
pub fn faults(home: &Home, ctx: &mut Ctx) -> Res<(Vec<Fault>, bool)> {
    let found = board_cmd::media(home, &ctx.dir, &seq::load(&ctx.place)?);
    check::faults(ctx, &found)
}

/// Makes it small and looks through it once.
pub fn watch(home: &Home, ctx: &mut Ctx) -> Res<()> {
    let id = ctx.film().unwrap_or(FULL).to_owned();
    let place = ctx.place.clone();
    let preset = match seq::pictured(ctx) || ctx.master()?.width > 0 {
        true => "check",
        false => "check-sound",
    };
    let ask = Ask {
        preset: preset.into(),
        ..Ask::default()
    };
    let (c, _) = ctx.part(0.0, 0.7, |ctx| {
        let dir = ctx.dir.clone();
        ctx.at(dir, |ctx| {
            crate::export::run(home, ctx, &id, ask.clone(), true)
        })
    })?;
    let plan = crate::export::plan(home, ctx, &id, ask)?;
    let dir = plan.folder(&ac_render::out_dir(&ctx.dir, &c.item));
    let film = ac_render::exported_in(&dir)
        .ok_or("it could not be made")?
        .1;
    let seen = ctx.part(0.7, 1.0, |ctx| {
        ctx.at(place, |ctx| check::watch(ctx, &film))
    });
    let _ = std::fs::remove_dir_all(&dir);
    seen
}

/// For a terminal.
pub fn told(all: &[Fault], watched: bool) -> String {
    let at = |t: f64| format!("{}:{:04.1}", (t / 60.0) as u32, t % 60.0);
    let of = |f: &Fault| {
        let sign = if f.serious { "!" } else { " " };
        format!("{sign} {:>8}  {:<8} {}\n", at(f.at), f.kind, f.words)
    };
    let mut out: String = all.iter().map(of).collect();
    if all.is_empty() {
        out += "nothing found\n";
    }
    if !watched {
        out += "not looked through as it is now: `aftercast edit check` without --quick\n";
    }
    out
}
