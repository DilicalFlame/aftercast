//! `aftercast assets`: the asset library (ac_library::assets). Files are put in from
//! folders or downloaded from free sources, then processed once (probe, scenes,
//! thumbnails, picture vectors, captions) so that finding one costs a model a line a result.
//! The editor's library page runs the same work through [`Report`].

use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, PoisonError, mpsc};

use ac_core::Home;
use ac_core::config::Config;
use ac_library::assets::{self, Asset, Catalog, Filter, NewAsset};
use indicatif::{ProgressBar, ProgressStyle};
use serde_json::Value;

use crate::cli::AssetsAction;
use crate::error::{AppError, Result};
use crate::fetch::{self, Item, Source};

/// Videos longer than this are split into scenes.
const SPLIT_OVER_S: f64 = 60.0;
const SCENE_MIN_S: f64 = 2.0;
const SCENE_MAX_S: f64 = 20.0;
/// Frames side by side in a video's thumbnail.
const TILES: usize = 3;
/// A project's branches of the library, in its folder.
const PROJECT_BRANCHES: &str = "ai/assets.json";

type Res<T> = std::result::Result<T, String>;

fn usage(msg: impl Into<String>) -> AppError {
    AppError::Usage(msg.into())
}

/// Where downloads go; its folders are branches without a prefix.
pub fn library_dir(home: &Home) -> PathBuf {
    home.join("library/assets")
}

pub fn thumb(home: &Home, id: i64) -> PathBuf {
    home.join("library/thumbs").join(format!("{id}.jpg"))
}

/// The catalog, with the home's own download folder as a root.
pub fn open(home: &Home) -> Res<Catalog> {
    let cat = Catalog::open(home)?;
    cat.add_root(&library_dir(home))?;
    Ok(cat)
}

/// Where a long task tells how far it is, and hears that it should stop.
pub struct Report<'a> {
    /// What it is at, how many done, of how many.
    pub step: &'a (dyn Fn(&str, usize, usize) + Sync),
    /// A line worth reading (a file that could not be had).
    pub say: &'a (dyn Fn(&str) + Sync),
    pub stop: &'a AtomicBool,
}

impl Report<'_> {
    fn stopped(&self) -> bool {
        self.stop.load(Ordering::Relaxed)
    }
}

/// The command line's report: a bar a step.
struct Bars(Mutex<Option<(String, ProgressBar)>>);

impl Bars {
    fn step(&self, what: &str, done: usize, of: usize) {
        let mut cur = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if cur.as_ref().is_none_or(|(w, _)| w != what) {
            if let Some((_, b)) = cur.take() {
                b.finish();
            }
            let bar = ProgressBar::new(of as u64);
            bar.set_style(
                ProgressStyle::with_template("{prefix:>10} [{bar:30}] {pos}/{len} {eta:>4}")
                    .expect("template")
                    .progress_chars("=> "),
            );
            bar.set_prefix(what.to_owned());
            *cur = Some((what.to_owned(), bar));
        }
        let (_, bar) = cur.as_ref().expect("set above");
        bar.set_length(of as u64);
        bar.set_position(done as u64);
    }

    fn say(&self, line: &str) {
        match &*self.0.lock().unwrap_or_else(PoisonError::into_inner) {
            Some((_, b)) => b.suspend(|| eprintln!("  {line}")),
            None => eprintln!("  {line}"),
        }
    }
}

pub(crate) fn with_bars<T>(work: impl FnOnce(&Report) -> T) -> T {
    let bars = Bars(Mutex::new(None));
    let stop = AtomicBool::new(false);
    let step = |w: &str, d, o| bars.step(w, d, o);
    let say = |l: &str| bars.say(l);
    let out = work(&Report {
        step: &step,
        say: &say,
        stop: &stop,
    });
    if let Some((_, b)) = bars.0.lock().unwrap_or_else(PoisonError::into_inner).take() {
        b.finish();
    }
    out
}

