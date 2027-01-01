//! The folder and name OBS records to: ours for a session, its own again after.

use super::*;

/// Reports the snapshot, then forwards events and performs requests until the connection
/// drops (`Err`) or the request channel closes (`Ok`).
/// The record folder aftercast wants, and the one OBS had before (to put back).
#[derive(Default)]
pub(super) struct RecordFolder {
    pub(super) wanted: Option<String>,
    pub(super) original: Option<String>,
    /// The recording format OBS had (its settings category and value), put back at the end.
    pub(super) format: Option<(&'static str, String)>,
}

impl RecordFolder {
    /// Points OBS at the wanted folder, remembering OBS's own the first time.
    pub(super) async fn apply(&mut self, client: &obws::Client, send: &impl Fn(Update)) {
        let Some(dir) = self.wanted.clone() else {
            return;
        };
        if self.original.is_none() {
            match client.config().record_directory().await {
                Ok(original) => self.original = Some(original),
                Err(e) => {
                    send(Update::Failed(format!(
                        "reading the record folder: {}",
                        error_chain(&e)
                    )));
                    return;
                }
            }
        }
        self.fragment(client).await;
        match client.config().set_record_directory(&dir).await {
            Ok(()) => send(Update::RecordDirectory(dir)),
            Err(e) => send(Update::Failed(format!(
                "recording into {dir}: {} (needs OBS 30.2 or newer)",
                error_chain(&e)
            ))),
        }
    }

    /// Records fragmented mp4: the file plays while it grows, so the app's player can
    /// go back in it. Takes effect with the next recording.
    pub(super) async fn fragment(&mut self, client: &obws::Client) {
        if self.format.is_some() {
            return;
        }
        let profiles = client.profiles();
        let advanced = profiles
            .parameter("Output", "Mode")
            .await
            .ok()
            .and_then(|p| p.value)
            .is_some_and(|m| m == "Advanced");
        let category = if advanced { "AdvOut" } else { "SimpleOutput" };
        let Some(current) = profiles
            .parameter(category, "RecFormat2")
            .await
            .ok()
            .and_then(|p| p.value)
        else {
            return;
        };
        if current != "fragmented_mp4" {
            let set = obws::requests::profiles::SetParameter {
                category,
                name: "RecFormat2",
                value: Some("fragmented_mp4"),
            };
            if profiles.set_parameter(set).await.is_ok() {
                self.format = Some((category, current));
            }
        }
    }

    /// Puts OBS's own folder (and recording format) back.
    pub(super) async fn restore(&mut self, client: &obws::Client) {
        if let Some((category, value)) = self.format.take() {
            let set = obws::requests::profiles::SetParameter {
                category,
                name: "RecFormat2",
                value: Some(&value),
            };
            let _ = client.profiles().set_parameter(set).await;
        }
        if let Some(original) = self.original.take() {
            let _ = client.config().set_record_directory(&original).await;
        }
    }
}
