//! A checked video made into a file with ffmpeg.

use super::*;

/// As [`render`], and once more by the processor when the graphics card's encoder gave up.
pub(super) fn render(ctx: &mut Ctx, c: &Checked, tl: &Timeline, opts: &Options) -> Result<Outcome> {
    // Those of this video alone.
    let others = std::mem::take(&mut ctx.notes);
    let done = export::encoders::with_another(ctx, |ctx| once(ctx, c, tl, opts));
    ctx.notes.splice(0..0, others);
    done
}

fn once(ctx: &mut Ctx, c: &Checked, tl: &Timeline, opts: &Options) -> Result<Outcome> {
    let began = std::time::Instant::now();
    let plan = opts.export.as_ref();
    let only = plan.map(|p| p.within(c));
    let only = only.transpose()?;
    let c = only.as_ref().unwrap_or(c);
    let item = &c.item;
    let whole_dir = out_dir(&ctx.dir, item);
    let made = opts.made.get(ctx.film().unwrap_or_default());
    let slices = made.and_then(|m| m.slices.as_ref());
    let recorded = ctx.master()?;
    let sound_only = plan.is_some_and(export::Plan::sound_only);
    if sound_only {
    } else if slices.is_none()
        && (ctx.shown_draft() || (ctx.film().is_some() && recorded.width == 0))
    {
        return Err(
            "the video is only made small so far: export this one in the app or with `aftercast render`"
                .into(),
        );
    }
    if !sound_only && slices.is_none() && seq::made_stale(ctx) {
        return Err(
            "the timeline changed since the video was made: export this one in the app or with `aftercast render`"
                .into(),
        );
    }
    let mut m = ctx.shown()?;
    let master = match slices {
        Some(s) => {
            (m.width, m.height, m.fps) = (s.width, s.height, s.fps);
            // Made again each time: the hash below goes by what it is made from.
            ctx.dir.join(&m.path)
        }
        None => ctx.shown_video()?,
    };
    let master = match sound_only {
        true => ctx.master_video()?,
        false => master,
    };
    let master = std::path::absolute(master).map_err(|e| e.to_string())?;
    if let Some(fps) = plan.and_then(|p| p.preset.fps) {
        m.fps = fps;
    }
    let audio_only = m.width == 0 || sound_only;
    // What an export makes on the way holds any codec; the last step makes the file of it.
    let clip = match (plan, audio_only) {
        (Some(_), _) => FILM,
        (None, true) => AUDIO,
        (None, false) => VIDEO,
    };
    if plan.is_some_and(|p| !p.sound_only()) && audio_only {
        return Err("there is no picture to export: choose a kind of sound".into());
    }
    let keys_mode = if item.keys_overlay && !audio_only {
        opts.keys
    } else {
        KeysOverlay::None
    };
    let captions_mode = if item.captions {
        match opts.captions {
            Captions::Burn if audio_only => Captions::Srt,
            c => c,
        }
    } else {
        Captions::None
    };
    let timeline = match slices {
        Some(s) => Some(s.of.clone()),
        None if audio_only && recorded.width == 0 => Some(seq::made_of(&ctx.place)),
        None => seq::added(ctx),
    };
    // The sound the edit is cut from: the voice as it was cleaned and mended.
    let voice = match slices.is_none() && plan.is_some() {
        true => edit::source(ctx).ok().filter(|v| *v != master),
        false => None,
    };
    let voice = voice.map(|v| std::path::absolute(v).map_err(|e| e.to_string()));
    let voice = voice.transpose()?;
    let cfg = &ctx.config.render;
    let theme = &ctx.config.overlay;
    let hash = {
        let stamp = |p: &Path| {
            fs::metadata(p)
                .ok()
                .map(|m| (m.len(), m.modified().ok().map(|t| format!("{t:?}"))))
        };
        // What is seen and heard alone: the words around a video (its title, description,
        // tags, notes) change `upload.txt`, and are no reason to encode it again.
        let seen = Item {
            title: String::new(),
            slug: String::new(),
            hook: None,
            description: None,
            tags: Vec::new(),
            evidence: Vec::new(),
            confidence: None,
            notes: None,
            stage: None,
            ..item.clone()
        };
        let inputs = serde_json::json!({
            "item": seen,
            "cuts": c.cuts,
            "encoder": format!("{:?}", cfg.encoder),
            "export": plan,
            "voice": voice.as_ref().map(|v| format!("{v:?} {:?}", stamp(v))),
            "cq": cfg.cq,
            "keys": format!("{keys_mode:?}"),
            "captions": format!("{captions_mode:?}"),
            "theme": [&theme.font_mono, &theme.font_sans, &theme.bg, &theme.accent, &theme.fg],
            "master": match slices {
                Some(s) => serde_json::json!(s.of),
                None => serde_json::json!([master.to_string_lossy(), format!("{:?}", stamp(&master))]),
            },
            "words": format!("{:?}", stamp(&ctx.derived("words.json"))),
            // The captions as they come out, not only the file they are made from: the
            // editor calls a video changed when these differ from the ones it was exported
            // with, and what it calls changed must export again.
            "said": (captions_mode != Captions::None).then(|| captions_srt(tl, c)),
            "languages": (captions_mode != Captions::None).then(|| in_languages(tl, c)),
            "timeline": timeline,
            "keys_file": format!("{:?}", stamp(&ctx.dir.join("keys.jsonl.zst"))),
        });
        Sha256::digest(inputs.to_string())
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<String>()
    };
    // A new title gives the folder a new name: the one it was exported to follows.
    if !whole_dir.exists()
        && let Some(was) = whole_dir
            .parent()
            .and_then(|p| fs::read_dir(p).ok())
            .and_then(|d| {
                let mine = format!("{}_", item.id);
                d.flatten().map(|e| e.path()).find(|p| {
                    p.is_dir()
                        && p.file_name()
                            .is_some_and(|n| n.to_string_lossy().starts_with(&mine))
                })
            })
    {
        let _ = fs::rename(was, &whole_dir);
    }
    let dir = plan.map_or_else(|| whole_dir.clone(), |p| p.folder(&whole_dir));
    let meta_path = dir.join("meta.json");
    if !opts.force
        && let Ok(mut meta) = read_json::<Meta>(&meta_path)
        && meta.input_hash == hash
        && (meta.outputs.first()).is_some_and(|o| dir.join(o).exists())
    {
        // The same picture and sound; its words may be new.
        write(&dir.join(UPLOAD), &upload_text(item))?;
        if !meta.outputs.iter().any(|o| o == UPLOAD) {
            meta.outputs.push(UPLOAD.to_owned());
        }
        meta.item = item.clone();
        write_json(&meta_path, &meta)?;
        return Ok(Outcome::UpToDate);
    }
    fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    for name in OUTPUTS {
        let _ = fs::remove_file(dir.join(name));
    }
    export::clear(&dir);
    for (code, _, _) in languages::LANGUAGES {
        let _ = fs::remove_file(dir.join(format!("captions.{code}.srt")));
    }

    let total = c.out_len();
    let frame = match item.upright() {
        Some(_) if !audio_only => UPRIGHT,
        _ => (m.width, m.height),
    };
    let frame = plan.map_or(frame, |p| p.frame(frame));
    let mut outputs = vec![clip.to_owned(), UPLOAD.to_owned()];
    let mut warnings = c.warnings.clone();
    warnings.extend(ctx.notes.iter().cloned());
    write(&dir.join(UPLOAD), &upload_text(item))?;

    let srt = (captions_mode != Captions::None)
        .then(|| captions_srt(tl, c))
        .filter(|s| !s.is_empty());
    if let Some(srt) = &srt {
        write(&dir.join("captions.srt"), srt)?;
        outputs.push("captions.srt".into());
    }
    if captions_mode != Captions::None {
        for (code, srt) in in_languages(tl, c) {
            let name = format!("captions.{code}.srt");
            write(&dir.join(&name), &srt)?;
            outputs.push(name);
        }
    }
    // What is burned in: an .ass with the look the video names.
    if captions_mode == Captions::Burn
        && let Some(ass) = subs::captions_ass(
            &tl.captions(c, item.at_once()),
            &theme.font_sans,
            item.upright().is_some(),
            (
                item.caption_skin.unwrap_or(Skin::Plain),
                item.caption_highlight,
                item.caption_place,
            ),
            &item.caption_strong,
        )
    {
        let ass = match &item.caption_tune {
            Some(t) => subs::tuned(&ass, t),
            None => ass,
        };
        write(&dir.join("captions.ass"), &ass)?;
        outputs.push("captions.ass".into());
    }
    let ass = if keys_mode == KeysOverlay::None {
        None
    } else {
        let mut keys: Vec<(f64, ac_capture::keys::KeyRecord)> = ac_post::keys(ctx)
            .into_iter()
            .filter_map(|k| Some((ctx.rec(k.t)?, k)))
            .collect();
        keys.sort_by(|a, b| a.0.total_cmp(&b.0));
        subs::keys_ass(
            &keys,
            &c.cuts,
            theme,
            frame,
            item.keys_skin.unwrap_or_default(),
            // Moved by hand: laid out from a corner, then put where it was dragged.
            match &item.keys_tune {
                Some(t) if t.at.is_some() => Corner::BottomLeft,
                _ => item.keys_place.unwrap_or_default(),
            },
        )
        .map(|a| match &item.keys_tune {
            Some(t) => subs::tuned(&a, t),
            None => a,
        })
    };
    if let Some(ass) = &ass {
        write(&dir.join("keys.ass"), ass)?;
        outputs.push("keys.ass".into());
    } else if keys_mode != KeysOverlay::None {
        warnings.push("no keystrokes in these ranges, so no keys overlay".into());
    }

    ctx.begin_task(
        &format!("{} {}", item.kind.name(), item.id),
        dir.join("render.log"),
    );
    let mut commands = Vec::new();
    // The one bar, shared by the encodes there are: this one, the timeline over it and the
    // last step of an export, which is quick where the picture is ready.
    let whole = match plan {
        None => 1.0,
        Some(p) if p.sound_only() || p.direct().is_some() => 0.96,
        Some(_) => 0.5,
    };
    let apart = plan.is_some_and(|p| p.ask.tracks);
    let sounds = audio_only && plan.is_some() && (apart || seq::mixes(ctx));
    let over = slices.is_none() && (sounds || (timeline.is_some() && !audio_only));
    let first = match over {
        true if !audio_only && seq::pictured(ctx) => 0.5,
        true => 0.95,
        false => 1.0,
    };
    let cuts = edit::load(&ctx.place)?;
    let muted = edit::muted(&cuts);
    // Of a made video the sound is as loud as it is wanted already.
    let loudness = (edit::wanted(ctx, &cuts))
        .filter(|_| (recorded.width > 0 || plan.is_some()) && slices.is_none());
    // Words lie over the timeline's pictures: where those come after, so do they.
    let after = over && !audio_only && seq::pictured(ctx);
    let mut all = burning(
        ctx,
        &dir,
        keys_mode == KeysOverlay::Burn && ass.is_some(),
        captions_mode,
    );
    if let Some(p) = plan.filter(|p| p.preset.notes && !audio_only) {
        let time = export::notes_over(&dir, p, &item.title, frame, m.fps)?;
        all.push(ass_filter(ctx, &dir.join("notes.ass")));
        all.extend(time);
    }
    let (burn, burnt) = match after {
        true => (all, Vec::new()),
        false => (Vec::new(), all),
    };
    // The last picture made is the one in the file, in its codec and its size.
    let last = plan.filter(|p| p.direct().is_some()).map(|p| p.codec(ctx));
    let way = Way {
        codec: match &last {
            Some(codec) if !after => codec.clone(),
            _ => video_codec(ctx),
        },
        sound: seq::sound_codec(ctx).0,
        seen: !audio_only,
        scale: plan.filter(|p| p.preset.size.is_some()).map(|_| frame),
        burn: &burnt,
        voice: voice.as_deref(),
        out: clip,
    };
    let result = ctx.part(0.0, first * whole, |ctx| {
        encode(
            ctx,
            c,
            &dir,
            &master,
            slices,
            &m,
            total,
            (recorded.duration_s, &muted),
            &way,
            &mut commands,
        )
    });
    ctx.end();
    result?;

    // The recording's own picture: the timeline's sounds, pictures and titles go over it.
    if over {
        let plan: Vec<edit::Seg> = c
            .cuts
            .iter()
            .map(|k| edit::Seg {
                start: k.start,
                end: k.end,
                speed: k.speed,
            })
            .collect();
        // ponytail: a second encode where there are pictures; one graph for both if that matters.
        let found = |k: &seq::Clip| made?.media.get(&k.id).cloned();
        if apart {
            outputs = seq::tracks_apart(ctx, &dir.join(clip), &plan, &found, &dir)?;
        }
        let missing = ctx.part(first * whole, whole, |ctx| match audio_only {
            true => seq::mix(ctx, &dir.join(clip), &plan, None, &found),
            false => {
                let look = seq::Over {
                    frame,
                    fps: m.fps,
                    burn: &burn,
                    codec: last.clone(),
                };
                seq::over(ctx, &dir.join(clip), &plan, &look, &found)
            }
        })?;
        if !missing.is_empty() {
            warnings.push(format!("left out, not found: {}", missing.join(", ")));
        }
    }

    if let Some(l) = loudness {
        let to = dir.join(format!("loud-{clip}"));
        ctx.begin_task("export", dir.join("render.log"));
        let of = (total, seq::sound_codec(ctx).0);
        let r = ctx.part(whole, whole, |ctx| {
            seq::bring(ctx, (&dir.join(clip), 0.0), l, &to, of)
        });
        ctx.end();
        r?;
        fs::rename(&to, dir.join(clip)).map_err(|e| format!("{}: {e}", to.display()))?;
    }

    if keys_mode == KeysOverlay::Alpha && ass.is_some() {
        let args: Vec<String> = vec![
            "-f".into(),
            "lavfi".into(),
            "-i".into(),
            format!(
                "color=c=black@0.0:s={}x{}:r={}:d={total:.3},format=rgba",
                frame.0, frame.1, m.fps
            ),
            "-vf".into(),
            format!(
                "ass=keys.ass:alpha=1{}",
                fontsdir(ctx.home.root(), &dir.join("keys.ass"))
            ),
            "-c:v".into(),
            "prores_ks".into(),
            "-profile:v".into(),
            "4444".into(),
            "-pix_fmt".into(),
            "yuva444p10le".into(),
            "keys.mov".into(),
        ];
        ctx.begin_task(&format!("keys {}", item.id), dir.join("render.log"));
        let result = ffmpeg(ctx, &dir, &args, total, &mut commands);
        ctx.end();
        result?;
        outputs.push("keys.mov".into());
    }

    if let Some(p) = plan {
        ctx.begin_task(&format!("file {}", item.id), dir.join("render.log"));
        // Each track on its own is there already.
        let made = match apart {
            true => Ok(Vec::new()),
            false => ctx.part(whole, 1.0, |ctx| {
                export::finish(ctx, &dir, clip, p, &c.cuts, &mut commands)
            }),
        };
        ctx.end();
        let made = made?;
        if !made.is_empty() {
            outputs.splice(0..1, made);
        }
    }

    let thumb = subs::thumb_time(&tl.words, &c.cuts, total);
    let args: Vec<String> = vec![
        "-ss".into(),
        format!("{thumb:.3}"),
        "-i".into(),
        clip.into(),
        "-frames:v".into(),
        "1".into(),
        "-q:v".into(),
        "2".into(),
        "thumb.jpg".into(),
    ];
    if !audio_only && !plan.is_some_and(|p| p.ask.frame) {
        ctx.begin_task(&format!("thumb {}", item.id), dir.join("render.log"));
        let result = ffmpeg(ctx, &dir, &args, 0.0, &mut commands);
        ctx.end();
        result?;
        outputs.push("thumb.jpg".into());
    }

    let probe = tool::probe(ctx, &dir.join(clip))?;
    let duration_s = probe["format"]["duration"]
        .as_str()
        .and_then(|d| d.parse::<f64>().ok())
        .ok_or("ffprobe gave no duration for the rendered clip")?;
    if (duration_s - total).abs() > 1.5 / tl.fps.max(1.0) {
        warnings.push(format!("rendered {duration_s:.3} s, expected {total:.3} s"));
    }
    let mut encoder = String::new();
    if let Some(p) = plan {
        let _ = fs::remove_file(dir.join(FILM));
        let bytes = |o: &String| fs::metadata(dir.join(o)).map_or(0, |m| m.len());
        let took = (total, bytes(&outputs[0]), began.elapsed().as_secs_f64());
        let (size, fps) = if audio_only {
            ((1, 1), 1.0)
        } else {
            (frame, m.fps)
        };
        if p.ask.from.is_none() && !p.ask.tracks && !p.ask.frame {
            export::note(ctx, p, size, fps, took);
        }
        if let Some(codec) = p.preset.picture {
            encoder = export::encoders::encoder(ctx, codec);
        }
    }
    write_json(
        &meta_path,
        &Meta {
            export: plan.map(|p| p.ask.clone()),
            encoder,
            item: item.clone(),
            ranges: c.cuts.clone(),
            outputs,
            input_hash: hash,
            keys_overlay: format!("{keys_mode:?}").to_lowercase(),
            captions: format!("{captions_mode:?}").to_lowercase(),
            commands,
            expected_duration_s: round_ms(total),
            duration_s,
            warnings,
            timeline,
        },
    )?;
    Ok(Outcome::Rendered { duration_s })
}