pub fn run(home: &Home, config_path: &Path, action: AssetsAction) -> Result<u8> {
    let config = Config::load(config_path)?;
    let mut cat = open(home).map_err(usage)?;
    match action {
        AssetsAction::Add { folder } => {
            let folder = std::path::absolute(&folder)?;
            if !folder.is_dir() {
                return Err(usage(format!("{} is not a folder", folder.display())));
            }
            cat.add_root(&folder).map_err(usage)?;
            let n = scan(home, &cat).map_err(usage)?;
            println!("added {n} files; run `aftercast assets process` to make them findable");
        }
        AssetsAction::Fetch {
            source,
            mut queries,
            file,
            count,
            branch,
            budget_gb,
        } => {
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
            let plan: Vec<(String, String)> = queries
                .iter()
                .map(|l| {
                    let (folder, query) = plan_line(l);
                    match &branch {
                        Some(b) => (format!("{}/{folder}", b.trim_matches('/')), query),
                        None => (folder, query),
                    }
                })
                .collect();
            let budget = (budget_gb * (1u64 << 30) as f64) as u64;
            let got = with_bars(|r| fetch_queries(home, &cat, source, &plan, count, budget, r))
                .map_err(usage)?;
            println!(
                "{got} new; library: {:.1} GB; run `aftercast assets process` to make them findable",
                cat.bytes_under(&library_dir(home)) as f64 / (1u64 << 30) as f64
            );
        }
        AssetsAction::Process { no_captions } => {
            with_bars(|r| process(home, &config, &mut cat, !no_captions, r)).map_err(usage)?;
            for (kind, n, vec, cap) in cat.counts().map_err(usage)? {
                println!("{kind}: {n} ({vec} with vectors, {cap} with captions)");
            }
        }
        AssetsAction::Find {
            queries,
            kind,
            mut branch,
            min,
            max,
            free,
            top,
            project,
        } => {
            if let Some(p) = project {
                let dir = crate::session_dir(home, &config, Some(&p))?;
                let theirs = project_branches(&dir);
                if theirs.is_empty() {
                    return Err(usage(format!(
                        "{p} has no branches of the library yet: add them in the editor's Library tab"
                    )));
                }
                branch.extend(theirs);
            }
            let filter = Filter {
                kinds: kind,
                branches: branch,
                min_s: min,
                max_s: max,
                free,
            };
            find(home, &cat, &queries, &filter, top)?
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
            let id = asset_id(&id)?;
            let a = cat
                .get(id)
                .map_err(usage)?
                .ok_or_else(|| usage(format!("no asset a{id}")))?;
            show(home, &a);
        }
        AssetsAction::Clean { min, delete, kind } => {
            clean(home, &mut cat, min, delete, kind.as_deref()).map_err(usage)?;
        }
        AssetsAction::Rm { id } => {
            let id = asset_id(&id)?;
            let gone = delete(home, &mut cat, id).map_err(usage)?;
            println!("removed {} row(s)", gone.len());
        }
        AssetsAction::View => {
            println!("{}", crate::links::open(home, "library").map_err(usage)?);
        }
    }
    Ok(ac_core::exit::OK)
}

fn asset_id(s: &str) -> Result<i64> {
    s.trim_start_matches('a')
        .parse()
        .map_err(|_| usage("an asset is named like a12"))
}

/// `branch: query` names the folder; a bare query is its own folder.
pub fn plan_line(line: &str) -> (String, String) {
    match line.split_once(':') {
        Some((b, q)) if !b.trim().contains(' ') || b.contains('/') => {
            (b.trim().to_owned(), q.trim().to_owned())
        }
        _ => (fetch::slug(line), line.trim().to_owned()),
    }
}

