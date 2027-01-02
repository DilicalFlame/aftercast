//! `aftercast edit repair`: hum, clicks, crackle, echo and noise of the voice.

use ac_core::home::Home;
use ac_post::Ctx;
use ac_post::takes::{self, Take};
use ac_render::seq::{self, Step, ops::Do};
use serde_json::{Map, Value, json};

use crate::cli::RepairArgs;

pub fn run(home: &Home, ctx: &mut Ctx, args: &RepairArgs) -> Result<u8, String> {
    let steps = [
        ("hum", args.hum),
        ("clicks", args.clicks),
        ("crackle", args.crackle),
        ("ess", args.ess),
    ];
    let shares = [
        (Take::Clean, args.clean),
        (Take::Dry, args.echo),
        (Take::Studio, args.studio),
    ];
    let asked = steps.iter().map(|s| s.1).chain(shares.iter().map(|s| s.1));
    if let Some(v) = asked.flatten().find(|v| !(0.0..=1.0).contains(v)) {
        return Err(format!("{v}: how much is 0 to 1"));
    }
    let of = |f: fn(&(&str, Option<f64>)) -> bool| steps.iter().any(f);
    if !of(|s| s.1.is_some()) && shares.iter().all(|s| s.1.is_none()) {
        return said(ctx);
    }
    for (take, much) in shares {
        if much.is_some_and(|m| m > 0.0) && !take.path(ctx).exists() {
            let model = take.model();
            if model.path(home).is_none() && !args.fetch {
                let mb = (model.size() + 500_000) / 1_000_000;
                let name = model.name;
                return Err(format!(
                    "This needs {name}, {mb} MB, which is not on this computer: add --fetch"
                ));
            }
            takes::make(ctx, take)?;
        }
    }
    let now = seq::load(&ctx.place)?;
    let mut set = Map::new();
    let mut chain = now.voice_chain.clone();
    for (name, much) in steps {
        let Some(much) = much else { continue };
        chain.retain(|s| s.name != name);
        if much > 0.0 {
            chain.push(step(ctx, name, much)?);
        }
    }
    if chain != now.voice_chain {
        set.insert("voice_chain".into(), json!(chain));
    }
    let mut mix = now.voice_mix;
    mix.clean = args.clean.or(mix.clean);
    mix.dry = args.echo.unwrap_or(mix.dry);
    mix.studio = args.studio.unwrap_or(mix.studio);
    if mix != now.voice_mix {
        set.insert("voice_mix".into(), json!(mix));
    }
    if set.is_empty() {
        println!("It is like that already");
        return Ok(0);
    }
    let done = crate::clip_cmd::change(home, ctx, &Do::Whole { set }, false)?;
    println!("{}", done.name);
    Ok(0)
}

fn step(ctx: &mut Ctx, name: &str, much: f64) -> Result<Step, String> {
    let mut values = Map::from_iter([("amount".to_owned(), Value::from(much))]);
    if name == "hum" {
        let file = ctx.master_video()?;
        let hz = seq::needs(ctx, &file)?.hum.unwrap_or(50.0);
        values.insert("hz".into(), hz.into());
    }
    Ok(seq::step(name, values))
}

fn said(ctx: &mut Ctx) -> Result<u8, String> {
    let file = ctx.master_video()?;
    let n = seq::needs(ctx, &file)?;
    if let Some(hz) = n.hum {
        println!("It hums at {hz} Hz: --hum");
    }
    for (on, line) in [
        (n.clicks, "It clicks: --clicks"),
        (n.crackle, "It was too loud and crackles: --crackle"),
        (n.ess, "Its S is sharp: --ess"),
    ] {
        if on {
            println!("{line}");
        }
    }
    if n == seq::Needs::default() {
        println!("Nothing seems wrong with it");
    }
    Ok(0)
}
