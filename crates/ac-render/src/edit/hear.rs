//! The words of the lines: what the transcriber heard, kept and heard again.

use super::*;

/// The words of a sound laid on the timeline, written into the transcript at the seconds it
/// plays (`at`, of the recording, past its end too): `file` from its second `from`. The
/// lines that were there are replaced, every other line stays. Returns how many came.
pub fn hear_file(
    ctx: &mut Ctx,
    file: &Path,
    (from, speed): (f64, f64),
    at: [f64; 2],
    clip: Option<&str>,
) -> Result<usize> {
    let mut all = chunks(ctx, false)?;
    let length = at[1] - at[0];
    if length < CHUNK_MIN_S {
        return Err("too short to hear".into());
    }
    let wav = ctx.derived("heard.wav");
    ctx.begin_task("pauses", ctx.derived("logs/edit.log"));
    let (ss, t) = (
        format!("{:.3}", from * speed),
        format!("{:.3}", length * speed),
    );
    let mut args: Vec<OsString> = vec!["-ss".into(), ss.into(), "-t".into(), t.into()];
    args.extend(["-i".into(), file.into()]);
    args.extend(["-vn", "-ac", "1", "-ar", "16000"].map(OsString::from));
    if speed != 1.0 {
        args.extend(["-af".into(), format!("rubberband=tempo={speed:.5}").into()]);
    }
    args.extend(["-y".into(), wav.clone().into()]);
    let cut = tool::ffmpeg(ctx, args, length);
    let quiet = cut.and_then(|_| {
        let filter = format!("silencedetect=noise={CHUNK_NOISE_DB}dB:d={CHUNK_GAP_S}");
        let mut args: Vec<OsString> = vec!["-i".into(), wav.clone().into(), "-af".into()];
        args.extend([filter.into(), "-f".into(), "null".into(), "-".into()]);
        tool::ffmpeg(ctx, args, length)
    });
    ctx.end();
    let spans = voiced(&detected(&quiet?), 0.0, length);
    let heard = if spans.is_empty() {
        Ok(Vec::new())
    } else {
        transcribe_in(ctx, &wav, Vec::new(), &spans, false).map(|c| c.chunks)
    };
    let _ = fs::remove_file(&wav);
    let mut parts = heard?;
    fix_terms(ctx, &mut parts)?;
    for c in &mut parts {
        (c.start, c.end) = (c.start + at[0], c.end + at[0]);
        for w in &mut c.words {
            (w.s, w.e) = (w.s + at[0], w.e + at[0]);
        }
        c.heard = clip.map(|id| Heard {
            clip: id.to_owned(),
            offset: at[0] - from,
            from,
            to: from + length,
        });
    }
    let count = parts.len();
    all.chunks.retain(|c| {
        let middle = (c.start + c.end) / 2.0;
        middle < at[0] || middle >= at[1]
    });
    all.chunks.extend(parts);
    all.chunks.sort_by(|a, b| a.start.total_cmp(&b.start));
    save_lines(ctx, &all)?;
    Ok(count)
}

/// Hears the speech from `span[0]` to `span[1]` again, widened to whole lines, with its
/// pauses found afresh: for a stretch a model got wrong, or to try another model on it (the
/// one `ctx` names). Later chunks are numbered on; cuts are times, so they stay. Returns how
/// many lines the stretch has now.
pub fn rehear(ctx: &mut Ctx, span: [f64; 2]) -> Result<usize> {
    let mut all = chunks(ctx, false)?;
    let c = &all.chunks;
    // The lines the stretch touches: none when it lies in a pause.
    let first = c.iter().position(|c| c.end > span[0]).unwrap_or(c.len());
    let last = c
        .iter()
        .rposition(|c| c.start < span[1])
        .map_or(0, |i| i + 1);
    let last = last.max(first);
    let (mut a, mut b) = (span[0].max(0.0), span[1].min(duration(ctx)?));
    if first < last {
        (a, b) = (a.min(c[first].start), b.max(c[last - 1].end));
    }
    if b - a < CHUNK_MIN_S {
        return Err("too short a stretch to hear".into());
    }
    let pauses = detect(ctx, CHUNK_GAP_S, CHUNK_NOISE_DB, Some([a, b]))?;
    let spans = voiced(&pauses, a, b);
    if spans.is_empty() {
        return Err("nothing but silence there".into());
    }
    let mut parts = transcribe(ctx, &spans, false)?.chunks;
    fix_terms(ctx, &mut parts)?;
    let count = parts.len();
    carried(&all.chunks[first..last], &mut parts);
    all.chunks.splice(first..last, parts);
    save_lines(ctx, &all)?;
    Ok(count)
}