/// Runs `work` on four threads; `done` gets each result on this thread (the catalog is not
/// shared between threads). Stops taking new items once `stop` is set.
fn each<T: Send, R: Send>(
    items: Vec<T>,
    stop: &AtomicBool,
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
                while !stop.load(Ordering::Relaxed) {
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
pub fn scan(home: &Home, cat: &Catalog) -> Res<usize> {
    cat.together(|| take_in(home, cat))
}

fn take_in(home: &Home, cat: &Catalog) -> Res<usize> {
    let own = library_dir(home);
    let mut n = 0;
    for root in cat.roots()? {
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
                    // .trash and the like are not the library's.
                    if !entry.file_name().to_string_lossy().starts_with('.') {
                        stack.push(path);
                    }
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
                })?;
                n += 1;
            }
        }
    }
    Ok(n)
}

/// Brings the catalog in line with the disk: rows of files deleted by hand go (with their
/// thumbnails), files put in the roots by hand come in. Returns (gone, new).
pub fn tidy(home: &Home, cat: &mut Catalog) -> Res<(usize, usize)> {
    let gone = cat.prune()?;
    for id in &gone {
        let _ = std::fs::remove_file(thumb(home, *id));
    }
    Ok((gone.len(), scan(home, cat)?))
}

/// What `clean` found: one thing twice (kept, the others), and things too small to use.
pub struct Found {
    pub twice: Vec<(Asset, Vec<Asset>)>,
    pub small: Vec<Asset>,
}

/// Finds the same footage, picture or sound twice, by what is in it (frames for pictures
/// and videos, a sound's shape for sounds), and videos and pictures under `min` pixels on
/// their short side. Of each set the copy with its credit, then the largest picture, then
/// the longest, is kept.
pub fn find_clean(home: &Home, cat: &Catalog, min: i64, stop: &AtomicBool) -> Res<Found> {
    let every = cat.files()?;
    let all: Vec<&Asset> = every.iter().filter(|a| a.parent.is_none()).collect();
    // A split video is seen by the thumbnails of its parts; any other by its own.
    let mut parts: std::collections::HashMap<i64, Vec<&Asset>> = std::collections::HashMap::new();
    for a in every.iter().filter(|a| a.parent.is_some()) {
        parts.entry(a.parent.unwrap_or(0)).or_default().push(a);
    }
    let pictures: Vec<Value> = all
        .iter()
        .filter(|a| a.kind != "audio")
        .filter_map(|a| {
            let (w, h) = (a.width?, a.height?);
            let frames: Vec<Value> = parts
                .get(&a.id)
                .map(|p| p.to_vec())
                .unwrap_or_else(|| vec![*a])
                .into_iter()
                .filter(|p| thumb(home, p.id).exists())
                .map(|p| serde_json::json!({ "image": thumb(home, p.id), "tiles": tiles(p) }))
                .collect();
            (h > 0 && !frames.is_empty()).then(|| {
                serde_json::json!({ "id": a.id, "aspect": w as f64 / h as f64,
                    "video": a.kind == "video", "frames": frames })
            })
        })
        .collect();
    let sounds: Vec<Value> = all
        .iter()
        .filter(|a| a.kind == "audio")
        .map(|a| serde_json::json!({ "id": a.id, "path": a.path }))
        .collect();
    let job = serde_json::json!({ "pictures": pictures, "sounds": sounds });
    // Sets of one thing, joined pair by pair; a copy is only dropped for the one kept when the
    // two matched each other (a chain through a third proves nothing).
    let mut pairs: std::collections::HashSet<(i64, i64)> = std::collections::HashSet::new();
    let mut set: std::collections::HashMap<i64, i64> = std::collections::HashMap::new();
    fn top(set: &mut std::collections::HashMap<i64, i64>, id: i64) -> i64 {
        let up = *set.get(&id).unwrap_or(&id);
        if up == id {
            return id;
        }
        let t = top(set, up);
        set.insert(id, t);
        t
    }
    helper(home, "dupes", &job, stop, |v| {
        if let Some([a, b]) = v["pair"]
            .as_array()
            .and_then(|p| <[Value; 2]>::try_from(p.clone()).ok())
        {
            let (a, b) = (a.as_i64().unwrap_or(0), b.as_i64().unwrap_or(0));
            pairs.insert((a.min(b), a.max(b)));
            let (a, b) = (top(&mut set, a), top(&mut set, b));
            if a != b {
                set.insert(b, a);
            }
        }
    })?;
    let mut groups: std::collections::BTreeMap<i64, Vec<Asset>> = std::collections::BTreeMap::new();
    let ids: Vec<i64> = set.keys().copied().collect();
    for id in ids {
        let t = top(&mut set, id);
        if let Some(a) = all.iter().find(|a| a.id == id) {
            groups.entry(t).or_default().push((*a).clone());
        }
    }
    let mut twice = Vec::new();
    for (t, mut v) in groups {
        if let Some(a) = all.iter().find(|a| a.id == t)
            && !v.iter().any(|x| x.id == t)
        {
            v.push((*a).clone());
        }
        // The copy that carries its credit first (a file found on disk has none), then the
        // largest picture, then the longest.
        let best = |a: &Asset| {
            (
                a.author.is_some() || a.license.is_some(),
                a.width.unwrap_or(0) * a.height.unwrap_or(0),
                (a.duration.unwrap_or(0.0) * 10.0) as i64,
                -a.id,
            )
        };
        v.sort_by_key(|a| std::cmp::Reverse(best(a)));
        let keep = v.remove(0);
        v.retain(|a| pairs.contains(&(keep.id.min(a.id), keep.id.max(a.id))));
        if !v.is_empty() {
            twice.push((keep, v));
        }
    }
    let dropped: std::collections::HashSet<i64> = twice
        .iter()
        .flat_map(|(_, v)| v.iter().map(|a| a.id))
        .collect();
    let small = all
        .iter()
        .filter(|a| a.kind != "audio" && !dropped.contains(&a.id))
        .filter(|a| matches!((a.width, a.height), (Some(w), Some(h)) if w.min(h) < min))
        .map(|a| (*a).clone())
        .collect();
    Ok(Found { twice, small })
}

