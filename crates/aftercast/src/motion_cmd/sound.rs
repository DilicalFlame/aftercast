//! The sound of a motion: the voice and its lines, effects, loudness.

use super::*;

/// The voice of a project, as the animation hears it: the edited file (rendered first when
/// it is behind the edits), cut to the stretch asked for, and every line and word moved
/// from the recording's clock to the edited file's. Writes voice.m4a and voice.js.
pub(super) fn voice(
    home: &Home,
    config_path: &Path,
    project: &str,
    dir: &Path,
    from: Option<f64>,
    to: Option<f64>,
) -> Res<(usize, f64)> {
    let config = Config::load(config_path).map_err(|e| e.to_string())?;
    let pdir = crate::session_dir(home, &config, Some(project)).map_err(|e| e.to_string())?;
    let mut ctx = Ctx::open(home.clone(), config, &pdir)?;
    let words: Words = serde_json::from_str(
        &std::fs::read_to_string(ctx.derived("words.json"))
            .map_err(|_| format!("{project} has no transcript yet: run aftercast post first"))?,
    )
    .map_err(|e| e.to_string())?;
    let alone = edit::alone(&ctx)?;
    let voice = edit::voice(&mut ctx)?;
    drop(alone);
    let plan = edit::plan_for(&mut ctx)?;
    let total = edit::length(&plan);
    let (a, b) = (from.unwrap_or(0.0).max(0.0), to.unwrap_or(total).min(total));
    if b <= a {
        return Err(format!(
            "{a:.1}..{b:.1} is no stretch of the {total:.1} s voice"
        ));
    }
    let lines = timed_lines(&words, &plan, a, b);
    let ffmpeg = &ctx.config.paths.ffmpeg;
    let ok = Command::new(ffmpeg)
        .args([
            "-v",
            "error",
            "-y",
            "-ss",
            &format!("{a:.3}"),
            "-to",
            &format!("{b:.3}"),
            "-i",
        ])
        .arg(voice)
        .args(["-vn", "-c:a", "aac", "-b:a", "256k"])
        .arg(dir.join("voice.m4a"))
        .status()
        .map_err(|e| e.to_string())?;
    if !ok.success() {
        return Err("the voice could not be cut out of the edited file".into());
    }
    let n = lines.len();
    let js = json!({ "src": "voice.m4a", "length": b - a, "project": project, "from": a, "lines": lines });
    std::fs::write(
        dir.join("voice.js"),
        format!(
            "// The voice: the edited project, its lines and words in seconds of voice.m4a.\n// Written by `aftercast motion new --project`; write it again rather than by hand.\nwindow.VOICE = {};\n",
            serde_json::to_string_pretty(&js).unwrap_or_default()
        ),
    )
    .map_err(|e| e.to_string())?;
    Ok((n, b - a))
}

/// A second of the recording on the edited file's clock; none when it was cut.
pub(super) fn edited_at(plan: &[edit::Seg], t: f64) -> Option<f64> {
    let mut at = 0.0;
    for s in plan {
        if t >= s.start && t <= s.end {
            return Some(at + (t - s.start) / s.speed);
        }
        at += (s.end - s.start) / s.speed;
    }
    None
}

/// The transcript's lines within [a, b] of the edited file, counted from a.
pub(super) fn timed_lines(words: &Words, plan: &[edit::Seg], a: f64, b: f64) -> Vec<Value> {
    words
        .segments
        .iter()
        .filter_map(|seg| {
            let ws: Vec<Value> = seg
                .words
                .iter()
                .filter_map(|w| {
                    let (s, e) = (edited_at(plan, w.start)?, edited_at(plan, w.end)?);
                    (s >= a && e <= b)
                        .then(|| json!({ "w": w.w.trim(), "s": round(s - a), "e": round(e - a) }))
                })
                .collect();
            let (s, e) = (ws.first()?["s"].as_f64()?, ws.last()?["e"].as_f64()?);
            let text = ws
                .iter()
                .filter_map(|w| w["w"].as_str())
                .collect::<Vec<_>>()
                .join(" ");
            let mut line = json!({ "text": text, "s": s, "e": e, "words": ws });
            if let Some(em) = &seg.emotion {
                line["emotion"] = json!(em);
            }
            Some(line)
        })
        .collect()
}

