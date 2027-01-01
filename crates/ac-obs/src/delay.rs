//! The delay of the stream, set in OBS and on its sources.

use super::*;

/// `[stream] delay_ms` as OBS applies it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Delay {
    /// 0 to 500 (OBS's Render Delay filter stops at 500 ms).
    pub ms: u32,
    /// Browser sources with these URL prefixes (aftercast's overlays) stay on time.
    pub overlays: Vec<String>,
    /// Scenes switched to at once (privacy); every other switch waits `ms`, so the delayed
    /// picture never shows what was on screen before it.
    pub instant_scenes: Vec<String>,
    /// The audio sync offset aftercast added per input, so a crash is undone next run.
    pub ledger: std::path::PathBuf,
}

/// Whether the last facecam place request failed (so a failure is logged once).
pub(super) static PLACE_FAILING: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

/// Name of the Render Delay filter aftercast adds to video sources.
pub(super) const DELAY_FILTER: &str = "aftercast delay";

impl Delay {
    /// Sets every source's delay to `ms` (0 removes it): a Render Delay filter on video
    /// sources, the audio sync offset on audio ones, minus what aftercast added before.
    pub(super) async fn apply(&self, client: &obws::Client, ms: u32, send: &impl Fn(Update)) {
        if self.ledger.as_os_str().is_empty() {
            return; // never asked for
        }
        if let Err(e) = self.try_apply(client, ms.min(500)).await {
            send(Update::Failed(format!("stream delay: {}", error_chain(&e))));
        }
    }

    pub(super) async fn try_apply(
        &self,
        client: &obws::Client,
        ms: u32,
    ) -> obws::error::Result<()> {
        let mut added: std::collections::BTreeMap<String, i64> =
            std::fs::read_to_string(&self.ledger)
                .ok()
                .and_then(|s| serde_json::from_str(&s).ok())
                .unwrap_or_default();
        let want = i64::from(ms);
        for input in client.inputs().list(None).await? {
            let name = input.id.name.as_str();
            if input.kind == "browser_source" && self.is_overlay(client, name).await {
                continue;
            }
            // Inputs without audio refuse this.
            if let Ok(offset) = client.inputs().audio_sync_offset(name.into()).await {
                let had = added.get(name).copied().unwrap_or(0);
                if had != want {
                    let base = offset.whole_milliseconds() as i64 - had;
                    let to = time::Duration::milliseconds(base + want);
                    client
                        .inputs()
                        .set_audio_sync_offset(name.into(), to)
                        .await?;
                    if want == 0 {
                        added.remove(name);
                    } else {
                        added.insert(name.to_owned(), want);
                    }
                    let json = serde_json::to_string(&added).unwrap_or_default();
                    let _ = std::fs::write(&self.ledger, json);
                }
            }
            if !has_live_video(&input.kind) {
                continue;
            }
            let filters = client.filters();
            let settings = serde_json::json!({ "delay_ms": ms });
            match filters.get(name.into(), DELAY_FILTER).await.ok() {
                Some(_) if ms == 0 => filters.remove(name.into(), DELAY_FILTER).await?,
                Some(f) if f.settings.get("delay_ms") != Some(&settings["delay_ms"]) => {
                    filters
                        .set_settings(obws::requests::filters::SetSettings {
                            source: name.into(),
                            filter: DELAY_FILTER,
                            settings,
                            overlay: Some(true),
                        })
                        .await?;
                }
                None if ms > 0 => {
                    filters
                        .create(obws::requests::filters::Create {
                            source: name.into(),
                            filter: DELAY_FILTER,
                            kind: "gpu_delay",
                            settings: Some(settings),
                        })
                        .await?;
                }
                _ => {}
            }
        }
        Ok(())
    }

    pub(super) async fn is_overlay(&self, client: &obws::Client, name: &str) -> bool {
        #[derive(serde::Deserialize)]
        struct Browser {
            url: Option<String>,
        }
        client
            .inputs()
            .settings::<Browser>(name.into())
            .await
            .ok()
            .and_then(|s| s.settings.url)
            .is_some_and(|u| self.overlays.iter().any(|p| u.starts_with(p.as_str())))
    }
}

/// Sources whose picture moves on its own (cameras, captures, media, other pages) get the
/// Render Delay filter. Audio-only and still sources (images, colors, text) do not: each
/// filter holds up to 500 ms of frames in video memory.
pub(super) fn has_live_video(kind: &str) -> bool {
    const STILL_OR_AUDIO: [&str; 10] = [
        "wasapi",
        "coreaudio",
        "pulse",
        "alsa",
        "jack",
        "sck_audio",
        "image_source",
        "color_source",
        "text_",
        "slideshow",
    ];
    !STILL_OR_AUDIO.iter().any(|p| kind.starts_with(p))
}