/// Moves a whole file into `.trash` under its library root (keeping its folders), and out of
/// the catalog. Nothing is deleted: emptying .trash is the owner's.
pub fn trash(home: &Home, cat: &mut Catalog, id: i64) -> Res<(Vec<i64>, PathBuf)> {
    let roots = cat.roots()?;
    let Some(a) = cat.get(id)? else {
        return Err(format!("no asset a{id}"));
    };
    let Some(root) = roots.iter().find(|r| a.path.starts_with(r)) else {
        return Err(format!(
            "{} is outside the library's folders",
            a.path.display()
        ));
    };
    let to = root
        .join(".trash")
        .join(a.path.strip_prefix(root).unwrap_or(&a.path));
    std::fs::create_dir_all(to.parent().expect("has a parent")).map_err(|e| e.to_string())?;
    // Out of the catalog first: should the move then fail, the file is only found again.
    let ids = cat.remove(id)?.0;
    for gone in &ids {
        let _ = std::fs::remove_file(thumb(home, *gone));
    }
    std::fs::rename(&a.path, &to).map_err(|e| format!("{}: {e}", a.path.display()))?;
    Ok((ids, to))
}

fn clean(home: &Home, cat: &mut Catalog, min: i64, delete: bool, kind: Option<&str>) -> Res<()> {
    let stop = AtomicBool::new(false);
    let found = match kind {
        // A whole kind: no looking for twins or sizes.
        Some(k) => Found {
            twice: Vec::new(),
            small: cat
                .list()?
                .into_iter()
                .filter(|a| a.parent.is_none() && a.kind == k)
                .collect(),
        },
        None => find_clean(home, cat, min, &stop)?,
    };
    let size = |a: &Asset| match (a.width, a.height) {
        (Some(w), Some(h)) => format!("{w}x{h}"),
        _ => a.duration.map(|d| format!("{d:.1} s")).unwrap_or_default(),
    };
    let mut out: Vec<&Asset> = Vec::new();
    for (keep, others) in &found.twice {
        println!(
            "same thing: keep a{} {} ({})",
            keep.id,
            keep.path.display(),
            size(keep)
        );
        for o in others {
            println!(
                "            drop a{} {} ({})",
                o.id,
                o.path.display(),
                size(o)
            );
            out.push(o);
        }
    }
    for a in &found.small {
        let why = if kind.is_some() {
            "every one: "
        } else {
            "too small:  "
        };
        println!("{why}a{} {} ({})", a.id, a.path.display(), size(a));
        out.push(a);
    }
    let n = out.len();
    if !delete {
        println!("{n} to remove; --delete moves them to the library's .trash");
        return Ok(());
    }
    let ids: Vec<i64> = out.iter().map(|a| a.id).collect();
    let mut moved = 0;
    for id in ids {
        match trash(home, cat, id) {
            Ok(_) => moved += 1,
            Err(e) => eprintln!("a{id}: {e}"),
        }
    }
    println!("{moved} of {n} moved to .trash in the library's folders; delete .trash when sure");
    Ok(())
}

