//! A video exported as a preset says: what the app's Export panel and `aftercast edit render`
//! both ask for. What the file is and how it is made is in `ac_render::export`.

use std::collections::BTreeSet;

use ac_core::Home;
use ac_post::Ctx;
use ac_render::export::{About, Ask, Chapter, Guess, Plan, Preset};
use ac_render::{Checked, FULL, Outcome, seq};

use crate::board_cmd;

type Res<T> = std::result::Result<T, String>;

/// What the file says about itself where nobody says otherwise.
pub fn about(home: &Home, ctx: &Ctx, id: &str) -> Res<About> {
    let c = ac_render::checked(ctx, id)?;
    let place = ac_render::place_of(ctx, id);
    let render = &ctx.config.render;
    let day = ctx.session.meta.created_at.datetime();
    Ok(About {
        title: c.item.title,
        maker: render.maker.clone(),
        date: (day.with_timezone(&chrono::Local).format("%Y-%m-%d")).to_string(),
        place: String::new(),
        licence: render.licence.clone(),
        credits: credits(home, &place),
    })
}

/// The lines the licences of the pictures and sounds on a timeline ask for.
fn credits(home: &Home, place: &std::path::Path) -> String {
    let (Ok(s), Ok(cat)) = (seq::load(place), crate::assets_cmd::open(home)) else {
        return String::new();
    };
    let on = |c: &&seq::Clip| s.tracks.iter().any(|t| t.id == c.track && !t.off);
    let ids: BTreeSet<i64> = s.clips.iter().filter(on).filter_map(|c| c.asset).collect();
    let all = ids.into_iter().filter_map(|id| cat.get(id).ok().flatten());
    let lines: BTreeSet<String> = all.filter_map(|a| a.credit).collect();
    lines.into_iter().collect::<Vec<_>>().join("\n")
}

/// The chapters of the project, by the seconds of the recording; only the whole video and what
/// is cut like it has them.
fn chapters(ctx: &Ctx) -> Vec<Chapter> {
    let events = ac_core::event::read_events(&ctx.session.events_file()).unwrap_or_default();
    let state = ac_core::session_state::SessionState::from_events(&events);
    let of = |c: &ac_core::session_state::Checkpoint| Chapter {
        at: ctx.rec(c.pressed_at).unwrap_or(-1.0),
        title: c.title.clone(),
    };
    let mut all: Vec<Chapter> = state.checkpoints.iter().map(of).collect();
    all.retain(|c| c.at >= 0.0);
    all.sort_by(|a, b| a.at.total_cmp(&b.at));
    if all.first().is_some_and(|c| c.at > 1.0) {
        let title = ctx.config.stream.first_chapter_title.clone();
        all.insert(0, Chapter { at: 0.0, title });
    }
    all
}

/// The plan for video `id`.
pub fn plan(home: &Home, ctx: &Ctx, id: &str, ask: Ask) -> Res<Plan> {
    let chapters = if id == FULL {
        chapters(ctx)
    } else {
        Vec::new()
    };
    let mut plan = Plan::new(home, ask, chapters)?;
    if plan.preset.notes && plan.ask.version.is_none() {
        // One after the last that was made.
        let item = ac_render::checked(ctx, id)?.item;
        let dir = plan.folder(&ac_render::out_dir(&ctx.dir, &item));
        let last = ac_render::exported_in(&dir).and_then(|x| x.0.export?.version);
        plan.ask.version = Some(last.unwrap_or(0) + 1);
    }
    Ok(plan)
}

/// Whether an export of it is asked for with chapters there.
pub fn has_chapters(ctx: &Ctx) -> bool {
    chapters(ctx).len() > 1
}

pub fn guess(home: &Home, ctx: &mut Ctx, id: &str, ask: Ask) -> Res<Guess> {
    let plan = plan(home, ctx, id, ask)?;
    let c = ac_render::checked(ctx, id)?;
    let place = ac_render::place_of(ctx, id);
    ctx.at(place, |ctx| ac_render::export::guess(ctx, &c, &plan))
}

/// The export a project is set to, from when its timeline named a kind of file.
pub fn wanted(ctx: &Ctx) -> Ask {
    let format = seq::load(&ctx.place).ok().and_then(|s| s.format);
    let known = format.filter(|f| ["mov", "mkv", "webm", "gif"].contains(&f.as_str()));
    Ask {
        preset: known.unwrap_or_default(),
        ..Ask::default()
    }
}

