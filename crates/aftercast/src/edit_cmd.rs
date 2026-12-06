//! `aftercast words` and `aftercast edit`: thin printing around `ac_render::edit`, worded to
//! be cheap for a model to read (one line per thing, times in source seconds).

use std::path::Path;

use ac_core::config::Config;
use ac_core::home::Home;
use ac_post::{Ctx, Words, read_json};
use ac_render::edit;

use crate::cli::EditAction;
use crate::error::{AppError, Result};

fn open(home: &Home, config_path: &Path, session: Option<&str>) -> Result<Ctx> {
    let config = Config::load(config_path)?;
    let dir = crate::session_dir(home, &config, session)?;
    Ctx::open(home.clone(), config, &dir).map_err(AppError::Usage)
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

fn done(what: &str, op: &edit::Op, out: &Path, ctx: &Ctx) -> Result<u8> {
    let cuts = edit::load(&ctx.dir).map_err(AppError::Usage)?;
    let total = edit::duration(ctx).map_err(AppError::Usage)?;
    let left: f64 = edit::kept(total, &edit::removed(&cuts))
        .iter()
        .map(|r| r[1] - r[0])
        .sum();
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
            let c = edit::chunks(&mut ctx, redo).map_err(usage)?.chunks;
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
        EditAction::Silences { max } => {
            let c = edit::chunks(&mut ctx, false).map_err(usage)?.chunks;
            let total = edit::duration(&ctx).map_err(usage)?;
            let ranges = edit::silences(&c, total, max);
            let ranges: Vec<[f64; 2]> = ranges
                .into_iter()
                .filter(|r| !removed.iter().any(|c| r[0] >= c[0] && r[1] <= c[1]))
                .collect();
            if ranges.is_empty() {
                println!("no pause longer than {max} s left");
                return Ok(0);
            }
            let (op, out) = edit::cut(&mut ctx, edit::SILENCE, ranges).map_err(usage)?;
            done("cut", &op, &out, &ctx)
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
            done("cut", &op, &out, &ctx)
        }
        EditAction::Undo { id } => {
            let (op, out) = edit::undo(&mut ctx, id).map_err(usage)?;
            done("undid", &op, &out, &ctx)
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
            let total = edit::duration(&ctx).map_err(usage)?;
            let left: f64 = edit::kept(total, &removed)
                .iter()
                .map(|r| r[1] - r[0])
                .sum();
            println!(
                "{} edits; {} of {} left -> {}",
                cuts.ops.len(),
                edit::clock(left),
                edit::clock(total),
                edit::out_path(&ctx).display()
            );
            Ok(0)
        }
        EditAction::Render => {
            let out = edit::render(&mut ctx).map_err(usage)?;
            println!("rendered {}", out.display());
            Ok(0)
        }
    }
}