/// Deletes an asset: a scene leaves the catalog (its film stays for its other scenes); a
/// whole file goes to `.trash` under its library root, so a slip is undone by moving it back.
pub fn delete(home: &Home, cat: &mut Catalog, id: i64) -> Res<Vec<i64>> {
    let Some(a) = cat.get(id)? else {
        return Err(format!("no asset a{id}"));
    };
    if a.parent.is_none() {
        return Ok(trash(home, cat, id)?.0);
    }
    let ids = cat.remove(id)?.0;
    for id in &ids {
        let _ = std::fs::remove_file(thumb(home, *id));
    }
    Ok(ids)
}

/// A folder of the library as it is typed, or why it is none: `diaries/time`.
pub fn branch_name(typed: &str) -> Res<String> {
    let parts: Vec<&str> = typed.split(['/', '\\']).map(str::trim).collect();
    let bad = |p: &&str| {
        p.is_empty()
            || p.starts_with('.')
            || p.ends_with('.')
            || p.contains(|c: char| c.is_control() || "<>:\"|?*".contains(c))
    };
    if parts.iter().any(bad) {
        return Err(format!(
            "{typed:?} cannot be a folder's name: name it like diaries/time"
        ));
    }
    Ok(parts.join("/"))
}

/// Where `name` can go in `dir` without taking the place of another file.
fn free_path(dir: &Path, name: &Path) -> PathBuf {
    let stem = name.file_stem().unwrap_or_default().to_string_lossy();
    let ext = name.extension().unwrap_or_default().to_string_lossy();
    (1..)
        .map(|n| match n {
            1 => dir.join(format!("{stem}.{ext}")),
            n => dir.join(format!("{stem} {n}.{ext}")),
        })
        .find(|p| !p.exists())
        .expect("one is free")
}

/// Puts an asset's file in another folder of the library; the projects that use it keep it.
pub fn move_to(home: &Home, cat: &Catalog, id: i64, branch: &str) -> Res<()> {
    let branch = branch_name(branch)?;
    let a = cat.get(id)?.ok_or_else(|| format!("no asset a{id}"))?;
    if a.branch == branch {
        return Ok(());
    }
    let dir = library_dir(home).join(&branch);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let to = free_path(&dir, &a.path);
    std::fs::rename(&a.path, &to).map_err(|e| format!("{}: {e}", a.path.display()))?;
    if let Err(e) = cat.moved(&a.path, &to, &branch) {
        let _ = std::fs::rename(&to, &a.path);
        return Err(e.to_string());
    }
    Ok(())
}

/// Copies files of this computer into a folder of the library; returns how many it took.
pub fn bring(home: &Home, cat: &Catalog, files: &[PathBuf], branch: &str) -> Res<usize> {
    let dir = library_dir(home).join(branch_name(branch)?);
    let good: Vec<&PathBuf> = files
        .iter()
        .filter(|f| f.is_file() && assets::kind_of(f).is_some())
        .collect();
    if good.is_empty() {
        return Err("Only pictures, videos, GIFs and sounds go in the library".into());
    }
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    for f in &good {
        std::fs::copy(f, free_path(&dir, f)).map_err(|e| format!("{}: {e}", f.display()))?;
    }
    scan(home, cat)
}

