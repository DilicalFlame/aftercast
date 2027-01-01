//! What OBS shows, over a connection of its own: many pictures a second of a scene that is edited,
//! or one as large as it is, without the requests of the session waiting for them.

use std::sync::Arc;

use obws::requests::ui::{Location, OpenSourceProjector, OpenVideoMixProjector, VideoMixType};
use tokio::sync::Mutex;

use super::*;

/// A screen of this computer, as OBS counts them.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Screen {
    pub index: u32,
    pub name: String,
    pub width: u16,
    pub height: u16,
}

pub struct Eye {
    target: Target,
    client: Mutex<Option<Arc<obws::Client>>>,
}

impl Eye {
    pub fn new(target: Target) -> Self {
        Self {
            target,
            client: Mutex::default(),
        }
    }

    async fn client(&self) -> Result<Arc<obws::Client>, String> {
        let mut client = self.client.lock().await;
        if let Some(c) = &*client {
            return Ok(c.clone());
        }
        let new = Arc::new(connect(&self.target).await?);
        *client = Some(new.clone());
        Ok(new)
    }

    /// After a failure the next one connects anew: OBS may have been closed in between.
    async fn told<T>(&self, done: obws::error::Result<T>) -> Result<T, String> {
        if done.is_err() {
            *self.client.lock().await = None;
        }
        done.map_err(|e| error_chain(&e))
    }

    /// A picture of a scene or a source: a JPEG `width` pixels wide, or without one a PNG as
    /// large as it is.
    pub async fn look(&self, of: &str, width: Option<u32>) -> Result<Vec<u8>, String> {
        let client = self.client().await?;
        let shot = obws::requests::sources::TakeScreenshot {
            source: of.into(),
            format: if width.is_some() { "jpg" } else { "png" },
            width,
            height: None,
            compression_quality: width.map(|_| 75),
        };
        let done = self
            .told(client.sources().take_screenshot(shot).await)
            .await;
        let image = done.map_err(|e| match e.contains("ResourceNotFound") {
            true => format!("OBS has no scene or source called {of:?}"),
            false => e,
        })?;
        bytes_of(&image).ok_or_else(|| "OBS gave no picture".into())
    }

    pub async fn screens(&self) -> Result<Vec<Screen>, String> {
        let client = self.client().await?;
        let all = self.told(client.ui().list_monitors().await).await?;
        Ok(all
            .into_iter()
            .map(|m| Screen {
                index: m.index,
                name: m.name,
                width: m.size.width,
                height: m.size.height,
            })
            .collect())
    }
}

/// What is in a `data:image/...;base64,...` address.
fn bytes_of(image: &str) -> Option<Vec<u8>> {
    use base64::Engine;
    let (_, text) = image.split_once("base64,")?;
    base64::engine::general_purpose::STANDARD
        .decode(text.trim())
        .ok()
}

/// A window of OBS with nothing but the picture in it: of a scene or a source, or without one of
/// what viewers see. It fills `screen`, or is a window of its own.
pub(super) async fn project(
    client: &obws::Client,
    of: Option<&str>,
    screen: Option<u32>,
) -> obws::error::Result<()> {
    let index = screen.and_then(|i| i32::try_from(i).ok()).unwrap_or(-1);
    let location = Some(Location::MonitorIndex(index));
    match of {
        Some(of) => {
            let source = of.into();
            let open = OpenSourceProjector { source, location };
            client.ui().open_source_projector(open).await
        }
        None => {
            let r#type = VideoMixType::Program;
            let open = OpenVideoMixProjector { r#type, location };
            client.ui().open_video_mix_projector(open).await
        }
    }
}

/// Has OBS run what is in `scene` while another is on: it does so for the scene its studio mode
/// gets ready. `quiet` is whether that mode is on for this only; one of the owner's stays.
pub(super) async fn get_ready(
    client: &obws::Client,
    scene: Option<&str>,
    quiet: &mut bool,
) -> obws::error::Result<()> {
    let Some(scene) = scene else {
        if *quiet {
            client.ui().set_studio_mode_enabled(false).await?;
            *quiet = false;
        }
        return Ok(());
    };
    if !*quiet && !client.ui().studio_mode_enabled().await? {
        *quiet = true;
        if let Err(e) = client.ui().set_studio_mode_enabled(true).await {
            *quiet = false;
            return Err(e);
        }
    }
    client.scenes().set_current_preview_scene(scene).await
}

#[cfg(test)]
mod tests {
    use super::bytes_of;

    #[test]
    fn a_picture_is_read_out_of_its_address() {
        assert_eq!(
            bytes_of("data:image/png;base64,aGk=\n").unwrap(),
            b"hi".to_vec()
        );
        assert_eq!(bytes_of("aGk="), None);
    }
}
