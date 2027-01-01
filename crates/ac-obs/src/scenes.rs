//! Scenes and their sources: read, edited, copied, and put back in order.

use super::*;

/// A source's settings, filters and the lists its settings pick from. What OBS will not say
/// (a scene has no settings) stays empty.
pub(super) async fn source_detail(client: &obws::Client, name: &str) -> ac_core::obs::SourceDetail {
    use serde_json::Value;
    let mut out = ac_core::obs::SourceDetail {
        source: name.to_owned(),
        ..Default::default()
    };
    if let Ok(s) = client.inputs().settings::<Value>(name.into()).await {
        out.kind = s.kind.clone();
        out.settings = s.settings;
        out.defaults = client
            .inputs()
            .default_settings::<Value>(&s.kind)
            .await
            .unwrap_or_default();
        // Settings that pick from a list: the camera, the monitor, the window, the audio device.
        for prop in [
            "video_device_id",
            "device_id",
            "monitor_id",
            "monitor",
            "window",
        ] {
            if let Ok(list) = client
                .inputs()
                .properties_list_property_items(name.into(), prop)
                .await
            {
                let items = list
                    .into_iter()
                    .filter(|i| i.enabled)
                    .map(|i| (i.name, i.value))
                    .collect();
                out.choices.insert(prop.to_owned(), items);
            }
        }
    }
    if let Ok(list) = client.filters().list(name.into()).await {
        for f in list {
            let defaults = client
                .filters()
                .default_settings::<Value>(&f.kind)
                .await
                .unwrap_or_default();
            out.filters.push(ac_core::obs::FilterDetail {
                name: f.name,
                kind: f.kind,
                enabled: f.enabled,
                index: f.index,
                settings: f.settings,
                defaults,
            });
        }
    }
    out.filter_kinds = client.filters().list_kinds().await.unwrap_or_default();
    out
}

/// Applies an editor change to a source or one of its filters.
pub(super) async fn edit_source(
    client: &obws::Client,
    name: &str,
    e: &ac_core::obs::SourceEdit,
) -> obws::error::Result<()> {
    use obws::requests::filters as f;
    use serde_json::Value;
    if let Some(settings) = &e.settings {
        let set = obws::requests::inputs::SetSettings {
            input: name.into(),
            settings,
            overlay: Some(true),
        };
        client.inputs().set_settings(set).await?;
    }
    let filters = client.filters();
    if let Some(kind) = &e.add_filter {
        let create = f::Create::<Value> {
            source: name.into(),
            filter: &e.filter,
            kind,
            settings: None,
        };
        return filters.create(create).await;
    }
    if e.filter.is_empty() {
        return Ok(());
    }
    if e.filter_remove {
        return filters.remove(name.into(), &e.filter).await;
    }
    if let Some(enabled) = e.filter_enabled {
        filters
            .set_enabled(f::SetEnabled {
                source: name.into(),
                filter: &e.filter,
                enabled,
            })
            .await?;
    }
    if let Some(index) = e.filter_index {
        filters
            .set_index(f::SetIndex {
                source: name.into(),
                filter: &e.filter,
                index,
            })
            .await?;
    }
    if let Some(settings) = &e.filter_settings {
        let set = f::SetSettings {
            source: name.into(),
            filter: &e.filter,
            settings,
            overlay: Some(true),
        };
        filters.set_settings(set).await?;
    }
    if let Some(new_name) = &e.filter_rename {
        filters
            .set_name(f::SetName {
                source: name.into(),
                filter: &e.filter,
                new_name,
            })
            .await?;
    }
    Ok(())
}

