//! `aftercast assets`: the asset library (ac_library::assets). Files are put in from
//! folders or downloaded from free sources, then processed once (probe, scenes,
//! thumbnails, picture vectors, captions) so that finding one costs a model a line a result.

use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::sync::mpsc;

use ac_core::Home;
use ac_core::config::Config;
use ac_library::assets::{self, Asset, Catalog, Filter, NewAsset};
use indicatif::{ProgressBar, ProgressStyle};
use serde_json::Value;

use crate::cli::AssetsAction;
use crate::error::{AppError, Result};
use crate::fetch::{self, Source};

/// Videos longer than this are split into scenes.
const SPLIT_OVER_S: f64 = 60.0;
const SCENE_MIN_S: f64 = 2.0;
const SCENE_MAX_S: f64 = 20.0;
/// Frames side by side in a video's thumbnail.
const TILES: usize = 3;

fn usage(msg: impl Into<String>) -> AppError {
    AppError::Usage(msg.into())
}

/// Where downloads go; its folders are branches without a prefix.
pub fn library_dir(home: &Home) -> PathBuf {
    home.join("library/assets")
}

fn thumb(home: &Home, id: i64) -> PathBuf {
    home.join("library/thumbs").join(format!("{id}.jpg"))
}

pub fn run(home: &Home, config_path: &Path, action: AssetsAction) -> Result<u8> {
    let config = Config::load(config_path)?;
    let mut cat = Catalog::open(home).map_err(usage)?;
    cat.add_root(&library_dir(home)).map_err(usage)?;
    match action {
        AssetsAction::Add { folder } => {
            let folder = std::path::absolute(&folder)?;
            if !folder.is_dir() {
                return Err(usage(format!("{} is not a folder", folder.display())));
            }
            cat.add_root(&folder).map_err(usage)?;
            let n = scan(home, &cat)?;
            println!("added {n} files; run `aftercast assets process` to make them findable");
        }
        AssetsAction::Fetch {
            source,
            queries,
            file,
            count,
            branch,
            budget_gb,
        } => fetch_all(home, &cat, source, queries, file, count, branch, budget_gb)?,
        AssetsAction::Process { no_captions } => process(home, &config, &mut cat, !no_captions)?,
        AssetsAction::Find {
            queries,
            kind,
            branch,
            min,
            max,
            free,
            top,
        } => {
            let filter = Filter {
                kinds: kind,
                branches: branch,
                min_s: min,
                max_s: max,
                free,
            };
            find(home, &config, &cat, &queries, &filter, top)?
        }
        AssetsAction::Branches => {
            for (b, n) in cat.branches().map_err(usage)? {
                println!("{n:>6}  {}", if b.is_empty() { "(top)" } else { &b });
            }
            for (kind, n, vec, cap) in cat.counts().map_err(usage)? {
                println!("{kind}: {n} ({vec} with vectors, {cap} with captions)");
            }
        }
        AssetsAction::Key { site } => {
            eprint!("{site:?} API key: ");
            let mut key = String::new();
            std::io::stdin().read_line(&mut key)?;
            let key = key.trim();
            if key.is_empty() {
                return Err(usage("no key given; nothing stored"));
            }
            crate::secret::store(site.entry(), key).map_err(usage)?;
            println!(
                "stored in the OS keyring ({} / {})",
                crate::secret::SERVICE,
                site.entry()
            );
        }
        AssetsAction::Show { id } => {
            let id: i64 = id
                .trim_start_matches('a')
                .parse()
                .map_err(|_| usage("an asset is named like a12"))?;
            let a = cat
                .get(id)
                .map_err(usage)?
                .ok_or_else(|| usage(format!("no asset a{id}")))?;
            show(home, &a);
        }
    }
    Ok(ac_core::exit::OK)
}

fn bar(len: usize, what: &str) -> ProgressBar {
    let bar = ProgressBar::new(len as u64);
    bar.set_style(
        ProgressStyle::with_template("{prefix:>10} [{bar:30}] {pos}/{len} {eta:>4} {msg}")
            .expect("template")
            .progress_chars("=> "),
    );
    bar.set_prefix(what.to_owned());
    bar
}

