//! The storyboard filled: a picture and a sound found for each scene.

use super::*;

pub struct Fill {
    /// Find every scene again, not only the ones without a picture.
    pub again: bool,
    pub online: bool,
    /// Also look for videos online (bigger, slower to come).
    pub videos: bool,
}

/// Where each scene starts and ends, in seconds of the recording.
pub(super) fn spans(board: &Board, chunks: &Chunks, duration: f64) -> Vec<(f64, f64)> {
    let start = |i: usize, s: &Scene| {
        if i == 0 {
            return 0.0;
        }
        chunks
            .chunks
            .get(s.line.saturating_sub(1))
            .map_or(duration, |c| c.start)
    };
    let starts: Vec<f64> = board
        .scenes
        .iter()
        .enumerate()
        .map(|(i, s)| start(i, s))
        .collect();
    (0..starts.len())
        .map(|i| {
            let next = starts.get(i + 1).copied().unwrap_or(duration);
            let until = board.scenes[i]
                .until
                .and_then(|l| chunks.chunks.get(l.saturating_sub(1)))
                .map_or(next, |c| c.end.min(next));
            (starts[i], until.max(starts[i]))
        })
        .collect()
}

pub(super) fn read_chunks(ctx: &Ctx) -> std::result::Result<Chunks, String> {
    let p = ctx.derived("chunks.json");
    let t = std::fs::read_to_string(&p)
        .map_err(|e| format!("{}: {e} (prepare the project first)", p.display()))?;
    serde_json::from_str(&t).map_err(|e| format!("{}: {e}", p.display()))
}

/// The newest render of an animation.
pub(super) fn made(dir: &Path, name: &str) -> Option<String> {
    let out = dir.join("ai/motion").join(name).join("out");
    let newest = std::fs::read_dir(&out)
        .ok()?
        .flatten()
        .filter(|e| {
            e.path()
                .extension()
                .is_some_and(|x| x == "mp4" || x == "mov" || x == "webm")
        })
        .max_by_key(|e| e.metadata().and_then(|m| m.modified()).ok())?;
    Some(format!(
        "ai/motion/{name}/out/{}",
        newest.file_name().to_string_lossy()
    ))
}

pub(super) fn pictures(branches: Vec<String>) -> Filter {
    Filter {
        kinds: vec!["video".into(), "image".into(), "gif".into()],
        branches,
        ..Filter::default()
    }
}

pub(super) fn sounds(branches: Vec<String>, max_s: Option<f64>, min_s: Option<f64>) -> Filter {
    Filter {
        kinds: vec!["audio".into()],
        branches,
        max_s,
        min_s,
        ..Filter::default()
    }
}

/// The best picture for `v` not used yet, scoring at least `min`.
pub(super) fn best(
    cat: &Catalog,
    v: &[f32],
    filter: &Filter,
    used: &HashSet<i64>,
    min: f32,
) -> std::result::Result<Option<(Asset, f32)>, String> {
    if v.is_empty() {
        return Ok(None);
    }
    Ok(cat
        .find(v, filter, 24)?
        .into_iter()
        .find(|(a, s)| *s >= min && !used.contains(&a.id)))
}

pub(super) fn best_sound(
    cat: &Catalog,
    q: &str,
    filter: &Filter,
) -> std::result::Result<Option<Asset>, String> {
    Ok(cat
        .find_words(q, filter, 1)?
        .into_iter()
        .next()
        .map(|(a, _)| a))
}

/// The sound kit's file for words that ask for one of its sounds; the kit is made once.
pub(super) fn kit(home: &Home, q: &str) -> Option<PathBuf> {
    let words: Vec<String> = q.split_whitespace().map(str::to_lowercase).collect();
    let name = KIT
        .iter()
        .find(|(w, _)| words.iter().any(|x| x.starts_with(w)))?
        .1;
    let dir = home.join("state/motion/sfx");
    let file = dir.join(format!("{name}.wav"));
    if !file.exists() {
        let helpers = ac_post::write_helpers(home).ok()?;
        Command::new(home.voice_python())
            .arg(helpers.join("motion.py"))
            .arg("synth")
            .arg(&dir)
            .stdout(std::process::Stdio::null())
            .status()
            .ok()?;
    }
    file.exists().then_some(file)
}