/// The sources of a scene with their places on OBS's canvas.
pub(super) async fn scene_detail(
    client: &obws::Client,
    scene: &str,
) -> obws::error::Result<ac_core::obs::SceneDetail> {
    // One round trip for all of it: the requests share the connection, and this is asked every
    // second and after each edit, ahead of whatever the editor sends next (an eye toggle).
    let items = client.scene_items();
    let inputs = client.inputs();
    let config = client.config();
    let (video, list, kinds) = futures_util::future::join3(
        config.video_settings(),
        items.list(scene.into()),
        inputs.list_kinds(false),
    )
    .await;
    let video = video?;
    let rows = futures_util::future::try_join_all(list?.into_iter().map(|it| async {
        let (t, enabled, locked, blend) = futures_util::future::try_join4(
            items.transform(scene.into(), it.id),
            items.enabled(scene.into(), it.id),
            items.locked(scene.into(), it.id),
            items.blend_mode(scene.into(), it.id),
        )
        .await?;
        Ok::<_, obws::error::Error>((it, t, enabled, locked, blend))
    }))
    .await?;
    let mut out = Vec::new();
    for (it, t, enabled, locked, blend) in rows {
        let kind = match (it.is_group, it.input_kind) {
            (Some(true), _) => "group".to_owned(),
            (_, Some(kind)) => kind,
            _ => "scene".to_owned(),
        };
        out.push(ac_core::obs::ItemDetail {
            id: it.id,
            source: it.source_name,
            kind,
            enabled,
            locked,
            index: it.index,
            x: t.position_x,
            y: t.position_y,
            width: t.width,
            height: t.height,
            scale_x: t.scale_x,
            scale_y: t.scale_y,
            rotation: t.rotation,
            source_w: t.source_width,
            source_h: t.source_height,
            alignment: u8::from(t.alignment),
            bounds: t.bounds_type != obws::common::BoundsType::None,
            bounds_w: t.bounds_width,
            bounds_h: t.bounds_height,
            crop: [t.crop_left, t.crop_right, t.crop_top, t.crop_bottom],
            blend: blend_name(blend),
        });
    }
    Ok(ac_core::obs::SceneDetail {
        scene: scene.to_owned(),
        canvas: [video.base_width as f32, video.base_height as f32],
        items: out,
        input_kinds: kinds.unwrap_or_default(),
    })
}

/// OBS's `OBS_BLEND_NORMAL` is our `normal`.
pub(super) fn blend_name(mode: obws::common::BlendMode) -> String {
    let name = serde_json::to_value(mode).unwrap_or_default();
    let name = name.as_str().unwrap_or("OBS_BLEND_NORMAL");
    name.trim_start_matches("OBS_BLEND_").to_lowercase()
}

pub(super) fn blend_mode(name: &str) -> Option<obws::common::BlendMode> {
    serde_json::from_value(format!("OBS_BLEND_{}", name.to_uppercase()).into()).ok()
}

/// Changes the scenes, or how they come on.
pub(super) async fn scene_edit(
    client: &obws::Client,
    target: &Target,
    edit: &ac_core::obs::SceneEdit,
) -> Result<(), String> {
    use ac_core::obs::SceneEdit as E;
    let scenes = client.scenes();
    let millis = |ms: &u32| time::Duration::milliseconds((*ms).clamp(50, 20_000).into());
    let (what, done) = match edit {
        E::New { name } => ("making", scenes.create(name).await.map(|_| ())),
        E::Copy { scene, name } => ("copying", copy_scene(client, scene, name).await),
        E::Rename { scene, name } => (
            "renaming",
            scenes.set_name(scene.as_str().into(), name).await,
        ),
        E::Remove { scene, .. } => ("deleting", scenes.remove(scene.as_str().into()).await),
        E::Transition {
            scene: Some(scene),
            name: None,
            ..
        } => {
            return clear_transition(target, scene)
                .await
                .map_err(|e| format!("the transition of {scene:?}: {e}"));
        }
        E::Transition {
            scene: Some(scene),
            name: Some(name),
            ms,
        } => {
            let set = obws::requests::scenes::SetTransitionOverride {
                scene: scene.as_str().into(),
                transition: Some(name),
                duration: ms.as_ref().map(millis),
            };
            (
                "the transition of",
                scenes.set_transition_override(set).await,
            )
        }
        E::Transition {
            scene: None,
            name,
            ms,
        } => {
            let transitions = client.transitions();
            let mut done = Ok(());
            if let Some(name) = name {
                done = transitions.set_current(name).await;
            }
            if let (Ok(()), Some(ms)) = (&done, ms) {
                done = transitions.set_current_duration(millis(ms)).await;
            }
            ("the transition of", done)
        }
    };
    let of = match edit {
        E::New { name } => name,
        E::Copy { scene, .. } | E::Rename { scene, .. } | E::Remove { scene, .. } => scene,
        E::Transition { scene, .. } => scene.as_deref().unwrap_or("every scene"),
    };
    done.map_err(|e| format!("{what} {of:?}: {}", error_chain(&e)))
}

