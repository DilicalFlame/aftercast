//! The outline of the stream so far, and the takes of a recording.

use super::*;

/// Seconds into the video for wall time `t`: the recording (pauses left out) for a
/// recording, the VOD for a stream.
pub(super) fn video_t(view: &View, t: Timestamp) -> Option<f64> {
    let anchors = &view.meta.anchors;
    if local(view) {
        ac_core::time::rec_t(&anchors.recordings, t)
    } else {
        anchors
            .yt_actual_start
            .map(|start| vod_t(t, start, anchors.vod_offset_ms))
    }
}

/// A recording's outline: `outline.md` next to the README, one planned chapter a line
/// (`#` lines are comments, list marks are dropped).
pub(super) fn outline_path(view: &View) -> std::path::PathBuf {
    view.readme.with_file_name("outline.md")
}

pub(super) fn outline(view: &View) -> Vec<String> {
    std::fs::read_to_string(outline_path(view))
        .unwrap_or_default()
        .lines()
        .map(|l| {
            l.trim()
                .trim_start_matches(['-', '*', '+'])
                .trim_start_matches(|c: char| c.is_ascii_digit())
                .trim_start_matches(['.', ')'])
                .trim()
        })
        // How long it is planned to take is for the app.
        .map(|l| match l.rsplit_once(" (") {
            Some((title, len)) if len.ends_with(" min)") => title,
            _ => l,
        })
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(str::to_owned)
        .collect()
}

/// A recording's Takes pane: (time in the recording, icon, color, text), oldest first.
pub(super) fn takes(view: &View) -> Vec<(String, &'static str, Color, String)> {
    let long = view.rec_s >= 3600.0;
    let ts =
        |t: Timestamp| video_t(view, t).map_or_else(|| "--:--".into(), |s| chapter_ts(s, long));
    let s = &view.state;
    let mut all: Vec<(Timestamp, &'static str, Color, String)> = s
        .marks
        .iter()
        .map(|(t, label)| {
            (
                *t,
                "★",
                WARN,
                label.clone().unwrap_or_else(|| "good moment".into()),
            )
        })
        .chain(
            s.notes
                .iter()
                .map(|(t, text)| (*t, "✎", MUTED, text.clone())),
        )
        .chain(s.retakes.iter().map(|(from, to)| {
            let len = to.secs_since(*from);
            (*from, "✂", ACCENT, format!("bad take, {len:.0} s cut"))
        }))
        .collect();
    all.sort_by_key(|a| a.0);
    all.into_iter()
        .map(|(t, icon, color, text)| (ts(t), icon, color, text))
        .collect()
}
