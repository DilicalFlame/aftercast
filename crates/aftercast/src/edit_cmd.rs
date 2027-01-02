//! `aftercast words` and `aftercast edit`: thin printing around `ac_render::edit`, worded to
//! be cheap for a model to read (one line per thing, times in source seconds).

use std::path::Path;

use ac_core::config::Config;
use ac_core::home::Home;
use ac_post::fillers::Fillers;
use ac_post::{Ctx, Words, read_json};
use ac_render::edit;

mod find;
mod repair;
mod who;

use crate::cli::EditAction;
use crate::error::{AppError, Result};

fn open(home: &Home, config_path: &Path, session: Option<&str>) -> Result<Ctx> {
    let config = Config::load(config_path)?;
    let dir = crate::session_dir(home, &config, session)?;
    let mut ctx = Ctx::open(home.clone(), config, &dir).map_err(AppError::Usage)?;
    ctx.env = crate::secret::tool_env(&ctx.config).map_err(AppError::Usage)?;
    Ok(ctx)
}

fn transcript(ctx: &Ctx) -> Result<Words> {
    let path = ctx.derived("words.json");
    if !path.exists() {
        return Err(AppError::Usage(format!(
            "no transcript yet: run aftercast post first ({})",
            path.display()
        )));
    }
    read_json(&path).map_err(AppError::Usage)
}

pub fn words(
    home: &Home,
    config_path: &Path,
    session: Option<&str>,
    below: f64,
    json: bool,
) -> Result<u8> {
    let ctx = open(home, config_path, session)?;
    let list = edit::unsure(&transcript(&ctx)?, below);
    if json {
        println!("{}", serde_json::to_string(&list).expect("serializable"));
        return Ok(0);
    }
    for u in &list {
        println!(
            "{} {} {:.2} {} | {}",
            u.at,
            edit::clock(u.start),
            u.p,
            u.word,
            u.sentence
        );
    }
    println!("{} words under {below}", list.len());
    Ok(0)
}

fn chunk_arg(arg: Option<&str>, chunks: &[edit::Chunk], default: usize) -> Result<usize> {
    arg.map_or(Ok(default), |c| {
        edit::chunk_number(c, chunks).map_err(AppError::Usage)
    })
}

/// How long the edit is now, pauses shortened.
fn left(ctx: &mut Ctx) -> Result<f64> {
    Ok(edit::length(&edit::plan_for(ctx).map_err(AppError::Usage)?))
}

fn done(what: &str, op: &edit::Op, out: &Path, ctx: &mut Ctx) -> Result<u8> {
    let total = edit::duration(ctx).map_err(AppError::Usage)?;
    let left = left(ctx)?;
    println!(
        "{what} #{} {} ({} ranges, {:.1} s); {} now {} of {}",
        op.id,
        op.why,
        op.ranges.len(),
        op.len(),
        out.display(),
        edit::clock(left),
        edit::clock(total)
    );
    Ok(0)
}

