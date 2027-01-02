//! A checked video made into a file with ffmpeg.

use super::*;

pub(super) fn render(ctx: &mut Ctx, c: &Checked, tl: &Timeline, opts: &Options) -> Result<Outcome> {
    let item = &c.item;
    let dir = out_dir(&ctx.dir, item);
    let made = opts.made.get(ctx.film().unwrap_or_default());
    let slices = made.and_then(|m| m.slices.as_ref());
    let recorded = ctx.master()?;
    if slices.is_none() && (ctx.shown_draft() || (ctx.film().is_some() && recorded.width == 0)) {
        return Err(
            "the video is only made small so far: export this one in the app or with `aftercast render`"
                .into(),
        );
    }
    if slices.is_none() && seq::made_stale(ctx) {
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
    let master = std::path::absolute(master).map_err(|e| e.to_string())?;
    let audio_only = m.width == 0;
    let clip = if audio_only { AUDIO } else { VIDEO };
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
    let timeline = slices.map(|s| s.of.clone()).or_else(|| seq::added(ctx));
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
    if !dir.exists()
        && let Some(was) = dir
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
        let _ = fs::rename(was, &dir);
    }
    let meta_path = dir.join("meta.json");
    if !opts.force
        && dir.join(clip).exists()
        && let Ok(mut meta) = read_json::<Meta>(&meta_path)
        && meta.input_hash == hash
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
    for (code, _, _) in languages::LANGUAGES {
        let _ = fs::remove_file(dir.join(format!("captions.{code}.srt")));
    }

    let total = c.out_len();
    let frame = match item.upright() {
        Some(_) if !audio_only => UPRIGHT,
        _ => (m.width, m.height),
    };
    let mut outputs = vec![clip.to_owned(), UPLOAD.to_owned()];
    let mut warnings = c.warnings.clone();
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
    // format it is wanted in too.
    let whole = if audio_only { 1.0 } else { seq::main_part(ctx) };
    let over = slices.is_none() && timeline.is_some() && !audio_only;
    let first = match over {
        true if seq::pictured(ctx) => 0.5,
        true => 0.95,
        false => 1.0,
    };
    let cuts = edit::load(&ctx.place)?;
    let muted = edit::muted(&cuts);
    // Of a made video the sound is as loud as it is wanted already.
    let loudness = (cuts.loudness).filter(|_| recorded.width > 0 && slices.is_none());
    // Words lie over the timeline's pictures: where those come after, so do they.
    let after = over && seq::pictured(ctx);
    let burn = match after {
        true => burning(
            ctx,
            &dir,
            keys_mode == KeysOverlay::Burn && ass.is_some(),
            captions_mode,
        ),
        false => Vec::new(),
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
            if after { KeysOverlay::None } else { keys_mode },
            if after { Captions::None } else { captions_mode },
            ass.is_some(),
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
        let missing = ctx.part(first * whole, whole, |ctx| {
            seq::over(ctx, &dir.join(clip), &plan, frame, m.fps, &burn, &found)
        })?;
        if !missing.is_empty() {
            warnings.push(format!("left out, not found: {}", missing.join(", ")));
        }
    }

    if let Some(l) = loudness {
        let to = dir.join(format!("loud-{clip}"));
        ctx.begin_task("export", dir.join("render.log"));
        let of = (total, "192k");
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

    let thumb = subs::thumb_time(&tl.words, &c.cuts, total);
    let args: Vec<String> = vec![
        "-ss".into(),
        format!("{thumb:.3}"),
        "-i".into(),
        VIDEO.into(),
        "-frames:v".into(),
        "1".into(),
        "-q:v".into(),
        "2".into(),
        "thumb.jpg".into(),
    ];
    if !audio_only {
        ctx.begin_task(&format!("thumb {}", item.id), dir.join("render.log"));
        let result = ffmpeg(ctx, &dir, &args, 0.0, &mut commands);
        ctx.end();
        result?;
        outputs.push("thumb.jpg".into());
        ctx.part(whole, 1.0, |ctx| seq::also_as(ctx, &dir.join(clip), total))?;
    }

    let probe = tool::probe(ctx, &dir.join(clip))?;
    let duration_s = probe["format"]["duration"]
        .as_str()
        .and_then(|d| d.parse::<f64>().ok())
        .ok_or("ffprobe gave no duration for the rendered clip")?;
    if (duration_s - total).abs() > 1.5 / tl.fps.max(1.0) {
        warnings.push(format!("rendered {duration_s:.3} s, expected {total:.3} s"));
    }
    write_json(
        &meta_path,
        &Meta {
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
    keys: KeysOverlay,
    captions: Captions,
    has_ass: bool,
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
    let audio_only = m.width == 0;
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
        graph.push(format!("[{a}:a]{}[a{i}]", chain.join(",")));
    }
    if audio_only {
        let inputs: String = (0..n).map(|i| format!("[a{i}]")).collect();
        graph.push(format!("{inputs}concat=n={n}:v=0:a=1[ca]"));
        args.extend(
            [
                "-filter_complex",
                &graph.join(";"),
                "-map",
                "[ca]",
                "-c:a",
                "aac",
                "-b:a",
                "192k",
                "-movflags",
                "+faststart",
                AUDIO,
            ]
            .map(String::from),
        );
        return ffmpeg(ctx, dir, &args, total, commands);
    }
    let inputs: String = (0..n).map(|i| format!("[v{i}][a{i}]")).collect();
    graph.push(format!("{inputs}concat=n={n}:v=1:a=1[cv][ca]"));
    let mut burn = burning(ctx, dir, keys == KeysOverlay::Burn && has_ass, captions);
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
    args.extend(video_codec(ctx));
    args.extend(
        [
            "-c:a",
            "aac",
            "-b:a",
            "192k",
            "-movflags",
            "+faststart",
            VIDEO,
        ]
        .map(String::from),
    );
    ffmpeg(ctx, dir, &args, total, commands)
}

/// How a picture is encoded (`render.encoder`, `render.cq`).
pub(crate) fn video_codec(ctx: &Ctx) -> Vec<String> {
    let cq = ctx.config.render.cq.to_string();
    let args: &[&str] = match ctx.config.render.encoder {
        Encoder::H264Nvenc => &[
            "-c:v",
            "h264_nvenc",
            "-preset",
            "p5",
            "-rc",
            "vbr",
            "-cq",
            &cq,
            "-b:v",
            "0",
        ],
        Encoder::Libx264 => &["-c:v", "libx264", "-preset", "medium", "-crf", "20"],
    };
    args.iter()
        .chain(&["-pix_fmt", "yuv420p"])
        .map(|a| (*a).to_owned())
        .collect()
}

/// The filters that draw the keys and the captions of a video into its picture.
fn burning(ctx: &Ctx, dir: &Path, keys: bool, captions: Captions) -> Vec<String> {
    let has = |name: &str| dir.join(name).exists();
    let captions = captions == Captions::Burn && has("captions.ass");
    let all = [("keys.ass", keys), ("captions.ass", captions)];
    let all = all.iter().filter(|x| x.1).map(|(name, _)| {
        let file = dir.join(name);
        let path = file
            .to_string_lossy()
            .replace('\\', "/")
            .replace(':', "\\:");
        format!("ass='{path}'{}", fontsdir(ctx.home.root(), &file))
    });
    all.collect()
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
