//! Edit lists as CMX 3600 has them, one for each track: nearly everything reads them.

use super::*;
use std::fmt::Write as _;

pub(super) fn write(folder: &Path, film: &mut Film) -> Result<PathBuf> {
    cannot(film, true, true, true);
    let (mut first, mut v, mut a) = (None, 0, 0);
    for l in &film.lanes {
        let n = if l.sound { &mut a } else { &mut v };
        *n += 1;
        let of = if l.sound { "A" } else { "V" };
        let path = folder.join(format!("{} {of}{n}.edl", film.name));
        put(&path, &list(film, l))?;
        first.get_or_insert(path);
    }
    first.ok_or_else(|| "There is nothing on the timeline".into())
}

pub(super) fn list(film: &Film, l: &Lane) -> String {
    let time =
        |frames: i64| ac_core::time::timecode(film.rate.seconds(frames.max(0)), film.rate.fps());
    let drop = time(0).contains(';');
    let mut out = format!(
        "TITLE: {} {}\nFCM: {}\n\n",
        film.name,
        l.name,
        if drop { "DROP FRAME" } else { "NON-DROP FRAME" }
    );
    let kind = if l.sound { "A" } else { "V" };
    let used = |p: &Part, len: i64| (len as f64 * p.speed).round().max(1.0) as i64;
    let mut before: Option<&Part> = None;
    // One that is dissolved out of ends where the dissolve begins.
    let end = |p: &Part, next: Option<&Part>| {
        let next = next.filter(|n| n.at == p.end()).and_then(|n| n.into);
        p.end() - next.map_or(0, |i| i[0])
    };
    for (n, p) in l.parts.iter().enumerate() {
        let end = end(p, l.parts.get(n + 1));
        let n = n + 1;
        let met = before.filter(|b| b.end() == p.at);
        // A dissolve is two lines: where the one before stands, and the one that comes in.
        let d = p.into.map(|[a, b]| a + b);
        let lead = p.into.map_or(0, |i| i[0]);
        let (at, from) = (p.at - lead, p.from - (lead as f64 * p.speed).round() as i64);
        if d.is_some() {
            let (reel, stands) = match met {
                Some(b) => ("AX", b.from + used(b, b.len - lead)),
                None => ("BL", 0),
            };
            let (s, r) = (time(stands), time(at));
            let _ = writeln!(out, "{n:03}  {reel:<8} {kind:<5} C        {s} {s} {r} {r}");
        }
        let how = d.map_or("C       ".to_owned(), |d| format!("D    {d:03}"));
        let len = end - at;
        let _ = writeln!(
            out,
            "{n:03}  {:<8} {kind:<5} {how} {} {} {} {}",
            "AX",
            time(from),
            time(from + used(p, len)),
            time(at),
            time(end)
        );
        if p.speed != 1.0 {
            let fps = p.speed * film.rate.fps();
            let _ = writeln!(
                out,
                "M2   {:<8} {fps:05.1}                {}",
                "AX",
                time(from)
            );
        }
        if let Some(b) = met.filter(|_| d.is_some()) {
            let _ = writeln!(out, "* FROM CLIP NAME: {}", film.files[b.file].name);
            let _ = writeln!(out, "* TO CLIP NAME: {}", film.files[p.file].name);
        } else {
            let _ = writeln!(out, "* FROM CLIP NAME: {}", film.files[p.file].name);
        }
        let _ = writeln!(out, "* SOURCE FILE: {}", film.files[p.file].path.display());
        before = Some(p);
    }
    if film.lanes.first().is_some_and(|f| std::ptr::eq(f, l)) {
        for m in &film.marks {
            let colour = match m.colour.as_str() {
                "" => "YELLOW".to_owned(),
                c => c.to_uppercase(),
            };
            let words = m.words.replace(['\r', '\n'], " ");
            let _ = writeln!(out, "* LOC: {} {colour:<7} {words}", time(m.at));
        }
    }
    out
}
