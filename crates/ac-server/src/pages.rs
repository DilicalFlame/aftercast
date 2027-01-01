//! The pages of the overlays and their files: ours, the add-ons', the owner's.

use super::*;

/// A file from `<home>/overlays`, or the built-in one.
pub(super) fn file(dir: &Path, name: &str, builtin: &str) -> String {
    fs::read_to_string(dir.join(name)).unwrap_or_else(|_| builtin.to_owned())
}

pub(super) async fn page(
    State(s): State<Arc<Shared>>,
    headers: HeaderMap,
    UrlPath(name): UrlPath<String>,
) -> Response {
    // An installed plugin: its entry in a shell (a plugin named like a built-in replaces it).
    if let Some(p) = plugins::scan(&s.plugins).into_iter().find(|p| p.id == name) {
        return plugin_page(&s, &p, host_of(&headers));
    }
    (StatusCode::NOT_FOUND, "no such overlay").into_response()
}

/// The shell of a plugin: the theme as of now (the plugin's own frame and settings read from
/// the config file, so a page never trails an edit), and what the SDK boots from.
pub(super) fn plugin_page(s: &Shared, p: &plugins::Plugin, host: &str) -> Response {
    let config = config::Config::load(&s.config).unwrap_or_default();
    let cfg = config.plugins.get(&p.id);
    let mut css = s.overlays.theme();
    if !p.replaces() {
        css.push_str(&frame_css(&config.overlay, &p.id, &p.frame_in_effect(cfg)));
    }
    let boot = serde_json::json!({
        "id": p.id, "api": plugins::API, "name": p.name, "version": p.version,
        "params": p.params_in_effect(cfg), "skin": cfg.map_or("", |c| c.skin.as_str()),
        "skins": plugin_skins(s, p),
        "custom_skins": custom_skins(s, p),
        "pack": config.overlay.skin,
        "scenarios": p.scenarios.iter().map(|sc| serde_json::json!({ "name": sc.name, "state": sc.state })).collect::<Vec<_>>(),
        "volume": config.overlay.sound.volume,
        "avatar": config.overlay.avatar,
        "parts": p.parts.iter().map(|(id, _)| id).collect::<Vec<_>>(),
        "part_positions": cfg.map_or(serde_json::json!({}), |c| serde_json::to_value(&c.parts).unwrap_or_default()),
        "sample": sample_for(s, &p.id),
    });
    match plugins::shell(p, &css, &boot) {
        Some(html) => (
            [
                (header::CONTENT_TYPE, "text/html; charset=utf-8"),
                (header::CACHE_CONTROL, "no-store"),
                (
                    header::CONTENT_SECURITY_POLICY,
                    plugins::csp(p, host).as_str(),
                ),
            ],
            html,
        )
            .into_response(),
        None => (StatusCode::NOT_FOUND, "the plugin's entry is missing").into_response(),
    }
}

/// A plugin's skins: its own, then any custom skin stylesheet found in
/// `<home>/overlays/skins/<id>/` (the way built-in overlays could always be given more skins).
pub(super) fn plugin_skins(s: &Shared, p: &plugins::Plugin) -> Vec<String> {
    let mut list: Vec<String> = p.skins.iter().map(|(id, _)| id.clone()).collect();
    list.extend(custom_skins(s, p));
    list
}

pub(super) fn custom_skins(s: &Shared, p: &plugins::Plugin) -> Vec<String> {
    let mut found: Vec<String> = fs::read_dir(s.dir.join("skins").join(&p.id))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            e.file_name()
                .to_str()?
                .strip_suffix(".css")
                .map(str::to_owned)
        })
        .filter(|k| config::skin_name_ok(k) && !p.skins.iter().any(|(id, _)| id == k))
        .collect();
    found.sort();
    found
}

