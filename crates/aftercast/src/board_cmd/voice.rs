//! A voice over the timeline, and the clips that are heard.

use super::*;

/// The transcript past the recording's end, brought up to the timeline: lines go where their
/// clips went, and the voiceover's clips not heard yet (and `also`, heard before) are heard.
/// With `hear` false nothing is transcribed. Returns how many clips are left to hear and
/// whether lines moved.
pub fn voiceover(
    home: &Home,
    ctx: &mut Ctx,
    also: &[String],
    hear: bool,
) -> Result<(usize, bool), String> {
    let path = ctx.derived("chunks.json");
    let Ok(text) = fs::read_to_string(&path) else {
        return Ok((0, false));
    };
    let mut lines: edit::Chunks = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    let (clips, files): (Vec<_>, Vec<_>) = said(home, &ctx.dir, ctx.master()?.duration_s)?
        .into_iter()
        .unzip();
    let times = |c: &[edit::Chunk]| c.iter().map(|c| (c.start, c.end)).collect::<Vec<_>>();
    let before = times(&lines.chunks);
    let due = edit::follow(&mut lines.chunks, &clips, also);
    let moved = before != times(&lines.chunks);
    if moved {
        edit::save_lines(ctx, &lines)?;
    }
    if !hear {
        return Ok((due.len(), moved));
    }
    for &n in &due {
        let c = &clips[n];
        edit::hear_file(
            ctx,
            &files[n],
            (c.from, c.speed),
            [c.start, c.end],
            Some(&c.id),
        )?;
    }
    Ok((0, moved || !due.is_empty()))
}

/// What the lines heard from a clip say they are from: at another speed they are others, and
/// are heard again.
pub fn heard_as(c: &Clip, m: &Media) -> String {
    match c.rate() * m.read.pace {
        1.0 => c.id.clone(),
        speed => format!("{}@{speed}", c.id),
    }
}

/// The clips lines were heard from, to be heard again after the recording is.
pub fn heard_clips(ctx: &Ctx) -> Vec<String> {
    fs::read_to_string(ctx.derived("chunks.json"))
        .ok()
        .and_then(|t| serde_json::from_str::<edit::Chunks>(&t).ok())
        .into_iter()
        .flat_map(|c| c.chunks)
        .filter_map(|c| c.heard.map(|h| h.clip))
        .collect()
}
