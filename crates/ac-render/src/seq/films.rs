//! The timelines of a project: the main one, and one for each video that has its own.
//!
//! A place says which: the project's folder is the main one (`ai/timeline.json`, its cuts in
//! `.trash/cuts.json`), a file in `ai/timelines/` another, with its cuts inside. What reads or
//! changes a timeline or the cuts takes a place.

use super::*;

const FILMS: &str = "ai/timelines";

/// Where the timeline of video `id` is, whether it has one or not.
pub fn place(dir: &Path, id: &str) -> PathBuf {
    dir.join(FILMS).join(format!("{id}.json"))
}

/// Whether a place is one video's own timeline, not the project's.
pub fn own(place: &Path) -> bool {
    place.extension().is_some_and(|e| e == "json")
}

/// The file a place's timeline is in.
pub fn file(place: &Path) -> PathBuf {
    match own(place) {
        true => place.to_owned(),
        false => place.join(FILE),
    }
}

/// The videos with a timeline of their own.
pub fn ids(dir: &Path) -> Vec<String> {
    let files = fs::read_dir(dir.join(FILMS))
        .into_iter()
        .flatten()
        .flatten();
    let mut out: Vec<String> = files
        .filter_map(|e| Some(e.file_name().to_str()?.strip_suffix(".json")?.to_owned()))
        .collect();
    out.sort();
    out
}

/// Every timeline of the project, the main one first.
pub fn all(dir: &Path) -> Result<Vec<(PathBuf, Sequence)>> {
    let places = ids(dir).into_iter().map(|id| place(dir, &id));
    std::iter::once(dir.to_owned())
        .chain(places)
        .map(|p| Ok((p.clone(), load(&p)?)))
        .collect()
}

/// The main one with the clips of all: for what files the project uses.
pub fn together(dir: &Path) -> Result<Sequence> {
    let mut every = all(dir)?.into_iter().map(|a| a.1);
    let mut out = every.next().unwrap_or_default();
    out.clips.extend(every.flat_map(|s| s.clips));
    Ok(out)
}

/// The timeline of a video cut from the recording in `cuts`, as it is without one: what of the
/// main one lies over it, and only its stretches left of the recording.
pub fn of_video(ctx: &Ctx, cuts: &[crate::Cut], upright: bool) -> Result<Sequence> {
    let mut seq = load(&ctx.dir)?;
    let recorded = ctx.master()?.duration_s;
    let hundredth = |t: f64| (t * 100.0).round() / 100.0;
    let keep: Vec<[f64; 2]> = cuts
        .iter()
        .map(|c| [hundredth(c.start), hundredth(c.end).min(recorded)])
        .collect();
    if keep.windows(2).any(|w| w[1][0] < w[0][1] - 0.011) {
        return Err(
            "Its stretches are not in the order they were recorded: put them in order first".into(),
        );
    }
    let shows = |a: f64, b: f64| keep.iter().any(|k| a < k[1] && b > k[0]);
    seq.clips.retain(|c| shows(c.start, c.end));
    (seq.markers).retain(|m| match &m.clip {
        Some(id) => seq.clips.iter().any(|c| c.id == *id),
        None => shows(m.at, m.at + 0.001),
    });
    if upright && ctx.master()?.width > 0 {
        seq.size = [crate::UPRIGHT.0, crate::UPRIGHT.1];
    }
    (seq.tail, seq.marks, seq.marked) = (0.0, Marks::default(), true);
    let gone = edit::less(&[[0.0, recorded]], &edit::merge(keep.clone()));
    let main = edit::load(&ctx.dir)?;
    let muted = edit::muted(&main);
    let op = |id, why: &str, ranges, mute| edit::Op {
        id,
        why: why.into(),
        ranges,
        restore: false,
        mute,
    };
    let mut ops = vec![op(1, "not in this video", gone, false)];
    if !muted.is_empty() {
        ops.push(op(2, "silenced", muted, true));
    }
    let speeds = cuts.iter().zip(&keep).filter(|(c, _)| c.speed != 1.0);
    seq.cut = Some(edit::Cuts {
        schema_version: 1,
        loudness: main.loudness,
        ops,
        speeds: speeds
            .map(|(c, k)| edit::Pace {
                from: k[0],
                to: k[1],
                speed: c.speed,
            })
            .collect(),
        ..edit::Cuts::default()
    });
    Ok(seq)
}

/// Gives video `id` a timeline of its own; the one it has stays. Where it is.
pub fn start(ctx: &Ctx, id: &str) -> Result<PathBuf> {
    let to = place(&ctx.dir, id);
    if !to.is_file() {
        let c = crate::checked(ctx, id)?;
        let seq = of_video(ctx, &c.cuts, c.item.upright().is_some())?;
        fs::create_dir_all(to.parent().expect("has a parent")).map_err(|e| e.to_string())?;
        ac_post::write_json(&to, &seq)?;
    }
    Ok(to)
}
