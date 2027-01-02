//! `aftercast edit who`, `translate` and `sounds`: whose the lines are, other languages, and
//! what is heard that is not speech.

use ac_post::{Ctx, read_json};
use ac_render::edit::{self, Chunks, clock};
use ac_render::languages;

use crate::cli::{By, WhoArgs};

type Result<T> = std::result::Result<T, String>;

fn lines(ctx: &Ctx) -> Result<Chunks> {
    read_json(&ctx.derived("chunks.json"))
}

pub fn who(ctx: &mut Ctx, args: &WhoArgs) -> Result<u8> {
    let bad = |a: &str, want: &str| format!("{a}: want {want}");
    for a in &args.name {
        let parts = a
            .split_once('=')
            .and_then(|(n, name)| Some((n.trim().parse().ok()?, name)));
        let (n, name) = parts.ok_or_else(|| bad(a, "a number and a name, 2=Asha"))?;
        edit::name_who(ctx, n, name)?;
    }
    for a in &args.line {
        let parts = a
            .split_once('=')
            .and_then(|(l, n)| Some((l, n.trim().parse().ok()?)));
        let (of, n) = parts.ok_or_else(|| bad(a, "lines and a number, C12=2"))?;
        let all = lines(ctx)?;
        let (first, last) = of.split_once('-').unwrap_or((of, of));
        let first = edit::chunk_number(first, &all.chunks)?;
        let last = edit::chunk_number(last, &all.chunks)?;
        edit::lines_who(ctx, &(first..=last).collect::<Vec<_>>(), n)?;
    }
    if let Some(name) = &args.forget {
        edit::forget_who(ctx, name)?;
        println!("{name} is forgotten");
        return Ok(0);
    }
    if let Some(n) = args.remember {
        println!("this series knows {} now", edit::remember_who(ctx, n)?);
    }
    let told = !args.name.is_empty() || !args.line.is_empty() || args.remember.is_some();
    if args.again || args.people.is_some() || (!told && lines(ctx)?.people.is_empty()) {
        edit::find_who(ctx, args.people.unwrap_or(0))?;
    }
    for p in edit::people(ctx, &lines(ctx)?) {
        let name = if p.name.is_empty() { "?" } else { &p.name };
        let known = if p.known { ", known to the series" } else { "" };
        let at: Vec<String> = p.samples.iter().map(|s| clock(s[0])).collect();
        println!(
            "{} {name}: {:.0} s{known}; hear {}",
            p.n,
            p.seconds,
            at.join(" ")
        );
    }
    Ok(0)
}

pub fn translate(
    ctx: &mut Ctx,
    codes: &[String],
    by: By,
    own: Option<(&str, &str)>,
    rm: bool,
) -> Result<u8> {
    let done = lines(ctx).is_err().then(|| edit::chunks(ctx, false));
    done.transpose()?;
    for code in codes {
        if rm {
            languages::remove(ctx, code)?;
            println!("{} is gone", languages::name(code));
        } else if let Some((line, text)) = own {
            let n = edit::chunk_number(line, &lines(ctx)?.chunks)?;
            languages::write(ctx, code, n, text)?;
        } else {
            let ask = (by == By::Claude).then_some(&crate::claude::translate as _);
            let n = languages::translate(ctx, code, ask)?;
            println!("{}: {n} lines", languages::name(code));
        }
    }
    for l in languages::shown(ctx, &lines(ctx)?.chunks)? {
        let quick = l.lines.values().filter(|s| s.level > 0).count();
        println!(
            "{} {}: {} lines, {} to make, {quick} quick to read",
            l.code,
            l.name,
            l.lines.len(),
            l.left
        );
    }
    Ok(0)
}

pub fn sounds(ctx: &mut Ctx, take: &[String], leave: &[String], again: bool) -> Result<u8> {
    let all = edit::chunks(ctx, false)?;
    let mut list = edit::offered(ctx, &all);
    if list.is_none() || again {
        list = Some(edit::find_sounds(ctx)?);
    }
    let list = list.unwrap_or_default();
    let of = |which: &[String]| -> Result<Vec<f64>> {
        if which == ["all"] {
            return Ok(list.iter().map(|s| s.start).collect());
        }
        let at = |n: &String| {
            let i = n.parse::<usize>().ok().and_then(|n| n.checked_sub(1));
            let s = i.and_then(|i| list.get(i));
            s.map(|s| s.start)
                .ok_or_else(|| format!("there is no sound {n}"))
        };
        which.iter().map(at).collect()
    };
    if !take.is_empty() || !leave.is_empty() {
        let (take, leave) = (of(take)?, of(leave)?);
        if !take.is_empty() {
            println!("{} written down", edit::write_sounds(ctx, &take)?);
        }
        if !leave.is_empty() {
            edit::leave_sounds(ctx, &leave)?;
        }
        return Ok(0);
    }
    for (i, s) in list.iter().enumerate() {
        println!(
            "{} {} {:.1} s {}",
            i + 1,
            clock(s.start),
            s.end - s.start,
            s.text
        );
    }
    println!(
        "{} sounds; write them down with --take 1,2 or --take all",
        list.len()
    );
    Ok(0)
}
