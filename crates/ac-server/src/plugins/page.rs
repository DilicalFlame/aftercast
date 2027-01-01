//! An add-on's page: its shell, what it may load, what it is told.

use super::*;

pub fn mime(path: &str) -> &'static str {
    match path
        .rsplit_once('.')
        .map_or("", |(_, e)| e)
        .to_ascii_lowercase()
        .as_str()
    {
        "html" | "htm" => "text/html; charset=utf-8",
        "js" | "mjs" => "text/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "json" | "map" => "application/json",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "gif" => "image/gif",
        "ico" => "image/x-icon",
        "woff2" => "font/woff2",
        "woff" => "font/woff",
        "ttf" => "font/ttf",
        "otf" => "font/otf",
        "mp3" => "audio/mpeg",
        "ogg" | "opus" => "audio/ogg",
        "wav" => "audio/wav",
        "flac" => "audio/flac",
        "m4a" => "audio/mp4",
        "mp4" => "video/mp4",
        "webm" => "video/webm",
        "txt" | "md" => "text/plain; charset=utf-8",
        "wasm" => "application/wasm",
        _ => "application/octet-stream",
    }
}

/// A host name as it may appear in a Content-Security-Policy source.
pub(super) fn host_ok(h: &str) -> bool {
    !h.is_empty()
        && h.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'*'))
}

/// The Content-Security-Policy of a plugin's page and files. `sandbox` without
/// `allow-same-origin` gives the page an opaque origin: it cannot read the host's other pages or
/// call its write endpoints (they send no CORS headers), cannot keep cookies or storage, and may
/// load only from the host (read only services carry CORS headers) and from the hosts its manifest
/// lists under `capabilities.network`.
pub fn csp(plugin: &Plugin, host: &str) -> String {
    let host = if host
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b':' | b'-'))
        && !host.is_empty()
    {
        host
    } else {
        "127.0.0.1"
    };
    let net: String = plugin
        .caps
        .network
        .iter()
        .filter(|h| host_ok(h))
        .map(|h| format!(" https://{h} wss://{h}"))
        .collect();
    // The status bar shows docked plugins' pages (`?seg`) as segments.
    let frames = if plugin.id == "status" {
        format!(" frame-src http://{host};")
    } else {
        String::new()
    };
    format!(
        "sandbox allow-scripts; default-src 'none';{frames} script-src http://{host} 'unsafe-inline'; style-src http://{host} 'unsafe-inline'{net}; img-src http://{host} data: blob:{net}; media-src http://{host} blob: data:{net}; font-src http://{host} data:{net}; connect-src http://{host} ws://{host}{net}; worker-src blob:"
    )
}

/// Rules every plugin page gets so `#ac-frame` is a frame like the built-in ones.
pub(super) const BASE_CSS: &str = "html, body { margin: 0; width: 1920px; height: 1080px; overflow: hidden; background: transparent; color: var(--fg); font-family: var(--font-sans), sans-serif; }\n\
#ac-frame { position: absolute; left: var(--x, 0px); top: var(--y, 0px); width: var(--w, 1920px); height: var(--h, 1080px); box-sizing: border-box; overflow: hidden; transform-origin: 0 0; transform: translate(calc(var(--w) * var(--s, 1) / 2), calc(var(--h) * var(--s, 1) / 2)) rotate(var(--r, 0deg)) translate(calc(var(--w) * var(--s, 1) / -2), calc(var(--h) * var(--s, 1) / -2)) scale(var(--s, 1)); display: flex; flex-direction: column; justify-content: var(--v, flex-start); align-items: var(--align, flex-start); text-align: var(--text-align, left); }
#ac-frame { transition: opacity 250ms; }
#ac-frame.suppressed { opacity: 0; }
html.ac-docked #ac-frame { display: none; }
html.ac-seg, html.ac-seg body { width: auto; height: auto; }
html.ac-seg #ac-frame { position: static; display: inline-flex; width: auto; height: auto; overflow: visible; transform: none; white-space: nowrap; }
#ac-frame { --halo: 3px 0 0 var(--bg-solid), -3px 0 0 var(--bg-solid), 0 3px 0 var(--bg-solid), 0 -3px 0 var(--bg-solid), 2px 2px 0 var(--bg-solid), -2px 2px 0 var(--bg-solid), 2px -2px 0 var(--bg-solid), -2px -2px 0 var(--bg-solid), 0 6px 16px rgb(0 0 0 / 55%); }";