pub(super) fn backend(ctx: &Ctx) -> &'static str {
    match ctx.config.post.transcriber {
        ac_core::config::Transcriber::Groq => "groq",
        _ => "faster-whisper",
    }
}

/// Whether the chunks are missing or were made from other audio, or by another model or
/// language, than the project has now.
pub fn chunks_stale(ctx: &Ctx) -> bool {
    let path = ctx.derived(CHUNKS);
    let Ok(have) = read_json::<Chunks>(&path) else {
        return true;
    };
    let time = |p: PathBuf| fs::metadata(p).and_then(|m| m.modified()).ok();
    let model = match backend(ctx) {
        "groq" => format!("groq:{}", ctx.whisper_model()),
        _ => ctx.whisper_model().to_owned(),
    };
    have.model != model
        || (ctx.language() != "auto" && have.language != ctx.language())
        || time(ctx.speech()) > time(path)
}

/// Each span of the source transcribed on its own (transcribe.py --chunks). With `resume`
/// the spans heard are kept in `derived/chunks.part.jsonl` as they come, so a run that was
/// stopped goes on from there (as long as the audio, the model and the language are the same).
pub(super) fn transcribe(ctx: &mut Ctx, spans: &[[f64; 2]], resume: bool) -> Result<Chunks> {
    let speech = ctx.speech();
    let mute = ac_post::mute(ctx)?;
    transcribe_in(ctx, &speech, mute, spans, resume)
}

/// [`transcribe`] of any sound file, its times that file's own.
pub(super) fn transcribe_in(
    ctx: &mut Ctx,
    speech: &Path,
    mute: Vec<OsString>,
    spans: &[[f64; 2]],
    resume: bool,
) -> Result<Chunks> {
    let tasks = ctx.derived("chunks.tasks.json");
    let out = ctx.derived("chunks.out.json");
    let part = ctx.derived("chunks.part.jsonl");
    write_json(&tasks, &serde_json::json!({ "chunks": spans }))?;
    let script = tool::write_helpers(&ctx.home)?.join("transcribe.py");
    let python = ctx.home.python(&ctx.config.paths.python);
    let models = ctx.home.models_dir();
    let mut args: Vec<OsString> = vec![
        script.into(),
        "--backend".into(),
        backend(ctx).into(),
        "--chunks".into(),
        tasks.clone().into(),
        "--model".into(),
        ctx.whisper_model().into(),
        "--compute".into(),
        ctx.config.post.whisper_compute_type.clone().into(),
        "--language".into(),
        ctx.language().into(),
        "--in".into(),
        speech.into(),
        "--out".into(),
        out.clone().into(),
    ];
    if models.exists() {
        args.extend(["--models".into(), models.into()]);
    }
    args.extend(mute);
    if resume {
        let audio = fs::metadata(ctx.speech()).ok();
        let key = format!(
            "{} {} {} {} {:?}",
            backend(ctx),
            ctx.whisper_model(),
            ctx.language(),
            audio.as_ref().map_or(0, fs::Metadata::len),
            audio.and_then(|m| m.modified().ok()),
        );
        args.extend([
            "--resume".into(),
            part.clone().into(),
            "--resume-key".into(),
            key.into(),
        ]);
    }
    ctx.begin_task("chunks", ctx.derived("logs/edit.log"));
    let r = tool::run_lines(ctx, &python.to_string_lossy(), args, |line| {
        if let Some(f) = line
            .strip_prefix("progress ")
            .and_then(|f| f.trim().parse().ok())
        {
            ctx.set_progress(f);
        }
    });
    ctx.end();
    let found = r.and_then(|()| read_json(&out));
    let _ = fs::remove_file(&tasks);
    let _ = fs::remove_file(&out);
    if resume && found.is_ok() {
        let _ = fs::remove_file(&part);
    }
    found
}

/// The speech chunks still in the edit, with their numbers (from 1).
pub(super) fn kept_chunks<'a>(
    chunks: &'a [Chunk],
    removed: &[[f64; 2]],
) -> Vec<(usize, &'a Chunk)> {
    chunks
        .iter()
        .enumerate()
        .filter(|(_, c)| c.is_said() && !inside((c.start + c.end) / 2.0, removed))
        .map(|(i, c)| (i + 1, c))
        .collect()
}