/// Runs `work` on four threads; `done` gets each result on this thread (the catalog is not
/// shared between threads).
fn each<T: Send, R: Send>(
    items: Vec<T>,
    work: impl Fn(&T) -> R + Sync,
    mut done: impl FnMut(T, R),
) {
    let queue = Mutex::new(items.into_iter());
    let (tx, rx) = mpsc::channel();
    std::thread::scope(|s| {
        for _ in 0..4 {
            let tx = tx.clone();
            let (queue, work) = (&queue, &work);
            s.spawn(move || {
                loop {
                    let Some(item) = queue.lock().expect("queue").next() else {
                        break;
                    };
                    let r = work(&item);
                    if tx.send((item, r)).is_err() {
                        break;
                    }
                }
            });
        }
        drop(tx);
        for (item, r) in rx {
            done(item, r);
        }
    });
}

/// Puts files under the roots that are not in the catalog yet; returns how many.
fn scan(home: &Home, cat: &Catalog) -> Result<usize> {
    let own = library_dir(home);
    let mut n = 0;
    for root in cat.roots().map_err(usage)? {
        let prefix = if root == own {
            String::new()
        } else {
            root.file_name()
                .map(|f| f.to_string_lossy().into_owned())
                .unwrap_or_default()
        };
        let mut stack = vec![root.clone()];
        while let Some(dir) = stack.pop() {
            for entry in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
                let path = entry.path();
                let Ok(kind) = entry.file_type() else {
                    continue;
                };
                if kind.is_dir() {
                    stack.push(path);
                    continue;
                }
                let Some(what) = assets::kind_of(&path) else {
                    continue;
                };
                if cat.has_path(&path) {
                    continue;
                }
                let rel = dir
                    .strip_prefix(&root)
                    .unwrap_or(Path::new(""))
                    .to_string_lossy()
                    .replace('\\', "/");
                let branch = [prefix.as_str(), rel.as_str()]
                    .iter()
                    .filter(|p| !p.is_empty())
                    .copied()
                    .collect::<Vec<_>>()
                    .join("/");
                cat.add(&NewAsset {
                    bytes: entry.metadata().map_or(0, |m| m.len()),
                    title: path
                        .file_stem()
                        .map(|s| s.to_string_lossy().replace(['_', '-'], " ")),
                    path,
                    branch,
                    kind: what.into(),
                    ..Default::default()
                })
                .map_err(usage)?;
                n += 1;
            }
        }
    }
    Ok(n)
}

