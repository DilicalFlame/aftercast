//! The places of the desktop app, as `aftercast://<place>` links: the one list the command
//! line, the app and the tests go by.
//!
//! A link only ever opens a place. Any web page can make one, so none of them starts a
//! stream, deletes, exports, installs or changes a setting.

use std::path::PathBuf;
use std::process::{Command, Stdio};

use ac_core::Home;
use ac_core::home::HOME_ENV;

pub const SCHEME: &str = "aftercast://";

/// Every place, how much may follow it, and what it is (shown by `aftercast open --list`).
/// `<x>` must be there, `[x]` may be.
pub const PLACES: [(&str, &str); 17] = [
    ("home", "the projects, and where to start"),
    ("new", "a new project"),
    ("search", "search anything (?q=words)"),
    ("sessions", "past sessions (?q=words)"),
    ("session/<name>", "one session"),
    ("series/<slug>", "one series"),
    (
        "editor/<project>/[panel]",
        "a project in the editor, or `latest` (?t=seconds, ?film=id)",
    ),
    (
        "live/[panel]",
        "get ready to go live, or the stream that runs",
    ),
    ("record", "get ready to record, or the recording that runs"),
    ("rehearse", "a rehearsal with pretend viewers"),
    ("player", "the stream as viewers see it, with going back"),
    ("overlays/[scene]/[layer]", "the overlay editor"),
    ("library", "pictures, videos and sounds (?q=words)"),
    ("settings/[page]/[setting]", "the settings"),
    ("addons", "overlays made by others"),
    ("update", "the version, and a newer one"),
    ("welcome", "setting up for the first time"),
];

/// The place a link or a bare place names, tidied; none when there is no such place.
pub fn place(link: &str) -> Option<String> {
    let link = link.trim();
    let bare = link.strip_prefix(SCHEME).unwrap_or(link);
    let (path, query) = bare.split_once('?').unwrap_or((bare, ""));
    let path = path.trim_matches('/');
    let path = if path.is_empty() { "home" } else { path };
    let plain = |s: &str| {
        !s.contains("..") && !s.contains(['\\', '<', '>', '"', '\'', '`']) && !s.contains("//")
    };
    if link.len() > 2000 || link.chars().any(char::is_control) || !plain(path) {
        return None;
    }
    let parts: Vec<&str> = path.split('/').collect();
    PLACES.iter().find(|(shape, _)| {
        let shape: Vec<&str> = shape.split('/').collect();
        let must = shape.iter().filter(|s| !s.starts_with('[')).count();
        shape[0] == parts[0] && (must..=shape.len()).contains(&parts.len())
    })?;
    Some(if query.is_empty() {
        path.to_owned()
    } else {
        format!("{path}?{query}")
    })
}

/// The desktop app beside this program, when both were installed together.
fn app_exe() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let app = exe.with_file_name(format!("aftercast-app{}", std::env::consts::EXE_SUFFIX));
    app.is_file().then_some(app)
}

/// Opens `link` in the desktop app: the one beside this program, on this home, or whatever
/// is installed for `aftercast://` links.
pub fn open(home: &Home, link: &str) -> Result<String, String> {
    let place = place(link)
        .ok_or_else(|| format!("no such place: {link} (see them with `aftercast open --list`)"))?;
    let url = format!("{SCHEME}{place}");
    let opened = match app_exe() {
        Some(app) => Command::new(app)
            .arg(&url)
            .env(HOME_ENV, home.root())
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map(drop),
        None => open::that_detached(&url),
    };
    opened.map(|()| url).map_err(|e| {
        format!(
            "the desktop app did not open ({e}). Get it at \
             https://github.com/DilicalFlame/aftercast/releases"
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn links_open_places_and_nothing_else() {
        for (link, want) in [
            ("aftercast://", "home"),
            ("aftercast://home/", "home"),
            (
                "editor/2026-12-09_ep002/spelling?t=84.5",
                "editor/2026-12-09_ep002/spelling?t=84.5",
            ),
            ("aftercast://settings", "settings"),
            (
                "aftercast://settings/obs/privacy_cut",
                "settings/obs/privacy_cut",
            ),
            ("search?q=parser%20bug", "search?q=parser%20bug"),
        ] {
            assert_eq!(place(link).as_deref(), Some(want), "{link}");
        }
        for bad in [
            "aftercast://golive",
            "editor",
            "session/",
            "editor/../../x",
            "editor/a/b/c",
            "home/x",
            "https://example.com",
            "editor/<script>",
            "home\nx",
        ] {
            assert_eq!(place(bad), None, "{bad}");
        }
    }
}
