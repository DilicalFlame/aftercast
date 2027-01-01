//! The folder and name OBS records to: ours for a session, its own again after.

use super::*;

/// Reports the snapshot, then forwards events and performs requests until the connection
/// drops (`Err`) or the request channel closes (`Ok`).
/// The record folder aftercast wants, for a session.
#[derive(Default)]
pub(super) struct RecordFolder {
    pub(super) wanted: Option<String>,
}

impl RecordFolder {
    /// Points OBS at the wanted folder, remembering OBS's own the first time.
    pub(super) async fn apply(
        &mut self,
        client: &obws::Client,
        left: &mut Left,
        send: &impl Fn(Update),
    ) {
        let Some(dir) = self.wanted.clone() else {
            return;
        };
        if left.folder.is_none() {
            match client.config().record_directory().await {
                Ok(original) => left.folder = Some(original),
                Err(e) => {
                    send(Update::Failed(format!(
                        "reading the record folder: {}",
                        error_chain(&e)
                    )));
                    return;
                }
            }
        }
        Self::fragment(client, left).await;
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
    pub(super) async fn fragment(client: &obws::Client, left: &mut Left) {
        if left.format.is_some() {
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
                left.format = Some((category.to_owned(), current));
            }
        }
    }
}