pub fn run(
    home: &Home,
    config_path: &Path,
    session: Option<&str>,
    action: EditAction,
) -> Result<u8> {
    let mut ctx = open(home, config_path, session)?;
    let usage = AppError::Usage;
    let cuts = edit::load(&ctx.dir).map_err(usage)?;
    let removed = edit::removed(&cuts);
    match action {
        EditAction::Text { from, to } => {
            let c = edit::chunks(&mut ctx, false).map_err(usage)?.chunks;
            let (from, to) = (
                chunk_arg(from.as_deref(), &c, 1)?,
                chunk_arg(to.as_deref(), &c, usize::MAX)?,
            );
            print!("{}", edit::text(&c, &removed, from, to));
            Ok(0)
        }
        EditAction::Chunks { redo } => {
            let heard = crate::board_cmd::heard_clips(&ctx);
            edit::chunks(&mut ctx, redo).map_err(usage)?;
            let home = ctx.home.clone();
            crate::board_cmd::voiceover(&home, &mut ctx, &heard, true).map_err(usage)?;
            let c = edit::chunks(&mut ctx, false).map_err(usage)?.chunks;
            println!(
                "{} chunks in {}",
                c.len(),
                ctx.derived("chunks.json").display()
            );
            Ok(0)
        }
        EditAction::Split { chunk } => {
            let n: usize = chunk
                .trim_start_matches(['C', 'c'])
                .parse()
                .map_err(|_| usage(format!("{chunk}: want a chunk like C12")))?;
            let new = edit::split(&mut ctx, n).map_err(usage)?;
            let c = edit::chunks(&mut ctx, false).map_err(usage)?.chunks;
            println!(
                "C{n} is now C{}-C{} (later chunks numbered on):",
                new.start(),
                new.end()
            );
            print!("{}", edit::text(&c, &removed, *new.start(), *new.end()));
            Ok(0)
        }
        EditAction::Retakes { json } => {
            let c = edit::chunks(&mut ctx, false).map_err(usage)?.chunks;
            let list = edit::retakes(&c, &removed);
            let mumbles = edit::mumbles(&c, &removed);
            if json {
                let v = serde_json::json!({ "retakes": list, "mumbles": mumbles });
                println!("{v}");
                return Ok(0);
            }
            let total = edit::duration(&ctx).map_err(usage)?;
            for (i, r) in list.iter().enumerate() {
                let span = edit::chunk_span(&c, r.first, r.last, total);
                println!(
                    "R{} C{}-C{} ({:.1} s), keeps C{}:",
                    i + 1,
                    r.first,
                    r.last,
                    span[1] - span[0],
                    r.keep
                );
                for line in edit::text(&c, &removed, r.first, r.keep).lines() {
                    println!("  {line}");
                }
            }
            if !mumbles.is_empty() {
                println!("Short and unsure (mumbles?):");
                for n in &mumbles {
                    print!("  {}", edit::text(&c, &removed, *n, *n));
                }
            }
            println!(
                "{} retakes, {} mumbles; cut the right ones with: aftercast edit cut C<a>-C<b>... --why <reason>",
                list.len(),
                mumbles.len()
            );
            Ok(0)
        }
        EditAction::Fillers { cut, all } => {
            let c = edit::chunks(&mut ctx, false).map_err(usage)?.chunks;
            let counts = Fillers::path(&ctx).map_err(usage)?;
            let words = Fillers::load(&counts).words(ctx.language());
            let mut list = edit::fillers(&c, &removed, &words);
            if cut {
                list.retain(|f| f.sure || all);
                if list.is_empty() {
                    println!("no fillers to cut");
                    return Ok(0);
                }
                let ranges = list.iter().map(|f| f.range).collect();
                let (op, out) = edit::cut(&mut ctx, "filler", ranges).map_err(usage)?;
                let words: Vec<String> = list.into_iter().map(|f| f.word).collect();
                Fillers::count(&counts, &words, true).map_err(usage)?;
                return done("cut", &op, &out, &mut ctx);
            }
            for f in &list {
                let [a, b] = f.range;
                let sure = if f.sure { "" } else { " (may be meant)" };
                println!(
                    "C{} {} {:.2} s {}{sure}",
                    f.line,
                    edit::clock(a),
                    b - a,
                    f.word
                );
            }
            let sure = list.iter().filter(|f| f.sure).count();
            println!(
                "{} fillers, {sure} sure; cut the sure ones with --cut",
                list.len()
            );
            Ok(0)
        }
        EditAction::Silences { max, off, speed } => {
            let valid = max.is_finite() && max >= 0.0;
            if !off && !valid {
                return Err(usage(format!("--max {max}: want seconds, 0 or more")));
            }
            let out = edit::set_pause(&mut ctx, (!off).then_some(max), speed.filter(|s| *s > 1.0))
                .map_err(usage)?;
            let total = edit::duration(&ctx).map_err(usage)?;
            let what = match (off, speed.filter(|s| *s > 1.0)) {
                (true, _) => "pauses as recorded".to_owned(),
                (false, Some(s)) => format!("pauses beyond {max} s play {s}x faster"),
                (false, None) => format!("pauses at most {max} s"),
            };
            println!(
                "{what}; {} now {} of {}",
                out.display(),
                edit::clock(left(&mut ctx)?),
                edit::clock(total)
            );
            Ok(0)
        }
        EditAction::Cut { ranges, why } => {
            let c = if ranges.iter().any(|r| r.starts_with(['C', 'c'])) {
                edit::chunks(&mut ctx, false).map_err(usage)?.chunks
            } else {
                Vec::new()
            };
            let total = edit::duration(&ctx).map_err(usage)?;
            let ranges = ranges
                .iter()
                .map(|r| edit::parse_range(r, &c, total))
                .collect::<std::result::Result<Vec<_>, _>>()
                .map_err(usage)?;
            let (op, out) = edit::cut(&mut ctx, &why, ranges).map_err(usage)?;
            done("cut", &op, &out, &mut ctx)
        }
        EditAction::Undo { id } => {
            let (op, out) = edit::undo(&mut ctx, id).map_err(usage)?;
            done("undid", &op, &out, &mut ctx)
        }
        EditAction::Log => {
            for op in &cuts.ops {
                let first = op.ranges.first().map_or(0.0, |r| r[0]);
                println!(
                    "#{} {} {} ranges {:.1} s, from {}",
                    op.id,
                    op.why,
                    op.ranges.len(),
                    op.len(),
                    edit::clock(first)
                );
            }
            match (cuts.pause_max_s, cuts.pause_speed) {
                (Some(max), Some(s)) => println!("pauses beyond {max} s play {s}x faster"),
                (Some(max), None) => println!("pauses at most {max} s (aftercast edit silences)"),
                (None, _) => println!("pauses as recorded"),
            }
            let total = edit::duration(&ctx).map_err(usage)?;
            println!(
                "{} edits; {} of {} left -> {}",
                cuts.ops.len(),
                edit::clock(left(&mut ctx)?),
                edit::clock(total),
                edit::out_path(&ctx).display()
            );
            Ok(0)
        }
        EditAction::Loudness { target } => {
            if let Some(t) = target {
                let lufs = match t.as_str() {
                    "off" => None,
                    t => Some(
                        t.parse()
                            .map_err(|_| usage(format!("{t}: want LUFS or off")))?,
                    ),
                };
                edit::set_loudness(&ctx.place, lufs).map_err(usage)?;
                match lufs {
                    Some(l) => println!("an export is brought to {l} LUFS"),
                    None => println!("an export is as loud as it is"),
                }
                return Ok(0);
            }
            let s = ac_render::seq::load(&ctx.place).map_err(usage)?;
            let media = crate::board_cmd::media(home, &ctx.dir, &s);
            let l =
                ac_render::seq::hear(&mut ctx, &|c| media.get(&c.id).cloned()).map_err(usage)?;
            println!("{:.1} LUFS, highest peak {:.1} dB", l.whole, l.peak);
            Ok(0)
        }
        EditAction::Repair(args) => repair::run(home, &mut ctx, &args).map_err(usage),
        EditAction::Find { what, part } => find::list(&ctx, &what, !part).map_err(usage),
        EditAction::Replace {
            what,
            to,
            part,
            only,
            dry,
        } => find::replace(&mut ctx, (&what, &to), !part, &only, dry).map_err(usage),
        EditAction::Who(args) => who::who(&mut ctx, &args).map_err(usage),
        EditAction::Translate {
            codes,
            by,
            line,
            text,
            rm,
        } => {
            let own = line.as_deref().zip(text.as_deref());
            who::translate(&mut ctx, &codes, by, own, rm).map_err(usage)
        }
        EditAction::Sounds { take, leave, again } => {
            who::sounds(&mut ctx, &take, &leave, again).map_err(usage)
        }
        EditAction::Check {
            json,
            quick,
            video,
            meant,
        } => {
            if let Some(id) = video {
                ctx.place = ac_render::place_of(&ctx, &id);
            }
            if let Some(key) = meant {
                ac_render::check::mean(&ctx, &key).map_err(usage)?;
            }
            let (mut all, mut watched) = crate::check::faults(home, &mut ctx).map_err(usage)?;
            if !watched && !quick {
                crate::check::watch(home, &mut ctx).map_err(usage)?;
                (all, watched) = crate::check::faults(home, &mut ctx).map_err(usage)?;
            }
            if json {
                let out = serde_json::json!({ "faults": all, "watched": watched });
                println!(
                    "{}",
                    serde_json::to_string_pretty(&out).expect("plain values")
                );
            } else {
                print!("{}", crate::check::told(&all, watched));
            }
            Ok(0)
        }
        EditAction::Presets => {
            let all = ac_render::export::presets(home);
            print!("{}", crate::export::list(&all));
            Ok(0)
        }
        EditAction::Render(args) if args.asks() => {
            crate::export::from_args(home, &mut ctx, args).map_err(usage)?;
            Ok(0)
        }
        EditAction::Render(_) => {
            let out = crate::board_cmd::sound(home, &mut ctx).map_err(usage)?;
            println!("rendered {}", out.display());
            Ok(0)
        }
    }
}