/// A project's branches of the library.
pub fn project_branches(dir: &Path) -> Vec<String> {
    std::fs::read_to_string(dir.join(PROJECT_BRANCHES))
        .ok()
        .and_then(|t| serde_json::from_str::<Value>(&t).ok())
        .and_then(|v| serde_json::from_value(v["branches"].clone()).ok())
        .unwrap_or_default()
}

pub fn set_project_branches(dir: &Path, branches: &[String]) -> Res<()> {
    let path = dir.join(PROJECT_BRANCHES);
    if let Some(d) = path.parent() {
        std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
    }
    let mut b = branches.to_vec();
    b.sort();
    b.dedup();
    std::fs::write(
        &path,
        serde_json::to_string_pretty(&serde_json::json!({ "branches": b })).unwrap_or_default(),
    )
    .map_err(|e| format!("{}: {e}", path.display()))
}

/// The API key a source needs, from the keyring.
pub fn key_for(source: Source) -> Res<Option<String>> {
    let Some(site) = source.key() else {
        return Ok(None);
    };
    crate::secret::resolve(&format!("keyring:{}", site.entry()))?
        .map(Some)
        .ok_or_else(|| {
            format!(
                "{} needs an API key: run `aftercast assets key {}`",
                source.name(),
                source.name()
            )
        })
}

/// Downloads one item into `folder` and puts it in the catalog.
fn take(
    client: &reqwest::blocking::Client,
    cat: &Catalog,
    dir: &Path,
    source: Source,
    folder: &str,
    item: Item,
) -> Res<()> {
    let url = fetch::resolve(client, source, &item)?
        .ok_or_else(|| format!("{}: nothing small enough to download", item.id))?;
    let id = file_id(&item.id);
    let to = dir.join(folder).join(format!(
        "{}-{id}.{}",
        source.name(),
        fetch::extension(&url, &item.kind)
    ));
    let max = if item.kind == "video" {
        fetch::MAX_VIDEO
    } else {
        fetch::MAX_OTHER
    };
    let bytes = fetch::download(client, &url, &to, max)?;
    cat.add(&NewAsset {
        path: to,
        branch: folder.to_owned(),
        kind: assets::kind_of(Path::new(&url))
            .filter(|k| *k == "gif")
            .unwrap_or(&item.kind)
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
    })?;
    Ok(())
}

/// Downloads up to `count` new items a query into its folder; returns how many came.
pub fn fetch_queries(
    home: &Home,
    cat: &Catalog,
    source: Source,
    plan: &[(String, String)],
    count: usize,
    budget: u64,
    r: &Report,
) -> Res<usize> {
    let dir = library_dir(home);
    let key = key_for(source)?;
    let client = fetch::client();
    let (mut all, mut of) = (0, plan.len() * count);
    let thrown = trashed(&dir, source);
    'queries: for (folder, query) in plan {
        // `count` is how many the folder holds from this source: a run again tops it up.
        let have = already(&dir.join(folder), source).min(count);
        let (mut got, mut page) = (have, 1);
        of -= have; // those are no work of this run
        while got < count {
            if r.stopped() {
                break 'queries;
            }
            let items = match fetch::search(&client, source, query, page, key.as_deref()) {
                Ok(items) => items,
                Err(e) => {
                    (r.say)(&format!("{query}: {e}"));
                    break;
                }
            };
            if items.is_empty() {
                break;
            }
            for item in items {
                if got >= count || r.stopped() {
                    break;
                }
                if cat.has_source(source.name(), &item.id) || thrown.contains(&file_id(&item.id)) {
                    continue;
                }
                if cat.bytes_under(&dir) >= budget {
                    (r.say)("the library reached its budget");
                    break 'queries;
                }
                match take(&client, cat, &dir, source, folder, item) {
                    Ok(()) => {
                        got += 1;
                        all += 1;
                        (r.step)(source.name(), all, of);
                    }
                    Err(e) => (r.say)(&e),
                }
            }
            page += 1;
        }
        // A query that ran dry gives its unused share back to the total.
        of -= count - got;
        (r.step)(source.name(), all, of);
    }
    Ok(all)
}

