//! The look of the overlays: colours and frames as CSS, and the skins there are.

use super::*;

/// CSS variables for the theme tokens in `[overlay]`, and each overlay's frame: `--x`,
/// `--y` (top left), `--w`, `--h`, `--s` (scale), `--r` (rotation), `--align`,
/// `--text-align` and `--bg` (with its opacity; `--bg-solid` without).
pub fn theme(o: &config::Overlay) -> String {
    theme_with(o, &[], &[])
}

/// [`theme`] plus the frames of plugin overlays (by id) and the plugins that can dock in the
/// status bar (id, segment label).
pub fn theme_with(
    o: &config::Overlay,
    plugin_frames: &[(String, config::Frame)],
    docks: &[(String, String)],
) -> String {
    let mut css = format!(
        ":root {{ --bg: {}; --bg-solid: {}; --accent: {}; --fg: {}; --muted: {}; --font-mono: \"{}\"; --font-sans: \"{}\"; }}",
        o.bg, o.bg, o.accent, o.fg, o.muted, o.font_mono, o.font_sans
    );
    css.push_str(&format!(
        "\n:root {{ --bar-order: {}; --bar-animate: {}; --bar-marquee: {}; --bar-speed: {}; --bar-extras: {}; --sound: {}; --volume: {}; --sound-skin: {}; --brb-fade: {}; --brb-clip: {}; }}",
        if o.bar.order.is_empty() {
            "none".into()
        } else {
            o.bar.order.join(" ")
        },
        u8::from(o.bar.animate),
        u8::from(o.bar.marquee),
        o.bar.speed,
        if o.bar.extras.is_empty() {
            "none".into()
        } else {
            o.bar.extras.join(" ")
        },
        u8::from(o.sound.enabled),
        o.sound.volume,
        o.sound.skin,
        o.sound.brb_fade,
        o.sound.brb_clip
    ));
    // The overlays that can be segments of the status bar: the dockable built-in ones, and the
    // plugins that ask for it.
    let segments: Vec<(&str, &config::Frame)> = o
        .frames()
        .into_iter()
        .filter(|(n, _)| config::DOCKABLE.contains(n))
        .chain(
            plugin_frames
                .iter()
                .filter(|(n, _)| docks.iter().any(|d| d.0 == *n))
                .map(|(n, f)| (n.as_str(), f)),
        )
        .collect();
    css.push_str(&format!(
        "\n:root {{ --dock-labels: {}; }}",
        if docks.is_empty() {
            "none".into()
        } else {
            docks
                .iter()
                .map(|(id, l)| format!("{id}={}", l.replace(' ', "_")))
                .collect::<Vec<_>>()
                .join(" ")
        }
    ));
    // Each segment of the status bar wears its overlay's skin (the pack when it has none).
    let looks: Vec<String> = segments
        .iter()
        .map(|&(n, f)| {
            let skin = if f.skin.is_empty() { &o.skin } else { &f.skin };
            let skin = if SKINS.contains(&skin.as_str()) {
                skin.as_str()
            } else {
                SKINS[0]
            };
            format!("{n}={skin}")
        })
        .collect();
    css.push_str(&format!("\n:root {{ --seg-skins: {}; }}", looks.join(" ")));
    // Where each segment sits in the bar (its align) and how opaque it is.
    let (mut aligns, mut opacities, mut pins) = (Vec::new(), Vec::new(), Vec::new());
    for &(n, f) in &segments {
        let skin = if f.skin.is_empty() { &o.skin } else { &f.skin };
        let f = f.for_skin(skin);
        aligns.push(format!("{n}={}", f.align.name()));
        opacities.push(format!("{n}={}", f.opacity));
        pins.push(format!("{n}={}", u8::from(f.pin)));
    }
    css.push_str(&format!(
        "\n:root {{ --seg-aligns: {}; --seg-opacities: {}; --seg-pins: {}; }}",
        aligns.join(" "),
        opacities.join(" "),
        pins.join(" ")
    ));
    // The overlays shown in the status bar instead of their own frame.
    let docked: Vec<&str> = segments
        .iter()
        .filter(|(_, f)| f.dock)
        .map(|&(n, _)| n)
        .collect();
    css.push_str(&format!(
        "\n:root {{ --docked: {}; }}",
        if docked.is_empty() {
            "none".into()
        } else {
            docked.join(" ")
        }
    ));
    for (name, f) in o.frames() {
        css.push_str(&frame_css(o, name, f));
    }
    for (name, f) in plugin_frames {
        css.push_str(&frame_css(o, name, f));
    }
    css
}

