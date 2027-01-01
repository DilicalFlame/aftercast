//! A rehearsal: the pretend YouTube, its chat, and overlays loaded again when saved.

use super::*;

/// Video id of the simulated broadcast in a rehearse.
pub(super) const REHEARSE_VIDEO: &str = "rehearse01";

pub(super) const REHEARSE_FILES: [(&str, &str); 2] = [
    (
        "youtube/videos.list.json",
        include_str!("../../rehearse/youtube/videos.list.json"),
    ),
    (
        "youtube/channels.list.json",
        include_str!("../../rehearse/youtube/channels.list.json"),
    ),
];

pub(super) const REHEARSE_CHAT: &str = include_str!("../../rehearse/chat.jsonl");

/// Fresh rehearse: the simulated YouTube answers and demo chat (kept if edited) in
/// `<home>/rehearse`. Rehearse sessions pile up in the `rehearse` series.
pub(super) fn prepare_rehearse(_home: &Home, _config: &Config, dir: &Path) -> Result<()> {
    // `sessions` and `state.toml` there are from the first rehearse version.
    for old in ["requests", "sessions"] {
        let old = dir.join(old);
        if old.exists() {
            fs::remove_dir_all(&old)?;
        }
    }
    let _ = fs::remove_file(dir.join("state.toml"));
    for (rel, text) in REHEARSE_FILES {
        let path = dir.join(rel);
        fs::create_dir_all(path.parent().expect("has a folder"))?;
        fs::write(path, text)?;
    }
    let chat = dir.join("chat.jsonl");
    if !chat.exists() {
        fs::write(chat, REHEARSE_CHAT)?;
    }
    Ok(())
}

/// Watches `<home>/overlays` so edited overlay files reload in OBS.
pub(super) fn watch_overlays(
    dir: &Path,
    tx: mpsc::UnboundedSender<Msg>,
) -> notify::Result<notify::RecommendedWatcher> {
    fs::create_dir_all(dir).map_err(notify::Error::io)?;
    let mut watcher = notify::recommended_watcher(move |res: notify::Result<notify::Event>| {
        if res.is_ok_and(|e| e.kind.is_modify() || e.kind.is_create() || e.kind.is_remove()) {
            let _ = tx.send(Msg::OverlaysChanged);
        }
    })?;
    watcher.watch(dir, RecursiveMode::Recursive)?;
    Ok(watcher)
}

/// What a rehearse shows for YouTube: an unlisted test broadcast whose stream arrives.
pub(super) fn fake_status(
    now: Timestamp,
    life: &str,
    stream: &str,
    health: Option<&str>,
) -> ac_youtube::LiveStatus {
    ac_youtube::LiveStatus {
        life_cycle: life.into(),
        privacy: Some("unlisted".into()),
        scheduled_start: Some(now.add_secs(600.0)),
        latency: Some("low".into()),
        dvr: Some(true),
        auto_start: Some(false),
        auto_stop: Some(true),
        stream: Some(stream.into()),
        health: health.map(Into::into),
        resolution: (stream == "active").then(|| "1080p".into()),
        frame_rate: (stream == "active").then(|| "60fps".into()),
        issues: Vec::new(),
    }
}

/// A rehearse goes live in a few seconds, with no YouTube behind it.
pub(super) async fn fake_take_live(now: Timestamp, tx: mpsc::UnboundedSender<Msg>) {
    for (wait, life, stream, health) in [
        (1, "ready", "active", Some("noData")),
        (2, "testing", "active", Some("good")),
        (2, "live", "active", Some("good")),
    ] {
        sleep(Duration::from_secs(wait)).await;
        let status = fake_status(now, life, stream, health);
        if tx.send(Msg::YtStatus(Ok(status), None)).is_err() {
            return;
        }
    }
}