/// The page at `/overlay/<id>`: the entry with the host's tags added.
pub fn shell(plugin: &Plugin, theme_css: &str, boot: &Value) -> Option<String> {
    let html = String::from_utf8(read_file(plugin, &plugin.entry)?).ok()?;
    let id = &plugin.id;
    // Relative URLs in the entry resolve from the entry's own folder (dist/ for a built page).
    let folder = plugin
        .entry
        .rsplit_once('/')
        .map_or(String::new(), |(d, _)| format!("{d}/"));
    let boot = boot.to_string().replace("</", "<\\/");
    let head = format!(
        "<meta charset=\"utf-8\"><base href=\"/plugin/{id}/{folder}\"><style id=\"ac-theme\">{theme_css}</style><style id=\"ac-base\">{BASE_CSS}</style><script id=\"ac-boot\" type=\"application/json\">{boot}</script><script type=\"module\" src=\"/sdk/aftercast.js\"></script>"
    );
    let lower = html.to_ascii_lowercase();
    let mut out = match lower.find("<head>").or_else(|| {
        lower
            .find("<head ")
            .and_then(|i| lower[i..].find('>').map(|j| i + j))
    }) {
        Some(i) => {
            let end = lower[i..].find('>').map_or(i, |j| i + j + 1);
            format!("{}{head}{}", &html[..end], &html[end..])
        }
        None => format!("<!doctype html><html><head>{head}</head><body>{html}</body></html>"),
    };
    // data-overlay on <body>.
    let low = out.to_ascii_lowercase();
    if let Some(i) = low.find("<body") {
        let attr = format!(" data-overlay=\"{id}\"");
        out.insert_str(i + 5, &attr);
    }
    Some(out)
}

/// The frames plugin overlays have that are not built-in names, for the theme.
pub fn frames(config: &Config, plugins: &[Plugin]) -> Vec<(String, Frame)> {
    plugins
        .iter()
        .filter(|p| !p.replaces())
        .map(|p| (p.id.clone(), p.frame_in_effect(config.plugins.get(&p.id))))
        .collect()
}

/// The plugins that can dock in the status bar, with their segment labels. A plugin with a
/// `bool` param `dock_label` set to false has no label (just its value in the bar).
pub fn docks(config: &Config, plugins: &[Plugin]) -> Vec<(String, String)> {
    plugins
        .iter()
        .filter(|p| !p.replaces())
        .filter_map(|p| {
            let label = p.dock.clone()?;
            let shown = p.params_in_effect(config.plugins.get(&p.id))["dock_label"] != false;
            Some((p.id.clone(), if shown { label } else { String::new() }))
        })
        .collect()
}

/// `{ id: { params, skin, enabled } }` for every plugin: what the SDK needs live.
pub fn runtime(config: &Config, plugins: &[Plugin]) -> Value {
    let mut out = Map::new();
    for p in plugins {
        let cfg = config.plugins.get(&p.id);
        out.insert(
            p.id.clone(),
            json!({ "params": p.params_in_effect(cfg),
                    "skin": cfg.map_or("", |c| c.skin.as_str()),
                    "parts": cfg.map_or(json!({}), |c| serde_json::to_value(&c.parts).unwrap_or_default()),
                    "enabled": cfg.is_none_or(|c| c.enabled) }),
        );
    }
    Value::Object(out)
}