/// How the main encode is made.
pub(super) struct Way<'a> {
    codec: Vec<String>,
    sound: &'a [&'a str],
    /// Whether it has a picture.
    seen: bool,
    /// The frame it is brought to.
    scale: Option<(u32, u32)>,
    burn: &'a [String],
    /// What is heard in place of the recording's own sound.
    voice: Option<&'a Path>,
    out: &'a str,
}

/// The main encode: every cut from the master, speed-adjusted, concatenated, with burned-in
/// overlays when asked.
#[allow(clippy::too_many_arguments)]
pub(super) fn encode(
    ctx: &mut Ctx,
    c: &Checked,
    dir: &Path,
    master: &Path,
    slices: Option<&seq::Slices>,
    m: &ac_post::Master,
    total: f64,
    // Where the recording ends, and what of it is silenced.
    (recorded, muted): (f64, &[[f64; 2]]),
    way: &Way<'_>,
    commands: &mut Vec<String>,
) -> Result<()> {
    // Of a made video: read from the edit's scenes and sound, put back where it was recorded.
    let reads = match slices {
        None => Vec::new(),
        Some(s) => {
            let read = |k: &Cut| s.cut(k.start, k.end, k.speed);
            c.cuts.iter().map(read).collect::<Result<Vec<_>>>()?
        }
    };
    let has_audio = slices.is_none()
        && way.voice.is_none()
        && tool::probe(ctx, master)?["streams"]
            .as_array()
            .is_some_and(|s| s.iter().any(|s| s["codec_type"] == "audio"));
    let n = c.cuts.len();
    let mut args: Vec<String> = Vec::new();
    let input = |args: &mut Vec<String>, path: &Path, at: f64, len: f64| {
        args.extend([
            "-ss".into(),
            format!("{at:.3}"),
            "-t".into(),
            format!("{len:.3}"),
            "-i".into(),
            path.to_string_lossy().into_owned(),
        ]);
    };
    if let Some(s) = slices {
        for r in &reads {
            input(&mut args, r.path, r.at, r.len);
        }
        for r in &reads {
            input(&mut args, &s.sound, r.sound_at, r.len);
        }
    } else {
        for cut in &c.cuts {
            // After the recording there is black and silence.
            if cut.start >= recorded - 0.011 {
                let len = cut.end - cut.start;
                args.extend(["-f".into(), "lavfi".into(), "-i".into()]);
                args.push(format!(
                    "color=c=black:s={}x{}:r={}:d={len:.3}[out0];anullsrc=r=48000:cl=stereo:d={len:.3}[out1]",
                    m.width, m.height, m.fps
                ));
                continue;
            }
            // Where the voice waits one frame is enough: it is held.
            let least = if edit::waits(cut.speed) {
                3.0 / m.fps.max(1.0)
            } else {
                0.0
            };
            input(
                &mut args,
                master,
                cut.start,
                (cut.end - cut.start).max(least),
            );
        }
    }
    if !has_audio && slices.is_none() {
        for cut in &c.cuts {
            if let Some(voice) = way.voice.filter(|_| cut.start < recorded - 0.011) {
                input(&mut args, voice, cut.start, cut.end - cut.start);
                continue;
            }
            args.extend([
                "-f".into(),
                "lavfi".into(),
                "-t".into(),
                format!("{:.3}", cut.end - cut.start),
                "-i".into(),
                "anullsrc=r=48000:cl=stereo".into(),
            ]);
        }
    }
    let audio_only = !way.seen;
    let mut graph = Vec::new();
    for (i, cut) in c.cuts.iter().enumerate() {
        let s = cut.speed;
        let waits = edit::waits(s);
        // Read from the made video as it plays there, a wait has its length and sound already.
        let as_is = reads.get(i).is_some_and(|r| r.paced);
        if !audio_only {
            // An upright video is framed stretch by stretch: each may have its own layers.
            let wide = if c.item.upright().is_some() {
                format!("w{i}")
            } else {
                format!("v{i}")
            };
            let placed = (reads.get(i).filter(|r| !r.seen.is_empty()))
                .map_or(String::new(), |r| r.seen.clone() + ",");
            let pace = match (waits, as_is) {
                (_, true) => "setpts=PTS-STARTPTS".to_owned(),
                (true, _) => edit::still(cut.out_len()),
                _ => format!("setpts=(PTS-STARTPTS)/{s}"),
            };
            let grade = (c.item.grade).map_or_else(String::new, |g| g.filters(m.width));
            graph.push(format!(
                "[{i}:v]{placed}{pace},fps={}{grade}[{wide}]",
                m.fps
            ));
            if let Some((v, shown)) = c.item.framing(i) {
                graph.push(v.graph(
                    &shown,
                    &wide,
                    &format!("v{i}"),
                    &format!("u{i}"),
                    (m.width, m.height),
                    (cut.end - cut.start) / s,
                    m.fps,
                ));
            }
        }
        let a = if has_audio { i } else { n + i };
        let mut chain: Vec<String> = reads.get(i).map(|r| r.heard.clone()).into_iter().collect();
        chain.retain(|f| !f.is_empty());
        chain.push("asetpts=PTS-STARTPTS".to_owned());
        // Of a made video what is silenced is silent already.
        let quiet: Vec<String> = (muted.iter())
            .filter(|r| slices.is_none() && r[0] < cut.end && r[1] > cut.start)
            .map(|r| format!("between(t,{:.3},{:.3})", r[0] - cut.start, r[1] - cut.start))
            .collect();
        if !quiet.is_empty() {
            chain.push(format!("volume=0:enable='{}'", quiet.join("+")));
        }
        if waits && !as_is {
            let len = cut.out_len();
            chain.push(format!("volume=0,apad,atrim=duration={len:.3}"));
        } else if !as_is {
            chain.extend(atempo(s).into_iter().map(|f| format!("atempo={f}")));
        }
        if s > MUTE_ABOVE {
            chain.push("volume=0".into());
        }
        // Too short to hear, and no click where two stretches meet that did not in the recording.
        let (from, to) = (i.checked_sub(1).map(|i| &c.cuts[i]), c.cuts.get(i + 1));
        // (Of a made video each was faded with the voice.)
        let len = if slices.is_some() { 0.0 } else { cut.out_len() };
        if len > 0.1 && from.is_some_and(|p| (p.end - cut.start).abs() > 0.002) {
            chain.push("afade=t=in:d=0.01".into());
        }
        if len > 0.1 && to.is_some_and(|n| (n.start - cut.end).abs() > 0.002) {
            chain.push(format!("afade=t=out:st={:.3}:d=0.01", len - 0.01));
        }
        graph.push(format!("[{a}:a]{}[a{i}]", chain.join(",")));
    }
    if audio_only {
        let inputs: String = (0..n).map(|i| format!("[a{i}]")).collect();
        graph.push(format!("{inputs}concat=n={n}:v=0:a=1[ca]"));
        args.extend(
            ["-filter_complex", &graph.join(";"), "-map", "[ca]", "-c:a"].map(String::from),
        );
        args.extend(way.sound.iter().map(|a| (*a).to_owned()));
        args.extend(["-movflags", "+faststart", way.out].map(String::from));
        return ffmpeg(ctx, dir, &args, total, commands);
    }
    let inputs: String = (0..n).map(|i| format!("[v{i}][a{i}]")).collect();
    graph.push(format!("{inputs}concat=n={n}:v=1:a=1[cv][ca]"));
    let scale = way.scale.map(|(w, h)| {
        format!(
            "scale={w}:{h}:force_original_aspect_ratio=increase:flags=lanczos,crop={w}:{h},setsar=1"
        )
    });
    let mut burn: Vec<String> = scale.into_iter().chain(way.burn.iter().cloned()).collect();
    if burn.is_empty() {
        burn.push("null".into());
    }
    graph.push(format!("[cv]{}[vout]", burn.join(",")));
    args.extend([
        "-filter_complex".into(),
        graph.join(";"),
        "-map".into(),
        "[vout]".into(),
        "-map".into(),
        "[ca]".into(),
    ]);
    args.extend(way.codec.iter().cloned());
    args.push("-c:a".into());
    args.extend(way.sound.iter().map(|a| (*a).to_owned()));
    args.extend(["-movflags", "+faststart", way.out].map(String::from));
    ffmpeg(ctx, dir, &args, total, commands)
}