pub(super) fn round(t: f64) -> f64 {
    (t * 1000.0).round() / 1000.0
}

/// What goes under a render: the sounds asked for, or the voice and the mixed sound when
/// they are there. Two or more are mixed into one file first.
pub(super) fn sound_for(
    config: &Config,
    page: &Path,
    asked: Vec<PathBuf>,
) -> Result<Option<PathBuf>> {
    let dir = page_dir(page);
    let list: Vec<PathBuf> = if asked.is_empty() {
        [dir.join("voice.m4a"), dir.join("out/sound.wav")]
            .into_iter()
            .filter(|p| p.exists())
            .collect()
    } else {
        asked
            .into_iter()
            .map(|p| std::path::absolute(p).unwrap_or_default())
            .collect()
    };
    match list.len() {
        0 => Ok(None),
        1 => Ok(Some(list.into_iter().next().expect("one"))),
        n => {
            let to = dir.join("out/.under.wav");
            std::fs::create_dir_all(dir.join("out"))?;
            let mut cmd = Command::new(&config.paths.ffmpeg);
            cmd.args(["-v", "error", "-y"]);
            for p in &list {
                cmd.arg("-i").arg(p);
            }
            let ok = cmd
                .args([
                    "-filter_complex",
                    &format!("amix=inputs={n}:normalize=0:duration=longest"),
                ])
                .arg(&to)
                .status()?;
            if !ok.success() {
                return Err(usage("the sounds could not be mixed"));
            }
            Ok(Some(to))
        }
    }
}

/// Finds each cue's sound (an asset `a12`, a file, or words to look for among the library's
/// sounds), then mixes them on the page's beats into out/sound.wav; the credits the sounds
/// ask for go to out/sound credits.txt.
pub(super) fn mix(home: &Home, config: &Config, page: &Path, quant: f64, gain: f64) -> Result<()> {
    let dir = page_dir(page);
    let file = dir.join("cues.json");
    let cues: Vec<Value> = serde_json::from_str(&std::fs::read_to_string(&file).map_err(|e| {
        usage(format!(
            "{}: {e} (write the cues there first)",
            file.display()
        ))
    })?)
    .map_err(|e| usage(format!("{}: {e}", file.display())))?;
    let info = render(home, config, page, false, json!({ "mode": "info" }))?;
    let events: serde_json::Map<String, Value> = info["events"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|e| Some((e["name"].as_str()?.to_owned(), e["t"].clone())))
        .collect();
    let cat = assets_cmd::open(home).map_err(usage)?;
    let (mut beds, mut hits, mut credits) = (Vec::new(), Vec::new(), Vec::new());
    for mut c in cues {
        let what = c["sound"]
            .as_str()
            .ok_or_else(|| usage(format!("a cue without a sound: {c}")))?
            .to_owned();
        let (path, name, credit) = find_sound(&cat, &dir, &what).map_err(usage)?;
        if let Some(cr) = credit.filter(|c| !credits.contains(c)) {
            credits.push(cr);
        }
        c["path"] = json!(path);
        c["name"] = json!(name);
        if c["type"] == "bed" {
            beds.push(c)
        } else {
            hits.push(c)
        }
    }
    std::fs::create_dir_all(dir.join("out"))?;
    let out = dir.join("out").join("sound.wav");
    let job = json!({
        "out": out, "ffmpeg": config.paths.ffmpeg, "len": info["total"], "gain": gain, "quant": quant,
        "events": events, "cues": hits, "beds": beds,
    });
    let helpers = ac_post::write_helpers(home).map_err(usage)?;
    let input = helpers.join(format!("motion-mix-{}.json", std::process::id()));
    std::fs::write(&input, job.to_string())?;
    let status = Command::new(home.voice_python())
        .arg(helpers.join("motion.py"))
        .args(["mix", "--in"])
        .arg(&input)
        .env("PYTHONIOENCODING", "utf-8")
        .status()
        .map_err(|e| usage(format!("cannot run the GPU venv's Python ({e})")))?;
    let _ = std::fs::remove_file(&input);
    if !status.success() {
        return Err(usage("the mix failed"));
    }
    if !credits.is_empty() {
        std::fs::write(dir.join("out/sound credits.txt"), credits.join("\n") + "\n")?;
        println!(
            "{} sounds ask for credit: out/sound credits.txt",
            credits.len()
        );
    }
    println!("{}", out.display());
    Ok(())
}