/// `/plugin/{id}/{*path}`: a file of an installed plugin.
pub(super) async fn plugin_file(
    State(s): State<Arc<Shared>>,
    headers: HeaderMap,
    UrlPath((id, path)): UrlPath<(String, String)>,
) -> Response {
    let Some(p) = plugins::scan(&s.plugins).into_iter().find(|p| p.id == id) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    match plugins::read_file(&p, &path) {
        Some(bytes) => (
            [
                (header::CONTENT_TYPE, plugins::mime(&path)),
                (header::CACHE_CONTROL, "no-store"),
                (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
                (
                    header::CONTENT_SECURITY_POLICY,
                    plugins::csp(&p, host_of(&headers)).as_str(),
                ),
            ],
            bytes,
        )
            .into_response(),
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

/// `/sdk/aftercast.js` and `/sdk/audio.js` (a copy in `<home>/overlays/` wins, for working on them).
pub(super) async fn sdk(State(s): State<Arc<Shared>>, UrlPath(name): UrlPath<String>) -> Response {
    let (file_name, builtin) = match name.as_str() {
        "aftercast.js" => ("sdk.js", SDK),
        "audio.js" => ("audio.js", AUDIO),
        "ui.js" => ("ui.js", UI),
        _ => return StatusCode::NOT_FOUND.into_response(),
    };
    (
        [
            (header::CONTENT_TYPE, "text/javascript; charset=utf-8"),
            (header::CACHE_CONTROL, "no-store"),
        ],
        file(&s.dir, file_name, builtin),
    )
        .into_response()
}

/// `/api/plugins`: every installed plugin's manifest and the settings in effect.
pub(super) async fn plugins_json(State(s): State<Arc<Shared>>) -> Response {
    let config = config::Config::load(&s.config).unwrap_or_default();
    let list: Vec<Value> = plugins::scan(&s.plugins)
        .iter()
        .map(|p| {
            let cfg = config.plugins.get(&p.id);
            let mut m = p.manifest_json();
            m["params_in_effect"] = p.params_in_effect(cfg);
            m["skin"] = cfg.map_or("", |c| c.skin.as_str()).into();
            m
        })
        .collect();
    Json(list).into_response()
}

pub(super) const SOUND_EXTS: [&str; 5] = ["wav", "mp3", "ogg", "flac", "m4a"];

/// Every sound file to choose from, as `folder/file.mp3` (the BRB's playlist folder is not one).
pub fn sound_files(dir: &Path) -> Vec<String> {
    let mut found = Vec::new();
    for skin in sound_skins(dir).into_iter().filter(|s| s != "brb") {
        for e in fs::read_dir(dir.join("sounds").join(&skin))
            .into_iter()
            .flatten()
            .flatten()
        {
            let Ok(file) = e.file_name().into_string() else {
                continue;
            };
            let audio = file
                .rsplit_once('.')
                .is_some_and(|(_, x)| SOUND_EXTS.contains(&x.to_ascii_lowercase().as_str()));
            if audio && config::sound_file_ok(&file) {
                found.push(format!("{skin}/{file}"));
            }
        }
    }
    found.sort();
    found
}

/// The sound skins: the folders in `<dir>/sounds/`.
pub fn sound_skins(dir: &Path) -> Vec<String> {
    let mut found: Vec<String> = fs::read_dir(dir.join("sounds"))
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().is_dir())
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|n| config::skin_name_ok(n))
        .collect();
    found.sort();
    found
}

/// `/overlay/sounds/{skin}/index.json` lists a sound skin's files; any other name serves that
/// file from `<home>/overlays/sounds/{skin}/`.
pub(super) async fn sound_file(
    State(s): State<Arc<Shared>>,
    UrlPath((skin, file)): UrlPath<(String, String)>,
) -> Response {
    let folder = s.dir.join("sounds").join(&skin);
    let ext = file
        .rsplit_once('.')
        .map_or(String::new(), |(_, e)| e.to_ascii_lowercase());
    let plain = file
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'));
    if !config::skin_name_ok(&skin) || !plain {
        return StatusCode::NOT_FOUND.into_response();
    }
    if file == "index.json" {
        let mut files: Vec<String> = fs::read_dir(&folder)
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|e| e.file_name().into_string().ok())
            .filter(|n| {
                n.rsplit_once('.')
                    .is_some_and(|(_, e)| SOUND_EXTS.contains(&e.to_ascii_lowercase().as_str()))
            })
            .collect();
        files.sort();
        return Json(files).into_response();
    }
    let mime = match ext.as_str() {
        "wav" => "audio/wav",
        "mp3" => "audio/mpeg",
        "ogg" => "audio/ogg",
        "flac" => "audio/flac",
        "m4a" => "audio/mp4",
        _ => return StatusCode::NOT_FOUND.into_response(),
    };
    match fs::read(folder.join(&file)) {
        Ok(bytes) => ([(header::CONTENT_TYPE, mime)], bytes).into_response(),
        Err(_) => StatusCode::NOT_FOUND.into_response(),
    }
}

/// `/overlay/skins/{overlay}/{skin}.css`: a custom skin's stylesheet, or nothing (a built-in
/// skin lives in overlay.css). Pages ask for their skin's file whenever it changes.
pub(super) async fn skin_css(
    State(s): State<Arc<Shared>>,
    UrlPath((overlay, file)): UrlPath<(String, String)>,
) -> Response {
    let css = file
        .strip_suffix(".css")
        .filter(|skin| config::skin_name_ok(skin) && config::skin_name_ok(&overlay))
        .and_then(|skin| {
            fs::read_to_string(
                s.dir
                    .join("skins")
                    .join(&overlay)
                    .join(format!("{skin}.css")),
            )
            .ok()
        })
        .unwrap_or_default();
    ([(header::CONTENT_TYPE, "text/css; charset=utf-8")], css).into_response()
}

pub(super) async fn asset(
    State(s): State<Arc<Shared>>,
    UrlPath(name): UrlPath<String>,
) -> Response {
    let builtin = match name.as_str() {
        "sfx.js" => Some(SFX),
        _ => None,
    };
    let ext = name
        .rsplit_once('.')
        .map_or("", |(_, e)| e)
        .to_ascii_lowercase();
    let mime = match ext.as_str() {
        "js" => "text/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "gif" => "image/gif",
        "woff2" => "font/woff2",
        "woff" => "font/woff",
        "ttf" => "font/ttf",
        "otf" => "font/otf",
        "mp4" => "video/mp4",
        "webm" => "video/webm",
        _ => "application/octet-stream",
    };
    if let Some(builtin) = builtin {
        return ([(header::CONTENT_TYPE, mime)], file(&s.dir, &name, builtin)).into_response();
    }
    // One plain file name: no separators, no `..`, no hidden files.
    if name.starts_with('.') || name.contains(['/', '\\', ':']) {
        return (StatusCode::NOT_FOUND, "no such asset").into_response();
    }
    match fs::read(s.dir.join(&name)) {
        Ok(bytes) => ([(header::CONTENT_TYPE, mime)], bytes).into_response(),
        Err(_) => (StatusCode::NOT_FOUND, "no such asset").into_response(),
    }
}