/// A new scene with everything `scene` has: the same sources in the same places, its filters
/// and its transition. One that cannot be finished is taken away again.
pub(super) async fn copy_scene(
    client: &obws::Client,
    scene: &str,
    name: &str,
) -> obws::error::Result<()> {
    client.scenes().create(name).await?;
    let done = fill_scene(client, scene, name).await;
    if done.is_err() {
        let _ = client.scenes().remove(name.into()).await;
    }
    done
}

pub(super) async fn fill_scene(
    client: &obws::Client,
    from: &str,
    to: &str,
) -> obws::error::Result<()> {
    use obws::requests::{filters, scene_items as r, scenes};
    let items = client.scene_items();
    let mut list = items.list(from.into()).await?;
    list.sort_by_key(|i| i.index); // each new one lands in front
    for item in list {
        let blend = items.blend_mode(from.into(), item.id).await?;
        let locked = items.locked(from.into(), item.id).await?;
        let dup = r::Duplicate {
            scene: from.into(),
            item_id: item.id,
            destination: Some(to.into()),
        };
        let item_id = items.duplicate(dup).await?;
        items
            .set_blend_mode(r::SetBlendMode {
                scene: to.into(),
                item_id,
                mode: blend,
            })
            .await?;
        if locked {
            let set = r::SetLocked {
                scene: to.into(),
                item_id,
                locked,
            };
            items.set_locked(set).await?;
        }
    }
    for f in client.filters().list(from.into()).await? {
        let create = filters::Create {
            source: to.into(),
            filter: &f.name,
            kind: &f.kind,
            settings: Some(&f.settings),
        };
        client.filters().create(create).await?;
        if !f.enabled {
            let set = filters::SetEnabled {
                source: to.into(),
                filter: &f.name,
                enabled: false,
            };
            client.filters().set_enabled(set).await?;
        }
    }
    let own = client.scenes().transition_override(from.into()).await?;
    if own.name.is_some() {
        let set = scenes::SetTransitionOverride {
            scene: to.into(),
            transition: own.name.as_deref(),
            duration: own.duration,
        };
        client.scenes().set_transition_override(set).await?;
    }
    Ok(())
}

