//! A new file looked at: its length, its scenes, its small picture, what it shows.

use super::*;

pub(super) fn probe(ffprobe: &Path, a: &Asset) -> Option<(Option<f64>, Option<i64>, Option<i64>)> {
    let out = Command::new(ffprobe)
        .args([
            "-v",
            "error",
            "-print_format",
            "json",
            "-show_format",
            "-show_streams",
        ])
        .arg(&a.path)
        .stdin(Stdio::null())
        .output()
        .ok()
        .filter(|o| o.status.success())?;
    let v: Value = serde_json::from_slice(&out.stdout).ok()?;
    let streams = v["streams"].as_array()?;
    let video = streams.iter().find(|s| s["codec_type"] == "video");
    if a.kind != "audio" && video.is_none() {
        return None;
    }
    let duration = v["format"]["duration"]
        .as_str()
        .and_then(|d| d.parse().ok())
        .filter(|_| matches!(a.kind.as_str(), "video" | "gif" | "audio"));
    Some((
        duration,
        video.and_then(|s| s["width"].as_i64()),
        video.and_then(|s| s["height"].as_i64()),
    ))
}

/// Cut times of a video (scene changes), read from a small copy of its picture.
pub(super) fn cuts(ffmpeg: &Path, path: &Path) -> Option<Vec<f64>> {
    let out = Command::new(ffmpeg)
        .args(["-hide_banner", "-nostats", "-i"])
        .arg(path)
        .args([
            "-an",
            "-vf",
            "scale=160:-2,select='gt(scene,0.3)',showinfo",
            "-f",
            "null",
            "-",
        ])
        .stdin(Stdio::null())
        .output()
        .ok()
        .filter(|o| o.status.success())?;
    Some(
        String::from_utf8_lossy(&out.stderr)
            .lines()
            .filter(|l| l.contains("Parsed_showinfo"))
            .filter_map(|l| {
                l.split("pts_time:")
                    .nth(1)?
                    .split_whitespace()
                    .next()?
                    .parse()
                    .ok()
            })
            .collect(),
    )
}

/// Frames in an asset's thumbnail: a video shows its start, middle and end; a picture or a
/// GIF (a short loop ffmpeg cannot seek in) one frame.
pub fn tiles(a: &Asset) -> usize {
    if a.kind == "video" && a.length().unwrap_or(0.0) > 0.0 {
        TILES
    } else {
        1
    }
}

