//! What OBS has: inputs, devices, transitions, levels.

use super::*;

pub(super) async fn transitions(
    client: &obws::Client,
    scenes: &[String],
) -> obws::error::Result<ac_core::obs::Transitions> {
    use ac_core::obs::{OwnTransition, Transition, Transitions};
    let millis = |d: time::Duration| d.whole_milliseconds() as u32;
    let list = client.transitions().list().await?;
    // None is chosen while OBS changes its scene collection.
    let now = client.transitions().current().await.ok();
    let mut own = std::collections::BTreeMap::new();
    for scene in scenes {
        let o = client
            .scenes()
            .transition_override(scene.as_str().into())
            .await?;
        if let Some(name) = o.name {
            let ms = o.duration.map(millis);
            own.insert(scene.clone(), OwnTransition { name, ms });
        }
    }
    Ok(Transitions {
        ms: now.as_ref().and_then(|n| n.duration).map_or(300, millis),
        current: now.map(|n| n.id.name).unwrap_or_default(),
        all: list
            .transitions
            .into_iter()
            .map(|t| Transition {
                name: t.id.name,
                kind: t.kind,
                fixed: t.fixed,
            })
            .collect(),
        own,
    })
}

/// Scenes in OBS's order, every audio input with its mute and volume, and the sources of
/// every scene with their visibility.
pub(super) async fn media(client: &obws::Client, quiet: bool) -> obws::error::Result<Media> {
    let mut scenes = client.scenes().list().await?.scenes;
    // OBS numbers scenes from the bottom of its list; show them top first, as OBS does.
    scenes.sort_by_key(|s| std::cmp::Reverse(s.index));
    let scenes: Vec<String> = scenes.into_iter().map(|s| s.id.name).collect();
    let mut items = Vec::new();
    // Which overlay each Browser source shows, asked once per source.
    let mut overlays: std::collections::HashMap<String, Option<String>> = Default::default();
    for scene in &scenes {
        let mut list = client.scene_items().list(scene.as_str().into()).await?;
        list.sort_by_key(|i| std::cmp::Reverse(i.index));
        for item in list {
            let enabled = client
                .scene_items()
                .enabled(scene.as_str().into(), item.id)
                .await?;
            let overlay = if item.input_kind.as_deref() == Some("browser_source") {
                if !overlays.contains_key(&item.source_name) {
                    let url = client
                        .inputs()
                        .settings::<serde_json::Value>(item.source_name.as_str().into())
                        .await
                        .ok()
                        .and_then(|s| {
                            s.settings["url"]
                                .as_str()
                                .and_then(ac_core::obs::overlay_name)
                        });
                    overlays.insert(item.source_name.clone(), url);
                }
                overlays[&item.source_name].clone()
            } else {
                None
            };
            items.push(Item {
                scene: scene.clone(),
                source: item.source_name,
                id: item.id,
                enabled,
                overlay,
                kind: item.input_kind.unwrap_or_default(),
            });
        }
    }
    let mut audio = Vec::new();
    for input in client.inputs().list(None).await? {
        let name = input.id.name;
        // Inputs without audio refuse GetInputMute.
        let Ok(muted) = client.inputs().muted(name.as_str().into()).await else {
            continue;
        };
        let volume_db = client
            .inputs()
            .volume(name.as_str().into())
            .await
            .map_or(0.0, |v| f64::from(v.db));
        audio.push(Audio {
            name,
            kind: input.kind,
            muted,
            volume_db,
        });
    }
    let mut devices = Vec::new();
    for input in client.inputs().list(None).await? {
        // The setting holding the device, per capture kind.
        let (video, property) = match input.kind.as_str() {
            "dshow_input" => (true, "video_device_id"),
            "av_capture_input" | "macos-avcapture" | "av_capture_input_v2" => (true, "device"),
            "v4l2_input" => (true, "device_id"),
            kind if kind.contains("input_capture") => (false, "device_id"),
            _ => continue,
        };
        let name = input.id.name;
        if let Some(device) = device_name(client, &name, property).await {
            devices.push(ac_core::obs::Device {
                input: name,
                video,
                name: device,
            });
        }
    }
    Ok(Media {
        camera: client.virtual_cam().status().await.unwrap_or(false),
        transitions: transitions(client, &scenes).await?,
        studio: !quiet && client.ui().studio_mode_enabled().await.unwrap_or(false),
        collections: client
            .scene_collections()
            .list()
            .await
            .map(|c| ac_core::obs::Collections {
                all: c.collections,
                current: c.current,
            })
            .unwrap_or_default(),
        scenes,
        audio,
        items,
        devices,
    })
}

/// The name OBS shows for the device `input` uses: the list item matching its setting.
pub(super) async fn device_name(
    client: &obws::Client,
    input: &str,
    property: &str,
) -> Option<String> {
    let settings = client
        .inputs()
        .settings::<serde_json::Value>(input.into())
        .await
        .ok()?
        .settings;
    // Unset means OBS's default device.
    let value = settings
        .get(property)
        .cloned()
        .unwrap_or_else(|| serde_json::Value::String("default".into()));
    let items = client
        .inputs()
        .properties_list_property_items(input.into(), property)
        .await
        .ok()?;
    items
        .into_iter()
        .find(|i| i.value == value)
        .map(|i| i.name)
        .filter(|n| !n.is_empty())
}

/// Adds or removes the high-volume audio meters event from the default subscriptions.
pub(super) async fn subscribe_meters(client: &obws::Client, on: bool) -> obws::error::Result<()> {
    use obws::requests::EventSubscription as E;
    let events = if on {
        E::ALL | E::INPUT_VOLUME_METERS
    } else {
        E::ALL
    };
    client.reidentify(events).await
}