/// Applies an editor change to a source of a scene.
pub(super) async fn edit_item(
    client: &obws::Client,
    scene: &str,
    id: i64,
    e: &ac_core::obs::ItemEdit,
) -> obws::error::Result<()> {
    use obws::requests::scene_items as r;
    let items = client.scene_items();
    if e.remove {
        return items.remove(scene.into(), id).await;
    }
    if e.duplicate {
        let dup = r::Duplicate {
            scene: scene.into(),
            item_id: id,
            destination: e.to.as_deref().map(Into::into),
        };
        items.duplicate(dup).await?;
        return Ok(());
    }
    if let Some(enabled) = e.enabled {
        items
            .set_enabled(r::SetEnabled {
                scene: scene.into(),
                item_id: id,
                enabled,
            })
            .await?;
    }
    if let Some(locked) = e.locked {
        items
            .set_locked(r::SetLocked {
                scene: scene.into(),
                item_id: id,
                locked,
            })
            .await?;
    }
    if let Some(index) = e.index {
        items
            .set_index(r::SetIndex {
                scene: scene.into(),
                item_id: id,
                index,
            })
            .await?;
    }
    if let Some(mode) = e.blend.as_deref().and_then(blend_mode) {
        items
            .set_blend_mode(r::SetBlendMode {
                scene: scene.into(),
                item_id: id,
                mode,
            })
            .await?;
    }
    let transform = r::SceneItemTransform {
        position: (e.x.is_some() || e.y.is_some()).then_some(r::Position { x: e.x, y: e.y }),
        rotation: e.rotation,
        scale: (e.scale_x.is_some() || e.scale_y.is_some()).then_some(r::Scale {
            x: e.scale_x,
            y: e.scale_y,
        }),
        alignment: None,
        bounds: (e.bounds_w.is_some() || e.bounds_h.is_some()).then_some(r::Bounds {
            width: e.bounds_w,
            height: e.bounds_h,
            ..Default::default()
        }),
        crop: e.crop.map(|c| r::Crop {
            left: Some(c[0]),
            right: Some(c[1]),
            top: Some(c[2]),
            bottom: Some(c[3]),
        }),
    };
    if e.x.is_some()
        || e.y.is_some()
        || e.rotation.is_some()
        || e.scale_x.is_some()
        || e.scale_y.is_some()
        || e.bounds_w.is_some()
        || e.bounds_h.is_some()
        || e.crop.is_some()
    {
        items
            .set_transform(r::SetTransform {
                scene: scene.into(),
                item_id: id,
                transform,
            })
            .await?;
    }
    if let Some(name) = &e.name {
        client
            .inputs()
            .set_name(e.source.as_str().into(), name)
            .await?;
    }
    Ok(())
}

/// Stacks aftercast's overlay sources (Browser sources whose URL starts with one of
/// `prefixes`) in every scene in `order` (overlay names, frontmost first), in the slots
/// they already hold: every other source keeps its place.
pub(super) async fn overlay_order(
    client: &obws::Client,
    prefixes: &[String],
    order: &[String],
) -> obws::error::Result<()> {
    #[derive(serde::Deserialize)]
    struct Browser {
        url: Option<String>,
    }
    // Input name to rank (0 is frontmost).
    let mut rank = std::collections::HashMap::new();
    for input in client.inputs().list(Some("browser_source")).await? {
        let name = input.id.name;
        let url = client
            .inputs()
            .settings::<Browser>(name.as_str().into())
            .await?
            .settings
            .url;
        let overlay = url.and_then(|u| {
            let rest = prefixes.iter().find_map(|p| u.strip_prefix(p.as_str()))?;
            Some(
                rest.split(['?', '#', '/'])
                    .next()
                    .unwrap_or_default()
                    .to_owned(),
            )
        });
        if let Some(r) = overlay.and_then(|o| order.iter().position(|n| *n == o)) {
            rank.insert(name, r);
        }
    }
    if rank.is_empty() {
        return Ok(());
    }
    for scene in client.scenes().list().await?.scenes {
        let id = scene.id.name.as_str();
        let mut items = client.scene_items().list(id.into()).await?;
        items.sort_by_key(|i| i.index); // bottom first
        let slots: Vec<usize> = (0..items.len())
            .filter(|&i| rank.contains_key(&items[i].source_name))
            .collect();
        if slots.len() < 2 {
            continue;
        }
        let mut overlays: Vec<_> = slots.iter().map(|&i| items[i].clone()).collect();
        overlays.sort_by_key(|i| std::cmp::Reverse(rank[&i.source_name])); // back first
        let mut want = items.clone();
        for (&slot, item) in slots.iter().zip(overlays) {
            want[slot] = item;
        }
        // Bottom up: moving an item down only shifts the ones not placed yet.
        let mut now: Vec<i64> = items.iter().map(|i| i.id).collect();
        for (index, item) in want.iter().enumerate() {
            if now[index] == item.id {
                continue;
            }
            let from = now.iter().position(|&i| i == item.id).expect("same items");
            let set = obws::requests::scene_items::SetIndex {
                scene: id.into(),
                item_id: item.id,
                index: index as u32,
            };
            client.scene_items().set_index(set).await?;
            let moved = now.remove(from);
            now.insert(index, moved);
        }
    }
    Ok(())
}