/// Exports video `id`, as the app does: captions and keys on the picture where the video has
/// them on.
pub fn run(home: &Home, ctx: &mut Ctx, id: &str, ask: Ask, force: bool) -> Res<(Checked, Outcome)> {
    use ac_core::config::{Captions, KeysOverlay};
    let plan = plan(home, ctx, id, ask)?;
    plan.asked(ctx);
    let ids = [id.to_owned()];
    let made = ctx.part(0.0, 0.5, |ctx| {
        board_cmd::made_for(home, ctx, &ids, Some(&plan))
    })?;
    let opts = ac_render::Options {
        ids: ids.into(),
        dry_run: false,
        force,
        keys: KeysOverlay::Burn,
        captions: Captions::Burn,
        made,
        export: Some(plan),
    };
    let done = ctx.part(0.5, 1.0, |ctx| ac_render::run(ctx, &opts));
    for made in opts.made.into_values() {
        if let Some(slices) = made.slices {
            slices.remove();
        }
    }
    let mut done = done?;
    match done.pop() {
        Some((c, Outcome::Failed(why))) => Err(format!("{}: {why}", c.item.title)),
        Some(done) => Ok(done),
        None => Err(format!("There is no video {id}")),
    }
}

impl crate::cli::ExportArgs {
    /// Whether anything is asked beside the plain render.
    pub fn asks(&self) -> bool {
        let words = [&self.preset, &self.video, &self.title, &self.maker];
        let words = words.into_iter().chain([&self.place, &self.licence]);
        let numbers = [self.size, self.quality, self.rate];
        words.into_iter().any(Option::is_some)
            || numbers.iter().any(Option::is_some)
            || [self.from, self.to, self.fps].iter().any(Option::is_some)
            || self.tracks
            || self.again
            || self.guess
            || self.mark.is_some()
    }
}

/// `aftercast edit render --preset ...`
pub fn from_args(home: &Home, ctx: &mut Ctx, a: crate::cli::ExportArgs) -> Res<()> {
    let id = a.video.unwrap_or_else(|| FULL.to_owned());
    let was = about(home, ctx, &id)?;
    let ask = Ask {
        preset: a.preset.unwrap_or_else(|| wanted(ctx).preset),
        size: a.size,
        fps: a.fps,
        quality: a.quality,
        rate: a.rate,
        from: a.from,
        to: a.to,
        frame: a.frame,
        tracks: a.tracks,
        no_chapters: a.no_chapters,
        mark: a.mark.unwrap_or_default(),
        version: None,
        about: About {
            title: a.title.unwrap_or(was.title),
            maker: a.maker.unwrap_or(was.maker),
            place: a.place.unwrap_or(was.place),
            licence: a.licence.unwrap_or(was.licence),
            ..was
        },
    };
    if a.guess {
        let g = guess(home, ctx, &id, ask)?;
        let took = g.took.map_or_else(
            || "nothing like it was made here yet".into(),
            |t| format!("about {t:.0} s"),
        );
        let size = g.size.map_or(String::new(), |(w, h)| {
            format!(", {w}x{h} by {}", g.encoder)
        });
        println!("about {:.1} MB{size}, {took}", g.bytes as f64 / 1e6);
        return Ok(());
    }
    let (c, done) = run(home, ctx, &id, ask, a.again)?;
    if matches!(done, Outcome::UpToDate) {
        println!("up to date");
    }
    if let Some((meta, file)) = ac_render::exported(&ac_render::out_dir(&ctx.dir, &c.item), false) {
        for w in &meta.warnings {
            println!("warning: {w}");
        }
        for o in meta.outputs.iter().filter(|o| o.ends_with(".wav")).skip(1) {
            println!("{}", file.with_file_name(o).display());
        }
        println!("{}", file.display());
    }
    Ok(())
}

/// The presets for a terminal.
pub fn list(all: &[Preset]) -> String {
    let of = |p: &Preset| format!("{:<10} {:<18} .{:<5} {}\n", p.id, p.name, p.file, p.what);
    all.iter().map(of).collect()
}