/// How many files a folder holds from a source, of the kind it gives.
/// An item's id as it stands in its file's name.
fn file_id(id: &str) -> String {
    id.replace(|c: char| !c.is_ascii_alphanumeric() && c != '-', "_")
}

/// The ids from `source` whose files were moved to the library's .trash: a fetch does not
/// bring back what clean threw out (a file in .trash is out of the catalog).
fn trashed(dir: &Path, source: Source) -> std::collections::HashSet<String> {
    let prefix = format!("{}-", source.name());
    let mut out = std::collections::HashSet::new();
    let mut todo = vec![dir.join(".trash")];
    while let Some(d) = todo.pop() {
        for e in std::fs::read_dir(&d).into_iter().flatten().flatten() {
            let p = e.path();
            if p.is_dir() {
                todo.push(p);
            } else if let Some(id) = p
                .file_stem()
                .and_then(|s| s.to_str())
                .and_then(|s| s.strip_prefix(&prefix))
            {
                out.insert(id.to_owned());
            }
        }
    }
    out
}

fn already(folder: &Path, source: Source) -> usize {
    let kind = match source {
        Source::OpenverseImages | Source::NasaImages | Source::PixabayImages => "image",
        Source::OpenverseAudio | Source::Freesound => "audio",
        Source::WikimediaGifs => "gif",
        Source::NasaVideos | Source::ArchiveFilms | Source::WikimediaVideos => "video",
    };
    let prefix = format!("{}-", source.name());
    std::fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().starts_with(&prefix))
        .filter(|e| assets::kind_of(&e.path()) == Some(kind))
        .count()
}