/// A thumbnail: [`tiles`] frames side by side, made small.
pub(super) fn make_thumb(ffmpeg: &Path, a: &Asset, to: &Path) -> bool {
    let mut cmd = Command::new(ffmpeg);
    cmd.args(["-hide_banner", "-loglevel", "error", "-y"]);
    if tiles(a) > 1 {
        let (s, len) = (a.start.unwrap_or(0.0), a.length().unwrap_or(0.0));
        for i in 0..TILES {
            let at = s + len * (2 * i + 1) as f64 / (2 * TILES) as f64;
            cmd.args(["-ss", &format!("{at:.3}"), "-i"]).arg(&a.path);
        }
        let scaled: String = (0..TILES)
            .map(|i| format!("[{i}:v]scale=480:-2[f{i}];"))
            .collect();
        let inputs: String = (0..TILES).map(|i| format!("[f{i}]")).collect();
        cmd.args([
            "-filter_complex",
            &format!("{scaled}{inputs}hstack=inputs={TILES}"),
        ]);
    } else {
        cmd.arg("-i").arg(&a.path).args(["-vf", "scale=480:-2"]);
    }
    cmd.args(["-frames:v", "1", "-q:v", "4"])
        .arg(to)
        .stdin(Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
        && to.exists()
}

/// Makes every new file findable: probe, scenes, thumbnails, picture vectors, captions.
/// What is done stays done when it is stopped.
pub fn process(
    home: &Home,
    config: &Config,
    cat: &mut Catalog,
    with_captions: bool,
    r: &Report,
) -> Res<()> {
    // The catalog as the disk is: files moved or deleted by hand leave it, new ones come in.
    let (gone, n) = tidy(home, cat)?;
    if gone > 0 {
        (r.say)(&format!("{gone} files are gone from the disk; left out"));
    }
    if n > 0 {
        (r.say)(&format!("found {n} new files"));
    }
    let (ffmpeg, ffprobe) = (&config.paths.ffmpeg, &config.paths.ffprobe);

    let todo = cat.pending(assets::PROBED, &["video", "image", "gif", "audio"])?;
    let (of, mut done) = (todo.len(), 0);
    each(
        todo,
        r.stop,
        |a| probe(ffprobe, a),
        |a, got| {
            let _ = match got {
                Some((d, w, h)) => cat.set_probe(a.id, d, w, h),
                None => cat.mark(a.id, assets::BROKEN),
            };
            done += 1;
            (r.step)("probe", done, of);
        },
    );

    let long: Vec<Asset> = cat
        .pending(assets::THUMB, &["video"])?
        .into_iter()
        .filter(|a| a.parent.is_none() && a.duration.is_some_and(|d| d > SPLIT_OVER_S))
        .collect();
    let (of, mut done) = (long.len(), 0);
    each(
        long,
        r.stop,
        |a| cuts(ffmpeg, &a.path),
        |a, got| {
            let _ = match got {
                Some(c) => cat.split(
                    a.id,
                    &assets::scenes(&c, a.duration.unwrap_or(0.0), SCENE_MIN_S, SCENE_MAX_S),
                ),
                None => cat.mark(a.id, assets::BROKEN),
            };
            done += 1;
            (r.step)("scenes", done, of);
        },
    );

    let todo = cat.pending(assets::THUMB, &["video", "image", "gif"])?;
    std::fs::create_dir_all(home.join("library/thumbs")).map_err(|e| e.to_string())?;
    let (of, mut done) = (todo.len(), 0);
    each(
        todo,
        r.stop,
        |a| make_thumb(ffmpeg, a, &thumb(home, a.id)),
        |a, ok| {
            let _ = cat.mark(a.id, if ok { assets::THUMB } else { assets::BROKEN });
            done += 1;
            (r.step)("thumbs", done, of);
        },
    );

    let mut steps = vec![(assets::VECTOR, "vectors")];
    if with_captions {
        steps.push((assets::CAPTION, "captions"));
    }
    for (step, what) in steps {
        if r.stopped() {
            break;
        }
        let jobs: Vec<Value> = cat
            .pending(step, &["video", "image", "gif"])?
            .into_iter()
            .filter(|a| a.state & assets::THUMB != 0)
            .map(|a| {
                serde_json::json!({
                    "id": a.id,
                    "image": thumb(home, a.id),
                    "tiles": tiles(&a),
                })
            })
            .collect();
        if jobs.is_empty() {
            continue;
        }
        let (of, mut done) = (jobs.len(), 0);
        (r.step)(what, 0, of);
        helper(home, what, &jobs, r.stop, |v| {
            let Some(id) = v["id"].as_i64() else { return };
            let _ = if let Some(vec) = v["vec"].as_array() {
                cat.set_vector(id, &floats(vec))
            } else if let Some(c) = v["caption"].as_str() {
                cat.set_caption(id, c)
            } else {
                cat.mark(id, assets::BROKEN)
            };
            done += 1;
            (r.step)(what, done, of);
        })?;
    }
    Ok(())
}

pub(super) fn floats(v: &[Value]) -> Vec<f32> {
    v.iter().map(|x| x.as_f64().unwrap_or(0.0) as f32).collect()
}

/// Runs python/assets.py in the GPU venv; `line` gets each JSON line it prints.
pub(super) fn helper(
    home: &Home,
    what: &str,
    jobs: &impl serde::Serialize,
    stop: &AtomicBool,
    mut line: impl FnMut(Value),
) -> Res<()> {
    let python = home.voice_python();
    if !python.exists() {
        return Err(
            "pictures need the GPU venv: turn on post.voice or post.clean and run `aftercast setup`"
                .into(),
        );
    }
    let helpers = ac_post::write_helpers(home)?;
    // Each run its own input: the editor and the command line may run at once.
    let input = helpers.join(format!("assets-{what}-{}.json", std::process::id()));
    std::fs::write(&input, serde_json::to_string(jobs).unwrap_or_default())
        .map_err(|e| e.to_string())?;
    let mut child = Command::new(&python)
        .arg(helpers.join("assets.py"))
        .arg("--models")
        .arg(home.models_dir().join("hf"))
        .arg("--in")
        .arg(&input)
        .arg(what)
        .env("PYTHONIOENCODING", "utf-8")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("cannot run the GPU venv's Python ({e})"))?;
    // Model loading chatter goes to a log, not over the bar.
    let log = home.logs_dir().join("assets.log");
    let mut err = child.stderr.take().expect("piped");
    let logger = std::thread::spawn(move || {
        if let Ok(mut f) = std::fs::File::create(&log) {
            let _ = std::io::copy(&mut err, &mut f);
        }
    });
    let mut stopped = false;
    for l in BufReader::new(child.stdout.take().expect("piped"))
        .lines()
        .map_while(|l| l.ok())
    {
        if stop.load(Ordering::Relaxed) {
            let _ = child.kill();
            stopped = true;
            break;
        }
        if let Ok(v) = serde_json::from_str(&l) {
            line(v);
        }
    }
    let status = child.wait().map_err(|e| e.to_string())?;
    let _ = logger.join();
    let _ = std::fs::remove_file(&input);
    if !status.success() && !stopped {
        return Err(format!(
            "the asset helper failed; see {}",
            home.logs_dir().join("assets.log").display()
        ));
    }
    Ok(())
}

/// Picture-text vectors of the queries (the model loads once for all of them).
pub fn text_vectors(home: &Home, queries: &[String]) -> Res<Vec<Vec<f32>>> {
    let mut vectors: Vec<Vec<f32>> = vec![Vec::new(); queries.len()];
    helper(home, "text", &queries, &AtomicBool::new(false), |v| {
        if let (Some(i), Some(vec)) = (v["i"].as_u64(), v["vec"].as_array()) {
            vectors[i as usize] = floats(vec);
        }
    })?;
    Ok(vectors)
}