#[allow(clippy::too_many_arguments)]
fn fetch_all(
    home: &Home,
    cat: &Catalog,
    source: Source,
    mut queries: Vec<String>,
    file: Option<PathBuf>,
    count: usize,
    branch: Option<String>,
    budget_gb: f64,
) -> Result<()> {
    if let Some(file) = file {
        let text = std::fs::read_to_string(&file)?;
        queries.extend(
            text.lines()
                .map(str::trim)
                .filter(|l| !l.is_empty() && !l.starts_with('#'))
                .map(str::to_owned),
        );
    }
    if queries.is_empty() {
        return Err(usage("give a query, or --file with one a line"));
    }
    let dir = library_dir(home);
    let budget = (budget_gb * (1u64 << 30) as f64) as u64;
    let key = match source.key() {
        Some(site) => Some(
            crate::secret::resolve(&format!("keyring:{}", site.entry()))
                .map_err(usage)?
                .ok_or_else(|| {
                    usage(format!(
                        "{} needs an API key: run `aftercast assets key {}`",
                        source.name(),
                        source.name()
                    ))
                })?,
        ),
        None => None,
    };
    let client = fetch::client();
    let bar = bar(queries.len() * count, source.name());
    let mut skipped = 0;
    'queries: for line in &queries {
        // `branch: query` names the folder; a bare query is its own folder.
        let (folder, query) = match line.split_once(':') {
            Some((b, q)) if !b.contains(' ') || b.contains('/') => (b.trim().to_owned(), q.trim()),
            _ => (fetch::slug(line), line.as_str()),
        };
        let folder = match &branch {
            Some(b) => format!("{}/{folder}", b.trim_matches('/')),
            None => folder,
        };
        bar.set_message(query.to_owned());
        let mut got = 0;
        let mut page = 1;
        while got < count {
            let items = match fetch::search(&client, source, query, page, key.as_deref()) {
                Ok(items) => items,
                Err(e) => {
                    bar.suspend(|| eprintln!("  {query}: {e}"));
                    break;
                }
            };
            if items.is_empty() {
                break;
            }
            for item in items {
                if got >= count {
                    break;
                }
                if cat.has_source(source.name(), &item.id) {
                    continue;
                }
                if cat.bytes_under(&dir) >= budget {
                    bar.suspend(|| eprintln!("  the library reached its budget of {budget_gb} GB"));
                    break 'queries;
                }
                let url = match fetch::resolve(&client, source, &item) {
                    Ok(Some(url)) => url,
                    Ok(None) => continue,
                    Err(e) => {
                        bar.suspend(|| eprintln!("  {}: {e}", item.id));
                        skipped += 1;
                        continue;
                    }
                };
                let id = item
                    .id
                    .replace(|c: char| !c.is_ascii_alphanumeric() && c != '-', "_");
                let to = dir.join(&folder).join(format!(
                    "{}-{id}.{}",
                    source.name(),
                    fetch::extension(&url, item.kind)
                ));
                let max = if item.kind == "video" {
                    fetch::MAX_VIDEO
                } else {
                    fetch::MAX_OTHER
                };
                let bytes = match fetch::download(&client, &url, &to, max) {
                    Ok(n) => n,
                    Err(e) => {
                        bar.suspend(|| eprintln!("  {e}"));
                        skipped += 1;
                        continue;
                    }
                };
                cat.add(&NewAsset {
                    path: to,
                    branch: folder.clone(),
                    kind: assets::kind_of(Path::new(&url))
                        .filter(|k| *k == "gif")
                        .unwrap_or(item.kind)
                        .into(),
                    source: Some(source.name().into()),
                    source_id: Some(item.id),
                    page: item.page,
                    author: item.author,
                    license: Some(item.license),
                    credit: item.credit,
                    title: item.title,
                    tags: Some(item.tags.join(", ")).filter(|t| !t.is_empty()),
                    bytes,
                })
                .map_err(usage)?;
                got += 1;
                bar.inc(1);
            }
            page += 1;
        }
        // A query that ran dry gives its unused share back to the bar's total.
        bar.set_length(bar.length().unwrap_or(0) - (count - got) as u64);
    }
    bar.finish_with_message("done");
    if skipped > 0 {
        println!("{skipped} could not be downloaded");
    }
    println!(
        "library: {:.1} GB; run `aftercast assets process` to make the new files findable",
        cat.bytes_under(&dir) as f64 / (1u64 << 30) as f64
    );
    Ok(())
}

