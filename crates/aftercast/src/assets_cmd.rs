//! `aftercast assets`: the asset library (ac_library::assets). Files are put in from
//! folders or downloaded from free sources, then processed once (probe, scenes,
//! thumbnails, picture vectors, captions) so that finding one costs a model a line a result.
//! The editor's library page runs the same work through [`Report`].

mod branches;
mod bring;
mod clean;
mod process;

pub(crate) use branches::*;
pub(crate) use bring::*;
pub(crate) use clean::*;
pub(crate) use process::*;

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
mod tests;
