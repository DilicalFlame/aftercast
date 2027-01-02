//! `aftercast edit find` and `replace`: words in all of a project.

use ac_post::Ctx;
use ac_render::edit::clock;
use ac_render::find::{self, Found};

fn say(f: &Found) {
    let at = f.t.map_or("-".into(), clock);
    let film = match f.film.as_str() {
        "full" => String::new(),
        film => format!(" in {film}"),
    };
    println!(
        "{} {}{film} {at} {}[{}]{}",
        find::name(f.at),
        f.id,
        f.before,
        f.found,
        f.after
    );
}

pub fn list(ctx: &Ctx, what: &str, whole: bool) -> Result<u8, String> {
    let all = find::find(ctx, what, whole)?;
    all.iter().for_each(say);
    println!("{} found", all.len());
    Ok(0)
}

pub fn replace(
    ctx: &mut Ctx,
    (what, to): (&str, &str),
    whole: bool,
    only: &[String],
    dry: bool,
) -> Result<u8, String> {
    let all = find::find(ctx, what, whole)?;
    let of = |f: &&Found| only.is_empty() || only.iter().any(|o| o == find::name(f.at));
    let all: Vec<&Found> = all.iter().filter(of).collect();
    all.iter().for_each(|f| say(f));
    if dry {
        println!("{} would be written {to:?}", all.len());
        return Ok(0);
    }
    let keys: Vec<String> = all.iter().map(|f| f.key.clone()).collect();
    let done = find::replace(ctx, what, to, whole, Some(&keys))?;
    println!("{} written {to:?}", done.len());
    if done.iter().any(|f| f.at == find::Where::Title) {
        println!("titles drawn in the app are drawn again when the project is opened there");
    }
    Ok(0)
}