/// A sound by asset id, file, or words: (path, a name to print, the credit it asks for).
pub(super) fn find_sound(
    cat: &ac_library::assets::Catalog,
    dir: &Path,
    what: &str,
) -> Res<(PathBuf, String, Option<String>)> {
    let credit = |a: &ac_library::assets::Asset| {
        a.credit
            .clone()
            .filter(|_| !a.license.as_deref().is_some_and(ac_library::assets::free))
    };
    if let Some(id) = what.strip_prefix('a').and_then(|n| n.parse::<i64>().ok()) {
        let a = cat.get(id)?.ok_or_else(|| format!("no asset {what}"))?;
        return Ok((
            a.path.clone(),
            format!("{what} {}", a.title.clone().unwrap_or_default()),
            credit(&a),
        ));
    }
    let file = dir.join(what);
    if file.is_file() {
        return Ok((file, what.to_owned(), None));
    }
    let filter = ac_library::assets::Filter {
        kinds: vec!["audio".into()],
        ..Default::default()
    };
    let (a, _) = cat
        .find_words(what, &filter, 1)?
        .into_iter()
        .next()
        .ok_or_else(|| format!("no sound in the library for \"{what}\": name an asset (a12), a file, or other words"))?;
    Ok((
        a.path.clone(),
        format!(
            "a{} {} (for \"{what}\")",
            a.id,
            a.title.clone().unwrap_or_default()
        ),
        credit(&a),
    ))
}

/// Integrated loudness, true peak and silences, from ffmpeg's ebur128 and silencedetect.
pub(super) fn loudness(config: &Config, file: &Path) -> Result<()> {
    let out = Command::new(&config.paths.ffmpeg)
        .args(["-hide_banner", "-nostats", "-i"])
        .arg(file)
        .args([
            "-vn",
            "-af",
            "silencedetect=n=-45dB:d=0.4,ebur128=peak=true",
            "-f",
            "null",
            "-",
        ])
        .output()?;
    let text = String::from_utf8_lossy(&out.stderr);
    let summary = text.rsplit("Summary:").next().unwrap_or_default();
    let num = |key: &str| {
        summary
            .lines()
            .find(|l| l.trim_start().starts_with(key))
            .and_then(|l| {
                l.split(':')
                    .nth(1)?
                    .split_whitespace()
                    .next()?
                    .parse::<f64>()
                    .ok()
            })
    };
    let (lufs, peak) = (num("I:"), num("Peak:"));
    let silences: Vec<String> = text
        .lines()
        .filter_map(|l| {
            l.split("silence_start: ")
                .nth(1)?
                .split_whitespace()
                .next()
                .map(str::to_owned)
        })
        .collect();
    match lufs {
        Some(l) => println!(
            "loudness {l:.1} LUFS (online video: about -14; a sound stem under music: about -20)"
        ),
        None => println!("loudness: silent"),
    }
    if let Some(p) = peak {
        println!(
            "true peak {p:.1} dBFS{}",
            if p > -1.0 {
                "  (over -1: it may clip once encoded)"
            } else {
                ""
            }
        );
    }
    if !silences.is_empty() {
        println!(
            "{} silences (0.4 s or more), from: {}",
            silences.len(),
            silences.join(" s, ") + " s"
        );
    }
    Ok(())
}
