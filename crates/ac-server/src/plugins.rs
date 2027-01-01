//! Overlay plugins (specs/2026-11-23-overlay-plugins.md): a folder with an `overlay.toml`
//! manifest and an HTML entry, served as a shell with the theme, the frame rules and the SDK.

mod manifest;
mod page;

pub use manifest::*;
pub use page::*;

use std::fs;
use std::path::{Component, Path, PathBuf};

use ac_core::config::{self, Align, Config, Frame, PluginCfg};
use serde::Deserialize;
use serde_json::{Map, Value, json};

/// The plugin API version this host speaks.
pub const API: u32 = 1;

/// Names a plugin may not take (they are paths of the host).
const RESERVED: [&str; 8] = [
    "assets", "skins", "sounds", "music", "cover", "upi", "sdk", "plugin",
];

/// An installed (or about to be installed) overlay plugin.
#[derive(Debug, Clone)]
pub struct Plugin {
    pub id: String,
    pub name: String,
    pub version: String,
    pub entry: String,
    pub description: String,
    pub author: String,
    pub license: String,
    pub homepage: String,
    pub dir: PathBuf,
    /// The files of a plugin that ships inside aftercast (its `dir` is empty).
    pub built_in: Option<&'static [(&'static str, &'static [u8])]>,
    pub frame: ManifestFrame,
    /// `[dock] label`: the plugin can sit in the status bar as a segment with this label.
    pub dock: Option<String>,
    pub caps: Caps,
    pub skins: Vec<(String, String)>,
    pub params: Vec<Param>,
    pub scenarios: Vec<Scenario>,
    /// Movable parts: `data-part="<id>"` elements the editor can drag (id, label).
    pub parts: Vec<(String, String)>,
    /// The parts whose width the user can drag (`resizable = true`).
    pub resizable_parts: Vec<String>,
    /// Settings an older version of the overlay kept elsewhere in the config: `(from, to, invert)`,
    /// `from` a dotted config key, `to` a param. Copied once when the plugin is installed.
    pub migrate: Vec<(String, String, bool)>,
}

#[derive(Debug, Clone)]
pub struct ManifestFrame {
    pub x: i16,
    pub y: i16,
    pub width: u16,
    pub height: u16,
    pub size: u16,
    pub align: Align,
}

/// What a plugin asks for; shown when it is installed.
#[derive(Debug, Clone, Default)]
pub struct Caps {
    pub reads: Vec<String>,
    pub audio: bool,
    pub network: Vec<String>,
    pub media: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct Param {
    pub key: String,
    pub kind: String,
    pub label: String,
    pub default: Value,
    pub min: Option<f64>,
    pub max: Option<f64>,
    pub step: Option<f64>,
    pub options: Vec<String>,
    pub group: String,
    pub help: String,
    /// Still means something while the plugin sits in the status bar (`in_bar`, default true).
    pub in_bar: bool,
}

#[derive(Debug, Clone)]
pub struct Scenario {
    pub name: String,
    pub state: Value,
}

const PARAM_KINDS: [&str; 8] = [
    "text", "number", "range", "bool", "color", "select", "file", "list",
];

/// The folders of the installed plugins: each folder of `<home>/plugins`, and the folder a
/// `<id>.link` file there names (`plugin add --link`: a project used in place).
fn plugin_dirs(dir: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    for e in fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = e.path();
        if path.is_dir() {
            found.push(path);
        } else if path.extension().is_some_and(|x| x == "link")
            && let Ok(text) = fs::read_to_string(&path)
        {
            found.push(PathBuf::from(text.trim()));
        }
    }
    found
}

/// Every valid plugin in `<home>/plugins`, by id. A folder that does not load is skipped.
pub fn scan(dir: &Path) -> Vec<Plugin> {
    let mut found: Vec<Plugin> = plugin_dirs(dir)
        .iter()
        .filter_map(|p| Plugin::load(p).ok())
        .collect();
    // The overlays that ship with aftercast, unless a plugin of the same id is installed.
    for p in built_in_plugins() {
        if !found.iter().any(|q| q.id == p.id) {
            found.push(p.clone());
        }
    }
    found.sort_by(|a, b| a.id.cmp(&b.id));
    found
}

