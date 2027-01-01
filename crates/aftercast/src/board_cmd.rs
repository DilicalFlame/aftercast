//! `aftercast board`: a storyboard (`ai/storyboard.json`, written by Claude or by hand) made
//! into the timeline (`ai/timeline.json`) without a model: each scene's picture is found in
//! the project's branches of the library, then in the whole library, then online (it is
//! downloaded into `found/<project>`); its sounds the same way, or made by the sound kit;
//! a music bed under it all, ducking under the voice. Then the timeline renders, low
//! resolution to watch or full size to keep.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use ac_core::config::Config;
use ac_core::home::Home;
use ac_library::assets::{self as lib, Asset, Catalog, Filter};
use ac_post::Ctx;
use ac_render::edit::{self, Chunks, Seg};
use ac_render::seq::{self, Clip, Fit, Media, MediaKind, Move};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::assets_cmd::{self, Report};
use crate::cli::BoardAction as A;
use crate::error::{AppError, Result};
use crate::fetch::{self, Source};

pub const BOARD: &str = "ai/storyboard.json";
/// A picture scoring below this against its scene's words is no match (SigLIP's
/// picture-text likeness).
const MIN_SCORE: f32 = 0.06;
/// The longest sound effect laid in, in seconds.
const SOUND_MAX_S: f64 = 6.0;
/// What the sound kit makes (`motion.py synth`), by the words that ask for it.
const KIT: &[(&str, &str)] = &[
    ("whoosh", "whoosh 2"),
    ("swish", "whoosh 1"),
    ("swoosh", "whoosh 2"),
    ("pass", "whoosh 3"),
    ("pop", "pop"),
    ("tick", "tick"),
    ("click", "tick"),
    ("hit", "soft hit"),
    ("thud", "soft hit"),
    ("boom", "soft hit"),
    ("shutter", "shutter"),
    ("camera", "shutter"),
    ("riser", "riser"),
    ("rise", "riser"),
    ("air", "air bed"),
    ("wind", "air bed"),
];

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Board {
    /// The look of the whole, in a few words.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub style: String,
    /// What to look for as the music under it all.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub music: Option<String>,
    #[serde(default)]
    pub scenes: Vec<Scene>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Scene {
    /// The line it starts on (`aftercast edit text` numbers them: C12 is 12).
    pub line: usize,
    /// The line it ends with, when it ends before the next scene (over a video the
    /// recording shows again after it). None: it runs to the next scene.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub until: Option<usize>,
    /// What is seen, for the owner.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub look: String,
    /// The words to find its picture by (English, what is in the picture).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub find: String,
    #[serde(default, rename = "move")]
    pub motion: Move,
    /// The transition into it (see `aftercast board transitions`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub into: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fit: Option<Fit>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sounds: Vec<Sound>,
    /// An animation made for it (`ai/motion/<name>`): its latest render is the picture.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub make: Option<String>,
    /// The asset chosen, by hand or by `fill`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub asset: Option<i64>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Sound {
    pub find: String,
    /// Seconds after the scene starts (less than 0: before it, leading into it).
    #[serde(default)]
    pub at: f64,
    #[serde(default = "sound_gain")]
    pub gain: f64,
}

fn sound_gain() -> f64 {
    0.7
}

fn usage(msg: impl Into<String>) -> AppError {
    AppError::Usage(msg.into())
}

pub fn load(dir: &Path) -> std::result::Result<Board, String> {
    let path = dir.join(BOARD);
    match std::fs::read_to_string(&path) {
        Ok(t) => serde_json::from_str(&t).map_err(|e| format!("{}: {e}", path.display())),
        Err(_) => Ok(Board::default()),
    }
}

fn save(dir: &Path, board: &Board) -> std::result::Result<(), String> {
    let text = serde_json::to_string_pretty(board).map_err(|e| e.to_string())?;
    std::fs::write(dir.join(BOARD), text).map_err(|e| e.to_string())
}

pub fn run(home: &Home, config_path: &Path, session: Option<&str>, action: A) -> Result<u8> {
    let config = Config::load(config_path)?;
    let dir = crate::session_dir(home, &config, session)?;
    match action {
        A::Show => show(&dir)?,
        A::Swap { clip, asset } => {
            let found = assets_cmd::open(home)
                .map_err(usage)?
                .get(asset)
                .map_err(|e| usage(e.to_string()))?;
            let found = found.ok_or_else(|| usage(format!("no asset {asset} in the library")))?;
            let mut s = seq::load(&dir).map_err(usage)?;
            let name = found.caption.or(found.title).unwrap_or_default();
            swap(&mut s, &clip, asset, &name).map_err(usage)?;
            seq::save(&dir, &s).map_err(usage)?;
            println!("{clip} now plays a{asset} {name}");
        }
        A::Transitions => {
            println!("{}", seq::TRANSITIONS.join("  "));
            println!("moves: none in out left right up down");
        }
        A::Fill {
            again,
            offline,
            videos,
        } => {
            let ctx = Ctx::open(home.clone(), Config::load(config_path)?, &dir).map_err(usage)?;
            let opts = Fill {
                again,
                online: !offline,
                videos,
            };
            let lines =
                assets_cmd::with_bars(|r| fill(home, &config, &ctx, &opts, r)).map_err(usage)?;
            for l in lines {
                println!("{l}");
            }
        }
        A::Paste {
            source,
            from,
            to,
            at,
        } => {
            let time = |t: &str| {
                clock(t).ok_or_else(|| usage(format!("{t:?} is not a time: seconds, or 1:02:03")))
            };
            let from = from.as_deref().map(time).transpose()?.unwrap_or(0.0);
            let to = to.as_deref().map(time).transpose()?;
            let at = at
                .as_deref()
                .filter(|a| *a != "end")
                .map(time)
                .transpose()?;
            let ctx = Ctx::open(home.clone(), config, &dir).map_err(usage)?;
            let part = [(from, to.unwrap_or(f64::MAX))];
            let (at, length) = paste(home, config_path, &ctx, &source, &part, at).map_err(usage)?;
            println!("{length:.2} s laid on the timeline at {at:.2} s of the recording");
        }
        A::Tail { seconds } => {
            let mut s = seq::load(&dir).map_err(usage)?;
            s.tail = seconds.clamp(0.0, 3600.0);
            seq::save(&dir, &s).map_err(usage)?;
            println!("the video goes on {:.2} s after the recording", s.tail);
        }
        A::Reverse { id } => {
            let ffmpeg = config.paths.ffmpeg.clone();
            let mut ctx = Ctx::open(home.clone(), config, &dir).map_err(usage)?;
            let plan = crate::favorites::plan(&mut ctx, &dir).map_err(usage)?;
            reverse(home, &dir, &ffmpeg, &plan, &id).map_err(usage)?;
            println!("turned {id}");
        }
        A::Render { draft } => {
            let mut ctx = Ctx::open(home.clone(), config, &dir).map_err(usage)?;
            let (out, missing) = render(home, &mut ctx, draft).map_err(usage)?;
            for m in missing {
                println!("not found, left out: {m}");
            }
            println!("{}", out.display());
        }
    }
    Ok(ac_core::exit::OK)
}

/// Clip `id` plays the asset from its start, in place of what it played.
fn swap(
    s: &mut seq::Sequence,
    id: &str,
    asset: i64,
    name: &str,
) -> std::result::Result<(), String> {
    let c = s.clips.iter_mut().find(|c| c.id == id);
    let c = c.ok_or_else(|| format!("no clip {id} on the timeline"))?;
    (c.asset, c.file, c.from) = (Some(asset), None, 0.0);
    (c.unreversed, c.style) = (None, None);
    c.text.clear();
    c.label = name.chars().take(80).collect();
    Ok(())
}

/// The timeline in a line a clip: what Claude reads to check a fill.
fn show(dir: &Path) -> Result<()> {
    let s = seq::load(dir).map_err(usage)?;
    if s.clips.is_empty() {
        println!("the timeline is empty");
    }
    let mut clips: Vec<&Clip> = s.clips.iter().collect();
    clips.sort_by(|a, b| a.track.cmp(&b.track).then(a.start.total_cmp(&b.start)));
    for c in clips {
        let what = c
            .asset
            .map(|a| format!("a{a}"))
            .or(c.file.clone())
            .unwrap_or_default();
        println!(
            "{:<8} {:<3} {} to {}  {what}  {}{}",
            c.id,
            c.track,
            edit::clock(c.start),
            edit::clock(c.end),
            c.label,
            c.into
                .as_deref()
                .map(|i| format!("  into {i}"))
                .unwrap_or_default()
        );
    }
    Ok(())
}

pub struct Fill {
    /// Find every scene again, not only the ones without a picture.
    pub again: bool,
    pub online: bool,
    /// Also look for videos online (bigger, slower to come).
    pub videos: bool,
}

/// Where each scene starts and ends, in seconds of the recording.
fn spans(board: &Board, chunks: &Chunks, duration: f64) -> Vec<(f64, f64)> {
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

fn read_chunks(ctx: &Ctx) -> std::result::Result<Chunks, String> {
    let p = ctx.derived("chunks.json");
    let t = std::fs::read_to_string(&p)
        .map_err(|e| format!("{}: {e} (prepare the project first)", p.display()))?;
    serde_json::from_str(&t).map_err(|e| format!("{}: {e}", p.display()))
}

/// The newest render of an animation.
fn made(dir: &Path, name: &str) -> Option<String> {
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

fn pictures(branches: Vec<String>) -> Filter {
    Filter {
        kinds: vec!["video".into(), "image".into(), "gif".into()],
        branches,
        ..Filter::default()
    }
}

fn sounds(branches: Vec<String>, max_s: Option<f64>, min_s: Option<f64>) -> Filter {
    Filter {
        kinds: vec!["audio".into()],
        branches,
        max_s,
        min_s,
        ..Filter::default()
    }
}

/// The best picture for `v` not used yet, scoring at least `min`.
fn best(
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

fn best_sound(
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
fn kit(home: &Home, q: &str) -> Option<PathBuf> {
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
fn project_branch(ctx: &Ctx) -> String {
    let name = ctx
        .dir
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    format!("found/{}", fetch::slug(&name))
}

/// Downloads `count` items a query from `source` into its folder; errors (no key, a site
/// down) are told and passed over.
fn online(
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

/// Seconds, or 1:02:03.
pub fn clock(text: &str) -> Option<f64> {
    text.split(':').try_fold(0.0, |s, part| {
        part.trim().parse::<f64>().ok().map(|x| s * 60.0 + x)
    })
}

/// A part of another file, or of another project's recording, copied into this project's
/// `elements/` and laid on its timeline at `at` (seconds of the recording; none: the end).
/// The video goes on for as much of it as passes the end. Returns where it is, and its
/// length.
pub fn paste(
    home: &Home,
    config_path: &Path,
    ctx: &Ctx,
    source: &str,
    ranges: &[(f64, f64)],
    at: Option<f64>,
) -> std::result::Result<(f64, f64), String> {
    // What has the picture, and what has the sound: one file, or a project's two.
    let file = Path::new(source);
    let (picture, sound) = if file.is_file() {
        let p = std::path::absolute(file).map_err(|e| e.to_string())?;
        (p.clone(), p)
    } else {
        let dir = crate::session_dir(home, &ctx.config, Some(source)).map_err(|e| e.to_string())?;
        let other = Ctx::open(
            home.clone(),
            Config::load(config_path).map_err(|e| e.to_string())?,
            &dir,
        )?;
        let shown = other.shown()?;
        let picture = if shown.width > 0 {
            other.shown_video()?
        } else {
            other.master_video()?
        };
        (picture, other.master_video()?)
    };
    let ffprobe = ctx.config.paths.ffmpeg.with_file_name("ffprobe");
    let probe = |path: &Path, select: &str, entry: &str| {
        Command::new(&ffprobe)
            .args(["-v", "error", "-select_streams", select])
            .args(["-show_entries", entry, "-of", "csv=p=0"])
            .arg(path)
            .output()
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned())
            .map_err(|e| format!("ffprobe: {e}"))
    };
    // Cover art is a video stream too.
    let seen = probe(&picture, "V:0", "stream=codec_type")?.starts_with("video");
    let heard = probe(&sound, "a:0", "stream=codec_type")?.starts_with("audio");
    let whole: f64 = probe(&sound, "a:0", "format=duration")?
        .lines()
        .last()
        .and_then(|d| d.parse().ok())
        .or_else(|| probe(&picture, "V:0", "format=duration").ok()?.parse().ok())
        .ok_or_else(|| format!("{source}: no length"))?;
    let ranges: Vec<(f64, f64)> = ranges
        .iter()
        .map(|&(a, b)| (a.max(0.0), b.min(whole)))
        .filter(|(a, b)| b - a >= 0.05)
        .collect();
    let length: f64 = ranges.iter().map(|(a, b)| b - a).sum();
    if ranges.is_empty() {
        return Err(format!("nothing there: {source} is {whole:.1} s long"));
    }
    let id: String = Sha256::digest(format!("{}|{ranges:?}", sound.display()))
        .iter()
        .take(6)
        .map(|b| format!("{b:02x}"))
        .collect();
    let kind = if seen { "mp4" } else { "m4a" };
    let name = format!("elements/paste-{id}.{kind}");
    let out = ctx.dir.join(&name);
    fs::create_dir_all(ctx.dir.join("elements")).map_err(|e| e.to_string())?;
    let ffmpeg = |cmd: &mut Command| -> std::result::Result<(), String> {
        let done = cmd.output().map_err(|e| format!("ffmpeg: {e}"))?;
        if done.status.success() {
            Ok(())
        } else {
            Err(String::from_utf8_lossy(&done.stderr).trim().to_owned())
        }
    };
    let ff = || {
        let mut cmd = Command::new(&ctx.config.paths.ffmpeg);
        cmd.args(["-v", "error", "-y"]);
        cmd
    };
    // One range: cut straight. Several (cuts lie between them): each, then joined.
    let parts = out.with_extension("parts");
    fs::create_dir_all(&parts).map_err(|e| e.to_string())?;
    let made = (|| {
        let mut list = String::new();
        for (n, (a, b)) in ranges.iter().enumerate() {
            let piece = if ranges.len() == 1 {
                out.clone()
            } else {
                let ext = if seen { "mp4" } else { "wav" };
                list.push_str(&format!("file '{n}.{ext}'\n"));
                parts.join(format!("{n}.{ext}"))
            };
            let (ss, t) = (format!("{a:.3}"), format!("{:.3}", b - a));
            let mut cmd = ff();
            let input = |cmd: &mut Command, path: &Path| {
                cmd.args(["-ss", &ss, "-t", &t]).arg("-i").arg(path);
            };
            if seen {
                input(&mut cmd, &picture);
                if heard && sound != picture {
                    input(&mut cmd, &sound);
                    cmd.args(["-map", "0:V:0", "-map", "1:a:0"]);
                } else {
                    cmd.args(["-map", "0:V:0", "-map", "0:a:0?"]);
                }
                cmd.args(["-c:v", "libx264", "-crf", "18", "-pix_fmt", "yuv420p"]);
                cmd.args(["-c:a", "aac", "-b:a", "192k"]);
            } else {
                input(&mut cmd, &sound);
                cmd.arg("-vn");
                if ranges.len() == 1 {
                    cmd.args(["-c:a", "aac", "-b:a", "192k"]);
                }
            }
            ffmpeg(cmd.arg(&piece))?;
        }
        if ranges.len() == 1 {
            return Ok(());
        }
        let order = parts.join("list.txt");
        fs::write(&order, list).map_err(|e| e.to_string())?;
        let mut cmd = ff();
        cmd.args(["-f", "concat", "-safe", "0", "-i"]).arg(&order);
        if seen {
            cmd.args(["-c", "copy"]);
        } else {
            cmd.args(["-c:a", "aac", "-b:a", "192k"]);
        }
        ffmpeg(cmd.arg(&out))
    })();
    let _ = fs::remove_dir_all(&parts);
    made?;

    let mut s = seq::load(&ctx.dir)?;
    let recorded = ctx.master()?.duration_s;
    let at = at.unwrap_or(recorded + s.tail).max(0.0);
    let end = at + length;
    if end > recorded + s.tail {
        s.tail = ((end - recorded) * 100.0).ceil() / 100.0;
    }
    let label = file
        .file_stem()
        .map_or(source, |n| n.to_str().unwrap_or(source));
    let mut lay = |track: &str, extra: serde_json::Value| -> std::result::Result<(), String> {
        let mut clip = serde_json::json!({
            "id": format!("p{id}{}", s.clips.len()),
            "track": track, "start": at, "end": end, "file": name,
            "label": label.chars().take(80).collect::<String>(),
        });
        if let (Some(c), Some(e)) = (clip.as_object_mut(), extra.as_object()) {
            c.extend(e.clone());
        }
        s.clips
            .push(serde_json::from_value(clip).map_err(|e| e.to_string())?);
        Ok(())
    };
    if seen {
        // Past the end it is the scene; over the recording it lies on top.
        let track = if at >= recorded - 0.01 { "v1" } else { "v2" };
        lay(track, serde_json::json!({ "fit": "contain" }))?;
    }
    if heard {
        // Past the end, another recording's sound carries the voice on.
        let voice = at >= recorded - 0.01 && !file.is_file();
        lay(
            if voice { seq::VOICEOVER } else { "a4" },
            serde_json::json!({}),
        )?;
        // A track of its own, at full level: the others may be turned down.
        if !voice && !s.tracks.iter().any(|t| t.id == "a4") {
            s.tracks.push(
                serde_json::from_value(
                    serde_json::json!({ "id": "a4", "kind": "audio", "name": "Pasted" }),
                )
                .map_err(|e| e.to_string())?,
            );
        }
    }
    seq::save(&ctx.dir, &s)?;
    Ok((at, length))
}

/// The clips past the recording's end that have sound, and the files they play.
fn said(home: &Home, dir: &Path, recorded: f64) -> Result<Vec<(edit::Said, PathBuf)>, String> {
    let s = seq::load(dir)?;
    let media = media(home, dir, &s);
    Ok(s.clips
        .iter()
        .filter(|c| c.start >= recorded - 0.05)
        .filter_map(|c| {
            let m = media.get(&c.id)?;
            matches!(m.kind, MediaKind::Video | MediaKind::Audio).then(|| {
                let said = edit::Said {
                    id: c.id.clone(),
                    voice: c.track == seq::VOICEOVER,
                    start: c.start,
                    end: c.end,
                    from: m.from + c.from,
                };
                (said, m.path.clone())
            })
        })
        .collect())
}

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
        edit::hear_file(ctx, &files[n], c.from, [c.start, c.end], Some(&c.id))?;
    }
    Ok((0, moved || !due.is_empty()))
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

/// What each clip of the timeline plays: its asset's file, or its own file.
pub fn media(home: &Home, dir: &Path, seq: &seq::Sequence) -> HashMap<String, Media> {
    media_in(assets_cmd::open(home).ok().as_ref(), dir, seq)
}

/// [`media`] from a catalog that is open already.
pub fn media_in(
    cat: Option<&ac_library::assets::Catalog>,
    dir: &Path,
    seq: &seq::Sequence,
) -> HashMap<String, Media> {
    let mut out = HashMap::new();
    for c in &seq.clips {
        let m = if let Some(id) = c.asset {
            cat.and_then(|cat| cat.get(id).ok().flatten())
                .map(|a| Media {
                    kind: kind(&a.kind),
                    from: a.start.unwrap_or(0.0),
                    path: a.path,
                })
        } else if let Some(f) = &c.file {
            let p = Path::new(f);
            let p = if p.is_absolute() {
                p.to_path_buf()
            } else {
                dir.join(p)
            };
            lib::kind_of(&p).filter(|_| p.is_file()).map(|k| Media {
                kind: kind(k),
                from: 0.0,
                path: p,
            })
        } else {
            None
        };
        if let Some(m) = m {
            out.insert(c.id.clone(), m);
        }
    }
    out
}

fn kind(k: &str) -> MediaKind {
    match k {
        "image" => MediaKind::Image,
        "gif" => MediaKind::Gif,
        "audio" => MediaKind::Audio,
        _ => MediaKind::Video,
    }
}

/// Turns a video or sound clip backwards in place: what it plays is made again, reversed,
/// into the project's `elements/`, and a second call puts back what it played before.
pub fn reverse(
    home: &Home,
    dir: &Path,
    ffmpeg: &Path,
    plan: &[Seg],
    id: &str,
) -> std::result::Result<(), String> {
    let mut s = seq::load(dir)?;
    let found = media(home, dir, &s).remove(id);
    let clip = s
        .clips
        .iter_mut()
        .find(|c| c.id == id)
        .ok_or_else(|| format!("no clip {id}"))?;
    if let Some(was) = clip.unreversed.take() {
        clip.asset = was["asset"].as_i64();
        clip.file = was["file"].as_str().map(str::to_owned);
        clip.from = was["from"].as_f64().unwrap_or(0.0);
    } else {
        let m = found.ok_or("the clip's file is not found")?;
        let sound = m.kind == MediaKind::Audio;
        if !sound && m.kind != MediaKind::Video {
            return Err("only a video or a sound plays backwards".into());
        }
        let length = crate::favorites::played_at(plan, clip.end)
            - crate::favorites::played_at(plan, clip.start);
        let from = m.from + clip.from;
        let of = format!("{}|{from:.3}|{length:.3}", m.path.display());
        let name: String = Sha256::digest(of)
            .iter()
            .take(8)
            .map(|b| format!("{b:02x}"))
            .collect();
        let file = format!("elements/rev-{name}.{}", if sound { "m4a" } else { "mp4" });
        fs::create_dir_all(dir.join("elements")).map_err(|e| e.to_string())?;
        let out = dir.join(&file);
        if !out.is_file() {
            backwards(ffmpeg, &m.path, (from, length), sound, &out)?;
        }
        clip.unreversed = Some(serde_json::json!({
            "asset": clip.asset, "file": clip.file, "from": clip.from,
        }));
        clip.asset = None;
        clip.file = Some(file);
        clip.from = 0.0;
    }
    seq::save(dir, &s)
}

/// `length` seconds of `src` from `from`, played backwards into `out`. ffmpeg holds all it
/// reverses in memory, so it is turned a few seconds at a time, the last piece first, and
/// the pieces joined: any length can be turned.
fn backwards(
    ffmpeg: &Path,
    src: &Path,
    (from, length): (f64, f64),
    sound: bool,
    out: &Path,
) -> std::result::Result<(), String> {
    const PIECE: f64 = 5.0;
    let run = |cmd: &mut std::process::Command| {
        let done = cmd.output().map_err(|e| format!("ffmpeg: {e}"))?;
        if done.status.success() {
            Ok(())
        } else {
            Err(String::from_utf8_lossy(&done.stderr).trim().to_owned())
        }
    };
    let ff = || {
        let mut cmd = std::process::Command::new(ffmpeg);
        cmd.args(["-v", "error", "-y"]);
        cmd
    };
    let parts = out.with_extension("parts");
    fs::create_dir_all(&parts).map_err(|e| e.to_string())?;
    let done = (|| {
        let mut list = String::new();
        let n = (length / PIECE).ceil().max(1.0) as u32;
        for i in (0..n).rev() {
            let at = f64::from(i) * PIECE;
            // Sound as plain samples: joined before it is packed, so no gap at a join.
            let part = parts.join(format!("{i}.{}", if sound { "wav" } else { "mp4" }));
            let mut cmd = ff();
            cmd.args(["-ss", &format!("{:.3}", from + at)])
                .args(["-t", &format!("{:.3}", PIECE.min(length - at))])
                .arg("-i")
                .arg(src);
            if sound {
                cmd.args(["-vn", "-af", "areverse"]);
            } else {
                cmd.args(["-an", "-vf", "reverse", "-c:v", "libx264", "-crf", "18"]);
                cmd.args(["-pix_fmt", "yuv420p"]);
            }
            run(cmd.arg(&part))?;
            list.push_str(&format!(
                "file '{i}.{}'\n",
                if sound { "wav" } else { "mp4" }
            ));
        }
        let order = parts.join("list.txt");
        fs::write(&order, list).map_err(|e| e.to_string())?;
        let mut cmd = ff();
        cmd.args(["-f", "concat", "-safe", "0", "-i"]).arg(&order);
        if sound {
            cmd.args(["-c:a", "aac", "-b:a", "192k"]);
        } else {
            cmd.args(["-c", "copy"]);
        }
        run(cmd.arg(out))
    })();
    let _ = fs::remove_dir_all(&parts);
    if done.is_err() {
        let _ = fs::remove_file(out);
    }
    done
}

/// The edit as one file, with the timeline's sounds and the voice at its level.
pub fn sound(home: &Home, ctx: &mut Ctx) -> std::result::Result<PathBuf, String> {
    let _alone = ac_render::edit::alone(ctx)?;
    if !seq::mixes(ctx) {
        return ac_render::edit::render(ctx);
    }
    let out = ctx.part(0.0, 0.4, ac_render::edit::render)?;
    let plan = ac_render::edit::plan_for(ctx)?;
    let found = media(home, &ctx.dir, &seq::load(&ctx.dir)?);
    let voice = ctx.part(0.4, 0.7, ac_render::edit::voice_raw)?;
    let missing = ctx.part(0.7, 1.0, |ctx| {
        seq::mix(ctx, &out, &plan, Some(voice), &|c: &Clip| {
            found.get(&c.id).cloned()
        })
    })?;
    if !missing.is_empty() {
        return Err(format!("left out, not found: {}", missing.join(", ")));
    }
    Ok(out)
}

/// What the videos `ids` (all when empty) are cut from: what the timeline's clips play, and
/// the made video of a recording of sound alone in the stretches they need, at full size,
/// where it is small or from before the timeline changed. Those files are for the caller to
/// remove.
pub fn made_for(
    home: &Home,
    ctx: &mut Ctx,
    ids: &[String],
) -> std::result::Result<(HashMap<String, Media>, Option<seq::Slices>), String> {
    let found = media(home, &ctx.dir, &seq::load(&ctx.dir)?);
    let mut slices = None;
    if seq::made_stale(ctx) || (ctx.master()?.width == 0 && ctx.shown_draft()) {
        let want = ac_render::cuts(ctx, ids)?;
        slices = Some(seq::slices(ctx, &want, &|c: &Clip| {
            found.get(&c.id).cloned()
        })?);
    }
    Ok((found, slices))
}

/// Renders the timeline: low resolution with `draft`, else full size.
pub fn render(
    home: &Home,
    ctx: &mut Ctx,
    draft: bool,
) -> std::result::Result<(PathBuf, Vec<String>), String> {
    let s = seq::load(&ctx.dir)?;
    let found = media(home, &ctx.dir, &s);
    seq::render(ctx, draft, &|c: &Clip| found.get(&c.id).cloned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use ac_render::edit::Chunk;

    fn chunk(start: f64) -> Chunk {
        serde_json::from_value(serde_json::json!({
            "start": start, "end": start + 1.0, "text": "x", "p": 0.9
        }))
        .expect("a chunk")
    }

    #[test]
    fn scenes_run_from_their_line_to_the_next_scene() {
        let chunks = Chunks {
            language: "hi".into(),
            model: "m".into(),
            terms: String::new(),
            chunks: vec![chunk(1.0), chunk(4.0), chunk(9.0)],
        };
        let board: Board = serde_json::from_str(
            r#"{"scenes":[{"line":1,"find":"a"},{"line":3,"find":"b","move":"left","into":"whip-left"}]}"#,
        )
        .expect("a board");
        assert_eq!(board.scenes[1].motion, Move::Left);
        assert_eq!(spans(&board, &chunks, 20.0), [(0.0, 9.0), (9.0, 20.0)]);
        let mut cut = board.clone();
        cut.scenes[0].until = Some(2);
        assert_eq!(spans(&cut, &chunks, 20.0), [(0.0, 5.0), (9.0, 20.0)]);
    }

    #[test]
    fn a_swapped_clip_keeps_its_times_and_place() {
        let mut s: seq::Sequence = serde_json::from_value(serde_json::json!({ "clips": [
            { "id": "t1", "track": "v2", "start": 4.0, "end": 9.0, "from": 2.0,
              "file": "imports/a.mp4", "place": [0.1, 0.1, 0.4, 0.0], "label": "old" }
        ] }))
        .unwrap();
        swap(&mut s, "t1", 42, "a red door").unwrap();
        let c = &s.clips[0];
        assert_eq!((c.start, c.end, c.from), (4.0, 9.0, 0.0));
        assert_eq!((c.asset, c.file.as_deref()), (Some(42), None));
        assert!(c.place.is_some() && c.label == "a red door");
        assert!(swap(&mut s, "t9", 42, "").is_err());
    }

    #[test]
    fn kit_words_name_its_sounds() {
        let w = |q: &str| {
            KIT.iter()
                .find(|(w, _)| q.split_whitespace().any(|x| x.starts_with(w)))
                .map(|k| k.1)
        };
        assert_eq!(w("whooshing"), Some("whoosh 2"));
        assert_eq!(w("camera shutter"), Some("shutter"));
        assert_eq!(w("violin"), None);
    }
}