/// One overlay's frame as CSS variables on `[data-overlay="<name>"]`.
pub(super) fn frame_css(o: &config::Overlay, name: &str, f: &config::Frame) -> String {
    // The frame as the skin it wears changes it (the alert wears its first animation when
    // the pack is not one of its own).
    let worn = if f.skin.is_empty() { &o.skin } else { &f.skin };
    let worn = if name == "alert" && !ALERT_SKINS.contains(&worn.as_str()) {
        ALERT_SKINS[0]
    } else {
        worn.as_str()
    };
    let f = &f.for_skin(worn);
    let (flex, text) = match f.align {
        config::Align::Left => ("flex-start", "left"),
        config::Align::Center => ("center", "center"),
        config::Align::Right => ("flex-end", "right"),
    };
    let color = if f.bg.is_empty() { &o.bg } else { &f.bg };
    let skin = if f.skin.is_empty() { &o.skin } else { &f.skin };
    let (bg, solid) = match config::rgb(color) {
        Some((r, g, b)) => (
            format!("rgb({r} {g} {b} / {}%)", f.opacity),
            format!("rgb({r} {g} {b})"),
        ),
        // `[overlay] bg` is not checked: a named color keeps its own opacity.
        None => (color.clone(), color.clone()),
    };
    let hide = if f.hide_when.is_empty() {
        "none".to_owned()
    } else {
        f.hide_when.join(" ")
    };
    format!(
        "\n[data-overlay=\"{name}\"] {{ --x: {}px; --y: {}px; --w: {}px; --h: {}px; --s: {}; --r: {}deg; --align: {flex}; --text-align: {text}; --bg: {bg}; --bg-solid: {solid}; --skin: {skin}; --hide: {hide}; --mute: {}; --sound-file: {}; --shuffle: {}; }}",
        f.x,
        f.y,
        f.width,
        f.height,
        f64::from(f.size) / 100.0,
        f.rotate,
        u8::from(f.mute),
        if f.sound.is_empty() { "none" } else { &f.sound },
        u8::from(f.shuffle)
    )
}

/// Sends the theme (colors, every overlay's frame, plugin frames and settings) to every page.
pub fn apply_theme(overlays: &Overlays, config: &config::Config, plugins_dir: &Path) {
    overlays.set_rules(
        config
            .overlay
            .frames()
            .into_iter()
            .filter(|(_, f)| !f.hide_when.is_empty())
            .map(|(n, f)| (n.to_owned(), f.hide_when.clone()))
            .collect(),
    );
    let found = plugins::scan(plugins_dir);
    overlays.set_theme(
        theme_with(
            &config.overlay,
            &plugins::frames(config, &found),
            &plugins::docks(config, &found),
        ),
        plugins::runtime(config, &found),
    );
}

/// `overlay.js`/`overlay.css` (home copy or built-in), else any file in `<home>/overlays`
/// (images, fonts, video for custom pages).
/// Built-in skins, the same five for every overlay (the first is how it looks without
/// one); any overlay also wears custom skins from `<home>/overlays/skins/<overlay>/<skin>.css`.
pub const SKINS: [&str; 5] = ["nvim", "clean", "broadcast", "glass", "minimal"];

/// The alert's own skins: one animation each.
pub const ALERT_SKINS: [&str; 5] = ["dino", "pacman", "moonwalk", "coins", "neon"];

/// Every overlay's skins: built in, then custom ones found in `<dir>/skins/<overlay>/`.
pub fn skins(dir: &Path) -> BTreeMap<&'static str, Vec<String>> {
    OVERLAYS
        .iter()
        .map(|&name| {
            // The status bar has none: its segments wear their own overlay's skin.
            let built_in: &[&str] = match name {
                "alert" => &ALERT_SKINS,
                "status" => &[],
                _ => &SKINS,
            };
            let mut list: Vec<String> = built_in.iter().map(|&k| k.to_owned()).collect();
            let mut custom: Vec<String> = fs::read_dir(dir.join("skins").join(name))
                .into_iter()
                .flatten()
                .flatten()
                .filter_map(|e| {
                    e.file_name()
                        .to_str()?
                        .strip_suffix(".css")
                        .map(str::to_owned)
                })
                .filter(|s| config::skin_name_ok(s) && !list.contains(s))
                .collect();
            custom.sort();
            list.extend(custom);
            (name, list)
        })
        .collect()
}