/// How a picture is encoded that is not an export's own (`render.encoder`, `render.cq`): as
/// good as whole where it is packed once more.
pub(crate) fn video_codec(ctx: &Ctx) -> Vec<String> {
    let quality = match ctx.config.render.asked.fine {
        true => 14,
        false => ctx.config.render.cq,
    };
    export::encoders::args(ctx, export::Codec::H264, quality, None, false)
}

/// The filters that draw the keys and the captions of a video into its picture.
fn burning(ctx: &Ctx, dir: &Path, keys: bool, captions: Captions) -> Vec<String> {
    let has = |name: &str| dir.join(name).exists();
    let captions = captions == Captions::Burn && has("captions.ass");
    let all = [("keys.ass", keys), ("captions.ass", captions)];
    let all = all.iter().filter(|x| x.1);
    all.map(|(name, _)| ass_filter(ctx, &dir.join(name)))
        .collect()
}

/// The filter that draws an `.ass` over a picture.
fn ass_filter(ctx: &Ctx, file: &Path) -> String {
    let path = file.to_string_lossy();
    let path = path.replace('\\', "/").replace(':', "\\:");
    format!("ass='{path}'{}", fontsdir(ctx.home.root(), file))
}

/// `:fontsdir=...` for the libass filter of `ass`: the aftercast folder's fonts when it
/// names one of them, else Windows' per-user fonts, which ffmpeg's libass does not see.
// ponytail: one folder a filter; a file naming both kinds gets the home's
pub(super) fn fontsdir(home: &Path, ass: &Path) -> String {
    let own = home.join("fonts");
    let text = fs::read_to_string(ass).unwrap_or_default();
    let faces = font::faces(&own);
    let ours = text
        .lines()
        .filter_map(|l| l.strip_prefix("Style: ")?.split(',').nth(1))
        .any(|name| faces.iter().any(|(_, f)| f.eq_ignore_ascii_case(name)));
    ours.then_some(own)
        .or_else(|| {
            std::env::var_os("LOCALAPPDATA")
                .map(|d| PathBuf::from(d).join("Microsoft/Windows/Fonts"))
        })
        .filter(|d| d.is_dir())
        .map_or_else(String::new, |d| {
            let d = d.to_string_lossy().replace('\\', "/").replace(':', "\\:");
            format!(":fontsdir='{d}'")
        })
}

/// `atempo` factors for `speed`, each within the filter's 0.5 to 2.0.
pub(super) fn atempo(mut speed: f64) -> Vec<f64> {
    let mut out = Vec::new();
    while speed > 2.0 {
        out.push(2.0);
        speed /= 2.0;
    }
    while speed < 0.5 {
        out.push(0.5);
        speed /= 0.5;
    }
    if (speed - 1.0).abs() > 1e-9 {
        out.push(speed);
    }
    out
}
