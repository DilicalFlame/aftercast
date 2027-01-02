//! Each track as a sound of its own, all as long as the video: laid over each other they are the
//! mix, without what the whole of it goes through.

use super::*;

/// Writes the voice (the sound of `voice`, which plays `plan`) and every track that is heard to
/// a WAV in the folder `to`. Their names.
pub fn tracks_apart(
    ctx: &mut Ctx,
    voice: &Path,
    plan: &[Seg],
    resolve: &dyn Fn(&Clip) -> Option<Media>,
    to: &Path,
) -> Result<Vec<String>> {
    let mut seq = part::for_plan(ctx, plan)?;
    let heard: Vec<String> = on(&seq)
        .filter(|(_, k)| *k == TrackKind::Audio)
        .map(|(c, _)| c.id.clone())
        .collect();
    seq.clips.retain(|c| heard.contains(&c.id));
    seq.whole.chain.clear();
    let (media, _) = prepare(ctx, &seq, seq.size[0], resolve)?;
    let beside = Beside::of(ctx, &seq, plan)?;
    let length = edit::length(plan);
    fs::create_dir_all(to).map_err(|e| format!("{}: {e}", to.display()))?;
    let mut strips = vec![(None, "Voice".to_owned())];
    if seq.voice_off {
        strips.clear();
    }
    let used = |t: &&Track| seq.clips.iter().any(|c| c.track == t.id);
    let tracks = seq.tracks.iter().filter(used);
    strips.extend(tracks.map(|t| (Some(t.id.clone()), t.name.clone())));
    let (mut names, all) = (Vec::new(), strips.len());
    for (n, (id, name)) in strips.into_iter().enumerate() {
        let mut one = seq.clone();
        one.voice_off = id.is_some();
        let mine = |c: &Clip| Some(&c.track) == id.as_ref();
        let media: Vec<_> = (seq.clips.iter().zip(&media))
            .filter(|(c, _)| mine(c))
            .map(|(_, m)| m.clone())
            .collect();
        one.clips.retain(mine);
        let mut graph = String::new();
        sound(
            &mut graph,
            (&one, plan, length),
            &media,
            "0:a",
            true,
            &beside,
        );
        // It is mixed quieter, to be brought to a loudness: back to what it was.
        let _ = write!(graph, ";\n[aout]volume={:.0}dB[out]", loud::ROOM);
        let safe = |c: char| {
            if c.is_alphanumeric() || " -_".contains(c) {
                c
            } else {
                '-'
            }
        };
        let name: String = name.chars().map(safe).collect();
        let name = format!("{} {}.wav", n + 1, name.trim());
        let filter = to.join("track.filter");
        fs::write(&filter, graph).map_err(|e| e.to_string())?;
        let args: Vec<OsString> = vec![
            "-i".into(),
            voice.into(),
            "-/filter_complex".into(),
            filter.clone().into(),
            "-map".into(),
            "[out]".into(),
            "-c:a".into(),
            "pcm_s24le".into(),
            "-t".into(),
            format!("{length:.3}").into(),
            to.join(&name).into(),
        ];
        let part = |n: usize| n as f64 / all as f64;
        ctx.begin_task("export", ctx.derived("logs/seq.log"));
        let made = ctx.part(part(n), part(n + 1), |ctx| tool::ffmpeg(ctx, args, length));
        ctx.end();
        let _ = fs::remove_file(filter);
        made?;
        names.push(name);
    }
    match names.is_empty() {
        true => Err("No track is heard".into()),
        false => Ok(names),
    }
}
