//! One thing asked of OBS with a connection of its own.

use super::*;

/// In studio mode viewers see the scene as it was put on: puts it on as it is now. `cut`
/// without its transition.
pub(super) async fn put_again(client: &obws::Client, cut: bool) -> obws::error::Result<()> {
    let transitions = client.transitions();
    let mut back = None;
    if cut && let (Ok(now), Ok(all)) = (transitions.current().await, transitions.list().await) {
        let cut = all.transitions.iter().find(|t| t.kind == "cut_transition");
        if let Some(cut) = cut.filter(|_| now.kind != "cut_transition") {
            transitions.set_current(&cut.id.name).await?;
            back = Some(now.id.name);
        }
    }
    let scene = client.scenes().current_program_scene().await?.id.name;
    let done = client
        .scenes()
        .set_current_program_scene(scene.as_str())
        .await;
    if let Some(back) = back {
        transitions.set_current(&back).await?;
    }
    done
}

pub(super) async fn collection(client: &obws::Client, name: &str, new: bool) -> Result<(), String> {
    let all = client.scene_collections();
    let done = if new {
        all.create(name).await
    } else {
        all.set_current(name).await
    };
    done.map_err(|e| error_chain(&e))
}

/// Goes to another scene collection, or a new one (the command line).
pub async fn set_collection(target: &Target, name: &str, new: bool) -> Result<(), String> {
    collection(&connect(target).await?, name, new).await
}

/// Studio mode on or off (the command line).
pub async fn set_studio(target: &Target, on: bool) -> Result<(), String> {
    let client = connect(target).await?;
    let done = client.ui().set_studio_mode_enabled(on).await;
    done.map_err(|e| error_chain(&e))
}

/// A window with nothing but the picture (the command line).
pub async fn open_picture(
    target: &Target,
    of: Option<&str>,
    screen: Option<u32>,
) -> Result<(), String> {
    let client = connect(target).await?;
    let done = project(&client, of, screen).await;
    done.map_err(|e| error_chain(&e))
}

/// One change to the scenes, over a connection of its own (the command line).
pub async fn edit_scenes(target: &Target, edit: &ac_core::obs::SceneEdit) -> Result<(), String> {
    let client = connect(target).await?;
    scene_edit(&client, target, edit).await
}

/// Puts a scene on (the command line).
pub async fn set_scene(target: &Target, name: &str) -> Result<(), String> {
    let client = connect(target).await?;
    let done = client.scenes().set_current_program_scene(name).await;
    done.map_err(|e| error_chain(&e))
}
