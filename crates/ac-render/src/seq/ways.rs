//! The ways one picture comes in after another, and the filters that make them.

/// A transition as ffmpeg's xfade names it, and its usual length.
pub fn transition(name: &str) -> Option<(&'static str, f64)> {
    let mut parts = name.split_whitespace();
    let kind = parts.next()?;
    let len: Option<f64> = parts.next().and_then(|l| l.parse().ok());
    let (x, d) = match kind {
        "cut" | "match" => return None,
        // A whip: a fast push, blurred along its way while it moves (see `whip_blur`).
        "whip-left" => ("whipleft", 0.3),
        "whip-right" => ("whipright", 0.3),
        "whip-up" => ("whipup", 0.3),
        "whip-down" => ("whipdown", 0.3),
        "push-left" => ("slideleft", 0.6),
        "push-right" => ("slideright", 0.6),
        "push-up" => ("slideup", 0.6),
        "push-down" => ("slidedown", 0.6),
        "cover-left" => ("coverleft", 0.6),
        "cover-right" => ("coverright", 0.6),
        "reveal-left" => ("revealleft", 0.6),
        "reveal-right" => ("revealright", 0.6),
        "wipe-left" => ("wipeleft", 0.5),
        "wipe-right" => ("wiperight", 0.5),
        "zoom" => ("zoomin", 0.5),
        "flash" => ("fadewhite", 0.4),
        "dip" => ("fadeblack", 0.6),
        "iris" => ("circleopen", 0.6),
        "blur" => ("hblur", 0.5),
        "slice" => ("hlslice", 0.5),
        "dissolve" => ("fade", 0.6),
        _ => return None,
    };
    Some((x, len.unwrap_or(d).clamp(0.05, 3.0)))
}

/// A whip is xfade's slide, with the picture smeared along the way it moves while it does.
pub(super) fn whip_blur(x: &str, d: f64) -> Option<(String, String)> {
    let dir = x.strip_prefix("whip")?;
    let blur = if matches!(dir, "left" | "right") {
        "sizeX=40:sizeY=1"
    } else {
        "sizeX=1:sizeY=40"
    };
    Some((
        format!("slide{dir}"),
        format!(",avgblur={blur}:enable='lt(t,{d:.4})'"),
    ))
}

/// The names [`transition`] knows, for whoever picks one.
pub const TRANSITIONS: &[&str] = &[
    "cut",
    "match",
    "whip-left",
    "whip-right",
    "whip-up",
    "whip-down",
    "push-left",
    "push-right",
    "push-up",
    "push-down",
    "cover-left",
    "cover-right",
    "reveal-left",
    "reveal-right",
    "wipe-left",
    "wipe-right",
    "zoom",
    "flash",
    "dip",
    "iris",
    "blur",
    "slice",
    "dissolve",
];