/// Downloads items chosen by hand, each into its folder; returns how many came.
pub fn fetch_items(
    home: &Home,
    cat: &Catalog,
    source: Source,
    items: Vec<(String, Item)>,
    r: &Report,
) -> Res<usize> {
    let dir = library_dir(home);
    let client = fetch::client();
    let of = items.len();
    let mut got = 0;
    let thrown = trashed(&dir, source);
    for (n, (folder, item)) in items.into_iter().enumerate() {
        if r.stopped() {
            break;
        }
        (r.step)("downloading", n, of);
        if cat.has_source(source.name(), &item.id) || thrown.contains(&file_id(&item.id)) {
            continue;
        }
        match take(&client, cat, &dir, source, &folder, item) {
            Ok(()) => got += 1,
            Err(e) => (r.say)(&e),
        }
    }
    (r.step)("downloading", of, of);
    Ok(got)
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
pub fn tiles(a: &Asset) -> usize {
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

fn floats(v: &[Value]) -> Vec<f32> {
    v.iter().map(|x| x.as_f64().unwrap_or(0.0) as f32).collect()
}

/// Runs python/assets.py in the GPU venv; `line` gets each JSON line it prints.
fn helper(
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

fn find(home: &Home, cat: &Catalog, queries: &[String], filter: &Filter, top: usize) -> Result<()> {
    if queries.is_empty() {
        return Err(usage("give what to find, one query a scene"));
    }
    let sounds = !filter.kinds.is_empty() && filter.kinds.iter().all(|k| k == "audio");
    let vectors = if sounds {
        vec![Vec::new(); queries.len()]
    } else {
        text_vectors(home, queries).map_err(usage)?
    };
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plan_lines_and_project_branches() {
        assert_eq!(
            plan_line("diaries/time: hourglass sand"),
            ("diaries/time".into(), "hourglass sand".into())
        );
        assert_eq!(
            plan_line("City at night"),
            ("city-at-night".into(), "City at night".into())
        );
        let tmp = tempfile::tempdir().unwrap();
        assert!(project_branches(tmp.path()).is_empty());
        set_project_branches(tmp.path(), &["b".into(), "a".into(), "b".into()]).unwrap();
        assert_eq!(project_branches(tmp.path()), ["a", "b"]);
    }

    #[test]
    fn files_come_in_and_change_folders() {
        let tmp = tempfile::tempdir().unwrap();
        let home = Home::new(tmp.path().join("home"));
        std::fs::create_dir_all(library_dir(&home)).unwrap();
        let mine = tmp.path().join("sea.jpg");
        std::fs::write(&mine, b"1").unwrap();
        let cat = open(&home).unwrap();
        let files = [mine.clone(), tmp.path().join("none.txt")];
        assert_eq!(bring(&home, &cat, &files, "nature/sea").unwrap(), 1);
        assert_eq!(bring(&home, &cat, &files, "nature/sea").unwrap(), 1);
        assert!(mine.is_file(), "it is copied, not taken");
        let all = cat.list().unwrap();
        assert_eq!(all.len(), 2, "the second one beside the first");
        move_to(&home, &cat, all[0].id, "calm").unwrap();
        let moved = cat.get(all[0].id).unwrap().unwrap();
        assert!(moved.branch == "calm" && moved.path.is_file() && !all[0].path.exists());
        for bad in ["", "..", "a/../b", "C:/x", "/x", "a//b"] {
            assert!(branch_name(bad).is_err(), "{bad}");
            assert!(move_to(&home, &cat, all[1].id, bad).is_err());
        }
    }

    #[test]
    fn a_fetch_knows_what_is_in_the_trash() {
        let tmp = tempfile::tempdir().unwrap();
        let t = tmp.path().join(".trash/ideas/fire");
        std::fs::create_dir_all(&t).unwrap();
        std::fs::write(t.join(format!("openverse-{}.jpg", file_id("ab/c"))), b"").unwrap();
        std::fs::write(t.join("freesound-9.mp3"), b"").unwrap();
        let thrown = trashed(tmp.path(), Source::OpenverseImages);
        assert!(thrown.contains(&file_id("ab/c")));
        assert_eq!(thrown.len(), 1);
    }

    #[test]
    fn delete_keeps_to_the_roots_and_tidy_follows_the_disk() {
        let tmp = tempfile::tempdir().unwrap();
        let home = Home::new(tmp.path());
        let mut cat = open(&home).unwrap();
        let lib = library_dir(&home);
        std::fs::create_dir_all(lib.join("rain")).unwrap();
        std::fs::write(lib.join("rain/a.jpg"), "x").unwrap();
        std::fs::write(lib.join("rain/b.jpg"), "x").unwrap();
        assert_eq!(tidy(&home, &mut cat).unwrap(), (0, 2));
        let outside = cat
            .add(&NewAsset {
                path: tmp.path().join("elsewhere.jpg"),
                kind: "image".into(),
                ..Default::default()
            })
            .unwrap();
        assert!(delete(&home, &mut cat, outside).is_err());
        let a = cat
            .list()
            .unwrap()
            .into_iter()
            .find(|a| a.path.ends_with("a.jpg"))
            .unwrap();
        delete(&home, &mut cat, a.id).unwrap();
        assert!(!lib.join("rain/a.jpg").exists());
        assert!(lib.join(".trash/rain/a.jpg").exists()); // a slip is undone by moving it back
        // b.jpg deleted by hand, c.jpg put in by hand.
        std::fs::remove_file(lib.join("rain/b.jpg")).unwrap();
        std::fs::write(lib.join("rain/c.jpg"), "x").unwrap();
        assert_eq!(
            tidy(&home, &mut cat).unwrap(),
            (2, 1),
            "b.jpg and elsewhere.jpg go"
        );
        assert_eq!(cat.list().unwrap()[0].branch, "rain");
    }
}