/// The overlays that ship inside aftercast, as plugins (their files are the folders of
/// `crates/ac-server/plugins`, built into the program).
pub fn built_in_plugins() -> &'static [Plugin] {
    static LOADED: std::sync::OnceLock<Vec<Plugin>> = std::sync::OnceLock::new();
    LOADED.get_or_init(|| {
        BUILT_IN
            .iter()
            .filter_map(|files| Plugin::load_built_in(files).ok())
            .collect()
    })
}

macro_rules! built_in {
    ($id:literal, [$($file:literal),*]) => {
        &[$(($file, include_bytes!(concat!("../plugins/", $id, "/", $file)) as &[u8])),*]
    };
}

/// Every first party overlay: a plugin folder built into aftercast.
static BUILT_IN: &[&[(&str, &[u8])]] = &[
    built_in!(
        "now",
        ["overlay.toml", "index.html", "main.js", "style.css"]
    ),
    built_in!(
        "chapters",
        ["overlay.toml", "index.html", "main.js", "style.css"]
    ),
    built_in!(
        "latency",
        ["overlay.toml", "index.html", "main.js", "style.css"]
    ),
    built_in!(
        "captions",
        ["overlay.toml", "index.html", "main.js", "style.css"]
    ),
    built_in!(
        "question",
        ["overlay.toml", "index.html", "main.js", "style.css"]
    ),
    built_in!(
        "keys",
        ["overlay.toml", "index.html", "main.js", "style.css"]
    ),
    built_in!(
        "starting",
        ["overlay.toml", "index.html", "main.js", "style.css"]
    ),
    built_in!(
        "status",
        ["overlay.toml", "index.html", "main.js", "style.css"]
    ),
    built_in!(
        "alert",
        [
            "overlay.toml",
            "index.html",
            "main.js",
            "style.css",
            "alert.js"
        ]
    ),
    built_in!(
        "brb",
        ["overlay.toml", "index.html", "main.js", "style.css"]
    ),
];

/// Like [`scan`], with the reason a folder was skipped.
pub fn scan_report(dir: &Path) -> Vec<(PathBuf, Result<Plugin, String>)> {
    let mut found: Vec<_> = plugin_dirs(dir)
        .into_iter()
        .map(|p| {
            let loaded = Plugin::load(&p);
            (p, loaded)
        })
        .collect();
    found.sort_by(|a, b| a.0.cmp(&b.0));
    for p in built_in_plugins() {
        if !found
            .iter()
            .any(|(_, r)| r.as_ref().is_ok_and(|q| q.id == p.id))
        {
            found.push((PathBuf::from("built in"), Ok(p.clone())));
        }
    }
    found
}

/// A relative path inside a folder: no `..`, no root, no dot files.
pub fn safe_rel(path: &str) -> bool {
    !path.is_empty()
        && Path::new(path).components().all(|c| match c {
            Component::Normal(n) => !n.to_string_lossy().starts_with('.'),
            _ => false,
        })
}

/// A file of the plugin, read only if it really is inside the plugin's folder.
pub fn read_file(plugin: &Plugin, rel: &str) -> Option<Vec<u8>> {
    if !safe_rel(rel) {
        return None;
    }
    if let Some(files) = plugin.built_in {
        return files
            .iter()
            .find(|(n, _)| *n == rel)
            .map(|(_, b)| b.to_vec());
    }
    let root = plugin.dir.canonicalize().ok()?;
    let path = plugin.dir.join(rel).canonicalize().ok()?;
    if !path.starts_with(&root) || !path.is_file() {
        return None;
    }
    fs::read(path).ok()
}

/// Newest modification time of any file in the plugin's folder (for hot reload).
pub fn newest(dir: &Path) -> u128 {
    fn walk(dir: &Path, budget: &mut u32, newest: &mut u128) {
        for e in fs::read_dir(dir).into_iter().flatten().flatten() {
            if *budget == 0 {
                return;
            }
            *budget -= 1;
            let p = e.path();
            if p.is_dir() {
                walk(&p, budget, newest);
            } else if let Ok(m) = e.metadata().and_then(|m| m.modified())
                && let Ok(d) = m.duration_since(std::time::UNIX_EPOCH)
            {
                *newest = (*newest).max(d.as_millis());
            }
        }
    }
    let (mut budget, mut newest) = (4000, 0);
    walk(dir, &mut budget, &mut newest);
    newest
}

#[cfg(test)]
mod tests;
