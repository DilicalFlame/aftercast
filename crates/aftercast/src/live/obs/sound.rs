//! The sound inputs: levels, mute, volume.

use super::*;

impl Controller {
    /// Audio levels are asked of OBS only while a page shows them.
    pub(crate) fn meters(&mut self, on: bool) {
        if !on && let Ok(mut map) = self.obs_levels.lock() {
            map.clear();
        }
        if let ObsLink::Real(tx) = &self.obs {
            let _ = tx.send(Request::Meters(on));
        } else if on && let Ok(mut map) = self.obs_levels.lock() {
            // The fake OBS: a voice and some sound.
            map.extend([("Mic/Aux".into(), -14.0), ("Desktop Audio".into(), -26.0)]);
        }
    }

    /// The audio input typed as `name`, or a notice listing the ones OBS has.
    pub(super) fn audio_named(&mut self, name: &str) -> Option<ac_core::obs::Audio> {
        if self.obs_scenes.is_none() {
            self.notice = Some("OBS is not connected".into());
            return None;
        }
        let found = self.obs_media.audio(name).cloned();
        if found.is_none() {
            let have: Vec<&str> = self
                .obs_media
                .audio
                .iter()
                .map(|a| a.name.as_str())
                .collect();
            self.notice = Some(format!(
                "OBS has no audio named {name:?} (have: {})",
                have.join(", ")
            ));
        }
        found
    }

    /// `:mute`: on, off, or (`None`) the opposite of now.
    pub(crate) fn mute(&mut self, input: &str, on: Option<bool>) {
        if let Some(a) = self.audio_named(input) {
            let muted = on.unwrap_or(!a.muted);
            self.notice = Some(format!(
                "{} {}",
                a.name,
                if muted { "muted" } else { "unmuted" }
            ));
            self.obs_request(Request::Mute {
                input: a.name,
                muted,
            });
        }
    }

    /// `:volume`: dB, within what OBS's mixer allows.
    pub(crate) fn volume(&mut self, input: &str, db: f64) {
        if let Some(a) = self.audio_named(input) {
            let db = db.clamp(-100.0, 26.0);
            self.notice = Some(format!("{} at {db:.1} dB", a.name));
            self.obs_request(Request::Volume { input: a.name, db });
        }
    }
}