fn probe(ffprobe: &Path, a: &Asset) -> Option<(Option<f64>, Option<i64>, Option<i64>)> {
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
fn cuts(ffmpeg: &Path, path: &Path) -> Option<Vec<f64>> {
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
fn tiles(a: &Asset) -> usize {
    if a.kind == "video" && a.length().unwrap_or(0.0) > 0.0 {
        TILES
    } else {
        1
    }
}

/// A thumbnail: [`tiles`] frames side by side, made small.
fn make_thumb(ffmpeg: &Path, a: &Asset, to: &Path) -> bool {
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

fn process(home: &Home, config: &Config, cat: &mut Catalog, with_captions: bool) -> Result<()> {
    let n = scan(home, cat)?;
    if n > 0 {
        println!("found {n} new files");
    }
    let (ffmpeg, ffprobe) = (&config.paths.ffmpeg, &config.paths.ffprobe);

    let todo = cat
        .pending(assets::PROBED, &["video", "image", "gif", "audio"])
        .map_err(usage)?;
    let b = bar(todo.len(), "probe");
    each(
        todo,
        |a| probe(ffprobe, a),
        |a, r| {
            let _ = match r {
                Some((d, w, h)) => cat.set_probe(a.id, d, w, h),
                None => cat.mark(a.id, assets::BROKEN),
            };
            b.inc(1);
        },
    );
    b.finish();

    let long: Vec<Asset> = cat
        .pending(assets::THUMB, &["video"])
        .map_err(usage)?
        .into_iter()
        .filter(|a| a.parent.is_none() && a.duration.is_some_and(|d| d > SPLIT_OVER_S))
        .collect();
    let b = bar(long.len(), "scenes");
    each(
        long,
        |a| cuts(ffmpeg, &a.path),
        |a, r| {
            let _ = match r {
                Some(c) => cat.split(
                    a.id,
                    &assets::scenes(&c, a.duration.unwrap_or(0.0), SCENE_MIN_S, SCENE_MAX_S),
                ),
                None => cat.mark(a.id, assets::BROKEN),
            };
            b.inc(1);
        },
    );
    b.finish();

    let todo = cat
        .pending(assets::THUMB, &["video", "image", "gif"])
        .map_err(usage)?;
    std::fs::create_dir_all(home.join("library/thumbs"))?;
    let b = bar(todo.len(), "thumbs");
    each(
        todo,
        |a| make_thumb(ffmpeg, a, &thumb(home, a.id)),
        |a, ok| {
            let _ = cat.mark(a.id, if ok { assets::THUMB } else { assets::BROKEN });
            b.inc(1);
        },
    );
    b.finish();

    let mut steps = vec![(assets::VECTOR, "vectors")];
    if with_captions {
        steps.push((assets::CAPTION, "captions"));
    }
    for (step, what) in steps {
        let todo: Vec<Asset> = cat
            .pending(step, &["video", "image", "gif"])
            .map_err(usage)?
            .into_iter()
            .filter(|a| a.state & assets::THUMB != 0)
            .collect();
        if todo.is_empty() {
            continue;
        }
        let jobs: Vec<Value> = todo
            .iter()
            .map(|a| {
                serde_json::json!({
                    "id": a.id,
                    "image": thumb(home, a.id),
                    "tiles": tiles(a),
                })
            })
            .collect();
        let b = bar(jobs.len(), what);
        b.set_message("loading the model");
        helper(home, what, &jobs, |v| {
            let Some(id) = v["id"].as_i64() else { return };
            let _ = if let Some(vec) = v["vec"].as_array() {
                let vec: Vec<f32> = vec
                    .iter()
                    .map(|x| x.as_f64().unwrap_or(0.0) as f32)
                    .collect();
                cat.set_vector(id, &vec)
            } else if let Some(c) = v["caption"].as_str() {
                cat.set_caption(id, c)
            } else {
                cat.mark(id, assets::BROKEN)
            };
            b.set_message("");
            b.inc(1);
        })?;
        b.finish();
    }
    for (kind, n, vec, cap) in cat.counts().map_err(usage)? {
        println!("{kind}: {n} ({vec} with vectors, {cap} with captions)");
    }
    Ok(())
}

/// Runs python/assets.py in the GPU venv; `line` gets each JSON line it prints.
fn helper(
    home: &Home,
    what: &str,
    jobs: &impl serde::Serialize,
    mut line: impl FnMut(Value),
) -> Result<()> {
    let python = home.voice_python();
    if !python.exists() {
        return Err(usage(
            "pictures need the GPU venv: turn on post.voice or post.clean and run `aftercast setup`",
        ));
    }
    let helpers = ac_post::write_helpers(home).map_err(usage)?;
    let input = helpers.join(format!("assets-{what}.json"));
    std::fs::write(&input, serde_json::to_string(jobs).unwrap_or_default())?;
    let models = home.models_dir().join("hf");
    let mut child = Command::new(&python)
        .arg(helpers.join("assets.py"))
        .arg("--models")
        .arg(&models)
        .arg("--in")
        .arg(&input)
        .arg(what)
        .env("PYTHONIOENCODING", "utf-8")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| usage(format!("cannot run the GPU venv's Python ({e})")))?;
    // Model loading chatter goes to a log, not over the bar.
    let log = home.logs_dir().join("assets.log");
    let mut err = child.stderr.take().expect("piped");
    let logger = std::thread::spawn(move || {
        if let Ok(mut f) = std::fs::File::create(&log) {
            let _ = std::io::copy(&mut err, &mut f);
        }
    });
    for l in BufReader::new(child.stdout.take().expect("piped"))
        .lines()
        .map_while(|l| l.ok())
    {
        if let Ok(v) = serde_json::from_str(&l) {
            line(v);
        }
    }
    let status = child.wait()?;
    let _ = logger.join();
    let _ = std::fs::remove_file(&input);
    if !status.success() {
        return Err(usage(format!(
            "the asset helper failed; see {}",
            home.logs_dir().join("assets.log").display()
        )));
    }
    Ok(())
}

fn find(
    home: &Home,
    _config: &Config,
    cat: &Catalog,
    queries: &[String],
    filter: &Filter,
    top: usize,
) -> Result<()> {
    if queries.is_empty() {
        return Err(usage("give what to find, one query a scene"));
    }
    let sounds = !filter.kinds.is_empty() && filter.kinds.iter().all(|k| k == "audio");
    let mut vectors: Vec<Vec<f32>> = vec![Vec::new(); queries.len()];
    if !sounds {
        helper(home, "text", &queries, |v| {
            if let (Some(i), Some(vec)) = (v["i"].as_u64(), v["vec"].as_array()) {
                vectors[i as usize] = vec
                    .iter()
                    .map(|x| x.as_f64().unwrap_or(0.0) as f32)
                    .collect();
            }
        })?;
    }
    for (q, v) in queries.iter().zip(&vectors) {
        if queries.len() > 1 {
            println!("{q}");
        }
        let hits = if sounds {
            cat.find_words(q, filter, top)
        } else {
            cat.find(v, filter, top)
        }
        .map_err(usage)?;
        if hits.is_empty() {
            println!("  nothing");
        }
        for (a, _) in hits {
            println!("  {}", line(&a));
        }
    }
    Ok(())
}

/// One asset in a line: what a model reads to choose.
fn line(a: &Asset) -> String {
    let len = a.length().map(|l| format!("{l:.1}s ")).unwrap_or_default();
    let size = match (a.width, a.height) {
        (Some(w), Some(h)) => format!("{w}x{h} "),
        _ => String::new(),
    };
    let lic = a
        .license
        .as_deref()
        .map_or("?", |l| if assets::free(l) { "free" } else { "credit" });
    let what = a.caption.as_deref().or(a.title.as_deref()).unwrap_or("");
    format!(
        "a{}  {} {len}{size} {}  {lic}  {what}",
        a.id, a.kind, a.branch
    )
}

fn show(home: &Home, a: &Asset) {
    println!("a{}  {}", a.id, a.path.display());
    if let (Some(s), Some(e)) = (a.start, a.end) {
        println!("stretch  {s:.2}s to {e:.2}s of the file");
    }
    let t = thumb(home, a.id);
    if t.exists() {
        println!("thumb    {}", t.display());
    }
    for (k, v) in [
        ("kind", Some(a.kind.clone())),
        ("branch", Some(a.branch.clone())),
        ("length", a.length().map(|l| format!("{l:.1}s"))),
        (
            "size",
            a.width.zip(a.height).map(|(w, h)| format!("{w}x{h}")),
        ),
        ("title", a.title.clone()),
        ("caption", a.caption.clone()),
        ("tags", a.tags.clone()),
        ("source", a.source.clone()),
        ("page", a.page.clone()),
        ("author", a.author.clone()),
        ("license", a.license.clone()),
        ("credit", a.credit.clone()),
    ] {
        if let Some(v) = v.filter(|v| !v.is_empty()) {
            println!("{k:<8} {v}");
        }
    }
}
