//! What aftercast changed in OBS for as long as it runs. It is kept in a file too: after a crash
//! the next one, or the keeper of OBS, puts it back.

use std::path::{Path, PathBuf};

use super::*;

#[derive(Debug, Clone, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub(super) struct Left {
    /// The record folder OBS had.
    pub(super) folder: Option<String>,
    /// The recording format OBS had: its settings category and value.
    pub(super) format: Option<(String, String)>,
    /// The transition OBS used before `Request::PrivacyCut` switched it to a cut.
    pub(super) transition: Option<String>,
    /// The camera that is hidden while the pointer is over it: its scene and item.
    pub(super) hidden: Option<(String, i64)>,
    /// The Virtual Camera that runs was started by aftercast.
    pub(super) camera: bool,
    /// Studio mode is on for [`Request::Ready`] only.
    pub(super) quiet: bool,
}

/// The file it is kept in.
pub(super) struct Kept {
    path: PathBuf,
    last: Left,
}

impl Kept {
    pub(super) fn open(path: &Path) -> (Self, Left) {
        let left: Left = std::fs::read_to_string(path)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();
        let kept = Self {
            path: path.to_path_buf(),
            last: left.clone(),
        };
        (kept, left)
    }

    /// Writes it when it changed; there is no file when nothing is to be put back.
    pub(super) fn keep(&mut self, left: &Left) {
        if *left == self.last {
            return;
        }
        let done = if *left == Left::default() {
            std::fs::remove_file(&self.path).map_err(|e| e.to_string())
        } else {
            let text = serde_json::to_string(left).expect("plain data");
            ac_core::write_atomic(&self.path, text).map_err(|e| e.to_string())
        };
        if let Err(e) = done {
            tracing::warn!("{}: {e}", self.path.display());
        }
        self.last.clone_from(left);
    }
}

impl Left {
    /// What belongs to one connection only: whoever needs it asks for it again.
    pub(super) async fn settle(&mut self, client: &obws::Client) {
        if let Some((scene, id)) = self.hidden.take() {
            let set = obws::requests::scene_items::SetEnabled {
                scene: scene.as_str().into(),
                item_id: id,
                enabled: true,
            };
            let _ = client.scene_items().set_enabled(set).await;
        }
        if let Some(name) = self.transition.take() {
            let _ = client.transitions().set_current(&name).await;
        }
        let _ = get_ready(client, None, &mut self.quiet).await;
        // OBS was opened anew since: the one that runs now is not ours.
        self.camera &= client.virtual_cam().status().await.unwrap_or(true);
    }

    /// Everything. What OBS refuses now is left for the next time.
    pub(super) async fn put_back(&mut self, client: &obws::Client) {
        self.settle(client).await;
        if let Some((category, value)) = &self.format {
            let set = obws::requests::profiles::SetParameter {
                category,
                name: "RecFormat2",
                value: Some(value),
            };
            if client.profiles().set_parameter(set).await.is_ok() {
                self.format = None;
            }
        }
        if let Some(folder) = &self.folder
            && client.config().set_record_directory(folder).await.is_ok()
        {
            self.folder = None;
        }
        if self.camera && client.virtual_cam().stop().await.is_ok() {
            self.camera = false;
        }
    }
}

/// Whether OBS has nothing to do. If so it is first made as it was before aftercast, from the
/// file `left`: for when the aftercast that changed it is gone.
pub async fn at_rest(target: &Target, left: &Path, delay: &Delay) -> Result<bool, String> {
    let client = connect(target).await?;
    let on = client.streaming().status().await;
    let on = on.map_err(|e| error_chain(&e))?.active;
    let recorded = client.recording().status().await;
    let recorded = recorded.map_err(|e| error_chain(&e))?.active;
    if on || recorded || client.replay_buffer().status().await.unwrap_or(false) {
        return Ok(false);
    }
    let (mut kept, mut left) = Kept::open(left);
    left.put_back(&client).await;
    kept.keep(&left);
    delay.apply(&client, 0, &|_| {}).await;
    // The owner's own, in a call perhaps.
    Ok(!client.virtual_cam().status().await.unwrap_or(false))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_was_changed_outlives_a_crash() {
        let path = std::env::temp_dir().join(format!("ac-left-{}.json", std::process::id()));
        let (mut kept, mut left) = Kept::open(&path);
        assert_eq!(left, Left::default());
        left.folder = Some("D:/mine".into());
        left.format = Some(("SimpleOutput".into(), "mkv".into()));
        kept.keep(&left);
        drop(kept); // no goodbye
        let (mut kept, again) = Kept::open(&path);
        assert_eq!(again, left);
        kept.keep(&Left::default());
        assert!(!path.exists());
    }
}