/// The project's folder name, as a branch name.
pub(super) fn project_branch(ctx: &Ctx) -> String {
    let name = ctx
        .dir
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    format!("found/{}", fetch::slug(&name))
}

/// Downloads `count` items a query from `source` into its folder; errors (no key, a site
/// down) are told and passed over.
pub(super) fn online(
    home: &Home,
    cat: &Catalog,
    source: Source,
    plan: &[(String, String)],
    count: usize,
    r: &Report,
) {
    if plan.is_empty() {
        return;
    }
    if let Err(e) = assets_cmd::fetch_queries(home, cat, source, plan, count, u64::MAX, r) {
        (r.say)(&format!("{}: {e}", source.name()));
    }
}

/// Makes the storyboard into the timeline; returns a line a scene.
pub fn fill(
    home: &Home,
    config: &Config,
    ctx: &Ctx,
    opts: &Fill,
    r: &Report,
) -> std::result::Result<Vec<String>, String> {
    let dir = &ctx.dir;
    let mut board = load(dir)?;
    if board.scenes.is_empty() {
        return Err(format!("{BOARD} has no scenes: write the storyboard first"));
    }
    board.scenes.sort_by_key(|s| s.line);
    let chunks = read_chunks(ctx)?;
    let duration = edit::duration(ctx)?;
    let spans = spans(&board, &chunks, duration);
    let mut seq = seq::load(dir)?;
    if opts.again {
        seq.clips.retain(|c| c.scene.is_none() && c.id != "music");
        for s in &mut board.scenes {
            s.asset = None;
        }
    }
    let placed: HashSet<u32> = seq
        .clips
        .iter()
        .filter(|c| c.track == "v1")
        .filter_map(|c| c.scene)
        .collect();
    let mut used: HashSet<i64> = seq.clips.iter().filter_map(|c| c.asset).collect();
    let mut cat = assets_cmd::open(home)?;
    let mine = assets_cmd::project_branches(dir);
    let found_branch = project_branch(ctx);
    let mut report = Vec::new();

    // Pictures: the scenes that have none yet.
    let todo: Vec<usize> = (0..board.scenes.len())
        .filter(|&i| !placed.contains(&(i as u32 + 1)))
        .collect();
    let mut chosen: HashMap<usize, (Option<i64>, Option<String>, f32)> = HashMap::new();
    let mut ask = Vec::new();
    for &i in &todo {
        let s = &board.scenes[i];
        if let Some(name) = &s.make {
            match made(dir, name) {
                Some(f) => {
                    chosen.insert(i, (None, Some(f), 1.0));
                }
                None => report.push(format!(
                    "s{}  ai/motion/{name} has no render yet: render it, then fill again",
                    i + 1
                )),
            }
        } else if let Some(a) = s.asset {
            used.insert(a);
            chosen.insert(i, (Some(a), None, 1.0));
        } else {
            ask.push(i);
        }
    }
    let queries: Vec<String> = ask
        .iter()
        .map(|&i| {
            let s = &board.scenes[i];
            if s.find.is_empty() {
                s.look.clone()
            } else {
                s.find.clone()
            }
        })
        .collect();
    (r.step)("finding pictures", 0, ask.len());
    let vectors = if queries.is_empty() {
        Vec::new()
    } else {
        assets_cmd::text_vectors(home, &queries)?
    };
    let mut wanting = Vec::new();
    for (k, &i) in ask.iter().enumerate() {
        let v = &vectors[k];
        let got = match (!mine.is_empty())
            .then(|| best(&cat, v, &pictures(mine.clone()), &used, MIN_SCORE))
            .transpose()?
            .flatten()
        {
            Some(hit) => Some(hit),
            None => best(&cat, v, &pictures(Vec::new()), &used, MIN_SCORE)?,
        };
        match got {
            Some((a, score)) => {
                used.insert(a.id);
                chosen.insert(i, (Some(a.id), None, score));
            }
            None => wanting.push(k),
        }
        (r.step)("finding pictures", k + 1, ask.len());
    }
    if opts.online && !wanting.is_empty() {
        let plan: Vec<(String, String)> = wanting
            .iter()
            .map(|&k| {
                (
                    format!("{found_branch}/{}", fetch::slug(&queries[k])),
                    queries[k].clone(),
                )
            })
            .collect();
        online(home, &cat, Source::OpenverseImages, &plan, 3, r);
        if opts.videos {
            online(home, &cat, Source::WikimediaVideos, &plan, 1, r);
        }
        assets_cmd::process(home, config, &mut cat, false, r)?;
        let mut branches = mine.clone();
        branches.push(found_branch.clone());
        assets_cmd::set_project_branches(dir, &branches)?;
        for (&k, (folder, _)) in wanting.iter().zip(&plan) {
            if let Some((a, score)) = best(
                &cat,
                &vectors[k],
                &pictures(vec![folder.clone()]),
                &used,
                f32::MIN,
            )? {
                used.insert(a.id);
                chosen.insert(ask[k], (Some(a.id), None, score));
            }
        }
    }

    // The timeline's clips for them.
    for &i in &todo {
        let n = i as u32 + 1;
        let s = &mut board.scenes[i];
        let (a, b) = spans[i];
        let Some((asset, file, score)) = chosen.get(&i).cloned() else {
            if s.make.is_none() {
                report.push(format!(
                    "s{n}  {}  nothing found for \"{}\"",
                    edit::clock(a),
                    if s.find.is_empty() { &s.look } else { &s.find }
                ));
            }
            continue;
        };
        let info = asset.and_then(|id| cat.get(id).ok().flatten());
        let mut c = Clip::new(format!("s{n}"), "v1", a, b);
        c.asset = asset;
        c.file = file.clone();
        c.motion = if s.motion == Move::None && info.as_ref().is_some_and(|a| a.kind == "image") {
            if n % 2 == 1 { Move::In } else { Move::Out } // a still picture is never quite still
        } else {
            s.motion
        };
        c.into = s.into.clone();
        c.fit = s.fit.unwrap_or(match &info {
            Some(Asset {
                width: Some(w),
                height: Some(h),
                ..
            }) if h > w => Fit::Contain,
            _ => Fit::Cover,
        });
        c.label = if s.find.is_empty() {
            s.look.clone()
        } else {
            s.find.clone()
        };
        c.scene = Some(n);
        s.asset = asset;
        report.push(format!(
            "s{n}  {}  {}  {:.2}  {}",
            edit::clock(a),
            match &info {
                Some(x) => format!("a{} {} {}", x.id, x.kind, x.branch),
                None => file.unwrap_or_default(),
            },
            score,
            info.as_ref()
                .and_then(|x| x.caption.clone().or(x.title.clone()))
                .unwrap_or_default()
        ));
        seq.clips.push(c);
    }

    // Sounds: each scene's, where its clip is not there yet.
    let have: HashSet<String> = seq.clips.iter().map(|c| c.id.clone()).collect();
    let mut want: Vec<(String, usize, usize)> = Vec::new(); // (id, scene, sound)
    for (i, s) in board.scenes.iter().enumerate() {
        for j in 0..s.sounds.len() {
            let id = format!("s{}-fx{}", i + 1, j + 1);
            if !have.contains(&id) {
                want.push((id, i, j));
            }
        }
    }
    let short = |b: Vec<String>| sounds(b, Some(SOUND_MAX_S * 2.0), None);
    let mut found: HashMap<String, (Option<i64>, Option<String>, f64)> = HashMap::new();
    let mut fetch_for = Vec::new();
    for (n, (id, i, j)) in want.iter().enumerate() {
        (r.step)("finding sounds", n, want.len());
        let q = &board.scenes[*i].sounds[*j].find;
        let hit = match (!mine.is_empty())
            .then(|| best_sound(&cat, q, &short(mine.clone())))
            .transpose()?
            .flatten()
        {
            Some(a) => Some(a),
            None => best_sound(&cat, q, &short(Vec::new()))?,
        };
        if let Some(a) = hit {
            found.insert(
                id.clone(),
                (Some(a.id), None, a.length().unwrap_or(SOUND_MAX_S)),
            );
        } else if let Some(f) = kit(home, q) {
            found.insert(
                id.clone(),
                (None, Some(f.to_string_lossy().into_owned()), SOUND_MAX_S),
            );
        } else {
            fetch_for.push((id.clone(), q.clone()));
        }
    }
    if opts.online && !fetch_for.is_empty() {
        let source = if assets_cmd::key_for(Source::Freesound).is_ok_and(|k| k.is_some()) {
            Source::Freesound
        } else {
            Source::OpenverseAudio
        };
        let plan: Vec<(String, String)> = fetch_for
            .iter()
            .map(|(_, q)| {
                (
                    format!("{found_branch}/sounds/{}", fetch::slug(q)),
                    q.clone(),
                )
            })
            .collect();
        online(home, &cat, source, &plan, 2, r);
        assets_cmd::process(home, config, &mut cat, false, r)?;
        for ((id, _), (folder, _)) in fetch_for.iter().zip(&plan) {
            let f = sounds(vec![folder.clone()], None, None);
            if let Some(a) = best_sound(&cat, &folder.replace(['/', '-'], " "), &f)? {
                found.insert(
                    id.clone(),
                    (Some(a.id), None, a.length().unwrap_or(SOUND_MAX_S)),
                );
            }
        }
    }
    for (id, i, j) in want {
        let snd = &board.scenes[i].sounds[j];
        let Some((asset, file, len)) = found.get(&id).cloned() else {
            report.push(format!("s{}  no sound found for \"{}\"", i + 1, snd.find));
            continue;
        };
        let at = (spans[i].0 + snd.at).max(0.0);
        let mut c = Clip::new(&id, "a2", at, (at + len.min(SOUND_MAX_S)).min(duration));
        c.asset = asset;
        c.file = file.clone();
        c.gain = snd.gain;
        c.label = snd.find.clone();
        c.scene = Some(i as u32 + 1);
        report.push(format!(
            "s{}  sound \"{}\"  {}",
            i + 1,
            snd.find,
            asset.map_or_else(|| "made by the sound kit".to_owned(), |a| format!("a{a}"))
        ));
        seq.clips.push(c);
    }

    // The music bed.
    if let Some(q) = board.music.clone().filter(|q| !q.trim().is_empty())
        && !seq.clips.iter().any(|c| c.id == "music")
    {
        let long = |b: Vec<String>| sounds(b, None, Some(45.0));
        let mut hit = match (!mine.is_empty())
            .then(|| best_sound(&cat, &q, &long(mine.clone())))
            .transpose()?
            .flatten()
        {
            Some(a) => Some(a),
            None => best_sound(&cat, &q, &long(Vec::new()))?,
        };
        if hit.is_none() && opts.online {
            let folder = format!("{found_branch}/music");
            online(
                home,
                &cat,
                Source::OpenverseAudio,
                &[(folder.clone(), q.clone())],
                2,
                r,
            );
            assets_cmd::process(home, config, &mut cat, false, r)?;
            hit = best_sound(
                &cat,
                &folder.replace(['/', '-'], " "),
                &long(vec![folder.clone()]),
            )?;
        }
        match hit {
            Some(a) => {
                let mut c = Clip::new("music", "a3", 0.0, duration);
                c.asset = Some(a.id);
                c.gain = 0.35;
                c.repeat = true;
                c.duck = true;
                c.fade_in = 2.0;
                c.fade_out = 3.0;
                c.label = q.clone();
                report.push(format!(
                    "music \"{q}\"  a{} {}",
                    a.id,
                    a.title.unwrap_or_default()
                ));
                seq.clips.push(c);
            }
            None => report.push(format!("music: nothing found for \"{q}\"")),
        }
    }
    seq::save(dir, &seq)?;
    save(dir, &board)?;
    Ok(report)
}
