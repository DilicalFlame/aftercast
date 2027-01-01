//! The scenes of OBS as aftercast keeps track of them: what each is for (`[obs.scenes]`), the
//! order they are listed in, and `aftercast scene`.

use std::io::IsTerminal;
use std::path::{Path, PathBuf};
use std::time::Duration;

use ac_core::obs::SceneEdit;
use ac_core::{Config, Home, config, exit};

use crate::cli::SceneAction;
use crate::error::{AppError, Result};

fn order_file(home: &Home) -> PathBuf {
    home.join("overlays/scenes.json")
}

fn order(home: &Home) -> Vec<String> {
    std::fs::read_to_string(order_file(home))
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default()
}

/// `scenes` in the order chosen here; new ones come last, as in OBS.
pub(crate) fn ordered(home: &Home, mut scenes: Vec<String>) -> Vec<String> {
    let order = order(home);
    scenes.sort_by_key(|s| order.iter().position(|o| o == s).unwrap_or(usize::MAX));
    scenes
}

pub(crate) fn save_order(home: &Home, order: &[String]) -> std::io::Result<()> {
    let path = order_file(home);
    std::fs::create_dir_all(path.parent().expect("has one"))?;
    std::fs::write(path, serde_json::to_string(order)?)
}

/// The place in the order and the editor's folders stay with a scene that has another name.
pub(crate) fn rename_kept(home: &Home, from: &str, to: &str) {
    let mut names = order(home);
    if let Some(name) = names.iter_mut().find(|n| *n == from) {
        *name = to.to_owned();
        if let Err(e) = save_order(home, &names) {
            tracing::warn!("the order of the scenes: {e}");
        }
    }
    let path = home.join("overlays/layers.json");
    let Some(mut doc) = std::fs::read_to_string(&path)
        .ok()
        .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
    else {
        return;
    };
    if let Some(folders) = doc["folders"].as_object_mut()
        && let Some(own) = folders.remove(from)
    {
        folders.insert(to.to_owned(), own);
        if let Err(e) = std::fs::write(&path, doc.to_string()) {
            tracing::warn!("the folders of {to:?}: {e}");
        }
    }
}

/// What `from` is for, `to` is for from now on.
pub(crate) fn hand_over(path: &Path, config: &Config, from: &str, to: &str) -> ac_core::Result<()> {
    let roles = config.obs.scenes.roles(from);
    let text = || Some(config::Value::Text(to.to_owned()));
    config::set_values(path, roles.into_iter().map(|(key, _)| (key, text())))
}

/// Whether `scene` may be deleted, else why not.
pub(crate) fn may_go(
    config: &Config,
    scenes: &[String],
    scene: &str,
    instead: Option<&str>,
    airing: bool,
) -> Result<(), String> {
    if !scenes.iter().any(|s| s == scene) {
        return Err(format!("OBS has no scene {scene:?}"));
    }
    if scenes.len() < 2 {
        return Err("the last scene cannot be deleted".into());
    }
    if airing {
        return Err(format!(
            "{scene:?} is on now and cannot be deleted: put another scene on first"
        ));
    }
    match instead {
        Some(i) if i == scene || !scenes.iter().any(|s| s == i) => {
            Err(format!("{i:?} cannot take its place: no such other scene"))
        }
        Some(_) => Ok(()),
        None => match config.obs.scenes.roles(scene).as_slice() {
            [] => Ok(()),
            roles => {
                let words: Vec<_> = roles.iter().map(|(_, word)| *word).collect();
                Err(format!(
                    "{scene:?} cannot be deleted: it is your {} scene. Choose which takes its place",
                    words.join(" and ")
                ))
            }
        },
    }
}

/// `aftercast scene`: over a connection of its own, so it works with nothing else running. A
/// session that runs hears of each change from OBS.
pub(crate) fn run(home: &Home, config_path: &Path, action: SceneAction) -> Result<u8> {
    crate::runtime()?.block_on(go(home, config_path, action))
}

async fn go(home: &Home, config_path: &Path, action: SceneAction) -> Result<u8> {
    let config = Config::load(config_path)?;
    let usage = |e: String| AppError::Usage(e);
    let password = crate::secret::resolve(&config.obs.password).unwrap_or(None);
    let target = ac_obs::Target::parse(&config.obs.url, password).map_err(usage)?;
    let snap = tokio::time::timeout(Duration::from_secs(5), ac_obs::probe(&target))
        .await
        .unwrap_or_else(|_| Err("timed out".into()))
        .map_err(|e| usage(format!("OBS does not answer: {e}")))?;
    let scenes = ordered(home, snap.scenes);
    let now = &snap.media.transitions;
    // Typed names match case-insensitively.
    let known = |name: &str| {
        let found = scenes.iter().find(|s| s.eq_ignore_ascii_case(name));
        found.cloned().ok_or_else(|| {
            AppError::Usage(format!(
                "OBS has no scene {name:?}: it has {}",
                scenes.join(", ")
            ))
        })
    };
    let edit = match action {
        SceneAction::List { json } => {
            let scene = |s: &String| {
                let roles: Vec<_> = config.obs.scenes.roles(s).iter().map(|(_, w)| *w).collect();
                (roles, now.own.get(s), snap.scene.as_ref() == Some(s))
            };
            if json {
                let all: Vec<_> = scenes
                    .iter()
                    .map(|s| {
                        let (roles, own, on) = scene(s);
                        let sources = snap.media.sources_in(s).count();
                        serde_json::json!({ "name": s, "on": on, "for": roles, "transition": own, "sources": sources })
                    })
                    .collect();
                println!("{}", serde_json::to_string_pretty(&all).unwrap_or_default());
                return Ok(exit::OK);
            }
            let wide = scenes.iter().map(|s| s.chars().count()).max().unwrap_or(0);
            for s in &scenes {
                let (roles, own, on) = scene(s);
                let star = if on { "*" } else { " " };
                let own = own.map(|o| o.name.as_str()).unwrap_or_default();
                let line = format!("{star} {s:<wide$}  {:<18} {own}", roles.join(", "));
                println!("{}", line.trim_end());
            }
            return Ok(exit::OK);
        }
        SceneAction::Show { scene } => {
            let scene = known(&scene)?;
            ac_obs::set_scene(&target, &scene).await.map_err(usage)?;
            println!("{scene} is on");
            return Ok(exit::OK);
        }
        SceneAction::Studio { to } => {
            if let Some(to) = &to {
                let set = ac_obs::set_studio(&target, to == "on").await;
                set.map_err(usage)?;
            }
            let on = to.map_or(snap.media.studio, |to| to == "on");
            println!("studio mode is {}", if on { "on" } else { "off" });
            return Ok(exit::OK);
        }
        SceneAction::Picture { file, of } => {
            let of = of
                .or(snap.scene)
                .ok_or_else(|| usage("no scene is on".into()))?;
            let bytes = ac_obs::Eye::new(target).look(&of, None).await;
            std::fs::write(&file, bytes.map_err(usage)?)
                .map_err(|e| usage(format!("{}: {e}", file.display())))?;
            println!("{of} is in {}", file.display());
            return Ok(exit::OK);
        }
        SceneAction::Project {
            of,
            screen,
            screens,
        } => {
            let all = ac_obs::Eye::new(target.clone()).screens().await;
            let all = all.map_err(usage)?;
            if screens {
                for s in &all {
                    println!("{} {}, {} x {}", s.index, s.name, s.width, s.height);
                }
                return Ok(exit::OK);
            }
            if let Some(n) = screen
                && !all.iter().any(|s| s.index == n)
            {
                return Err(usage(format!("there is no screen {n}: see --screens")));
            }
            let open = ac_obs::open_picture(&target, of.as_deref(), screen).await;
            open.map_err(usage)?;
            println!("open, Esc closes it");
            return Ok(exit::OK);
        }
        SceneAction::Collection { name: None, .. } => {
            let c = &snap.media.collections;
            for name in &c.all {
                println!("{} {name}", if *name == c.current { "*" } else { " " });
            }
            return Ok(exit::OK);
        }
        SceneAction::Collection {
            name: Some(name),
            new,
        } => {
            if snap.stream.active || snap.record.active {
                return Err(usage(
                    "every scene changes with the collection: stop the stream or the recording first"
                        .into(),
                ));
            }
            let all = &snap.media.collections.all;
            let found = all.iter().find(|c| c.eq_ignore_ascii_case(&name));
            let name = match (found, new) {
                (Some(c), true) => {
                    return Err(usage(format!("there is a collection {c:?} already")));
                }
                (None, false) => {
                    let all = all.join(", ");
                    return Err(usage(format!(
                        "OBS has no scene collection {name:?}: it has {all}"
                    )));
                }
                (found, _) => found.cloned().unwrap_or(name),
            };
            let set = ac_obs::set_collection(&target, &name, new).await;
            set.map_err(usage)?;
            println!("{name} is the scene collection now");
            return Ok(exit::OK);
        }
        SceneAction::New { name } => SceneEdit::New { name },
        SceneAction::Copy { scene, name } => SceneEdit::Copy {
            scene: known(&scene)?,
            name,
        },
        SceneAction::Rename { scene, name } => SceneEdit::Rename {
            scene: known(&scene)?,
            name,
        },
        SceneAction::Delete {
            scene,
            instead,
            yes,
        } => {
            let (scene, instead) = (known(&scene)?, instead.map(|i| known(&i)).transpose()?);
            let airing =
                snap.scene.as_ref() == Some(&scene) && (snap.stream.active || snap.record.active);
            may_go(&config, &scenes, &scene, instead.as_deref(), airing).map_err(|e| {
                let hint = if e.contains("takes its place") {
                    " with --instead"
                } else {
                    ""
                };
                usage(e + hint)
            })?;
            if !yes {
                if !std::io::stdin().is_terminal() {
                    return Err(usage("add --yes to delete without being asked".into()));
                }
                let what = format!("Delete {scene} from OBS? This cannot be undone.");
                if !crate::plugin_cmd::confirm(&what)? {
                    return Ok(exit::OK);
                }
            }
            if let Some(instead) = &instead {
                hand_over(config_path, &config, &scene, instead)?;
            }
            SceneEdit::Remove { scene, instead }
        }
        SceneAction::Transition {
            name: None,
            ms: None,
            scene,
            same,
        } if !same => {
            let own = scene.map(|s| known(&s)).transpose()?;
            let on = own.as_ref().map_or(&now.current, |s| {
                now.own.get(s).map_or(&now.current, |o| &o.name)
            });
            for t in &now.all {
                println!("{} {}", if t.name == *on { "*" } else { " " }, t.name);
            }
            return Ok(exit::OK);
        }
        SceneAction::Transition {
            name,
            ms,
            scene,
            same,
        } => {
            let scene = scene.map(|s| known(&s)).transpose()?;
            let name = name
                .map(|n| {
                    let found = now.all.iter().find(|t| t.name.eq_ignore_ascii_case(&n));
                    found.map(|t| t.name.clone()).ok_or_else(|| {
                        AppError::Usage(format!("OBS has no transition {n:?}: add it in OBS first"))
                    })
                })
                .transpose()?;
            // Only a new length for a scene: with the transition it has.
            let name = match &scene {
                Some(s) if name.is_none() && !same => {
                    let own = now.own.get(s).map(|o| o.name.clone());
                    Some(own.unwrap_or_else(|| now.current.clone()))
                }
                _ => name,
            };
            SceneEdit::Transition { scene, name, ms }
        }
    };
    ac_obs::edit_scenes(&target, &edit).await.map_err(usage)?;
    if let SceneEdit::Rename { scene, name } = &edit {
        // A session that runs has heard it from OBS and may have done this by now.
        tokio::time::sleep(Duration::from_millis(700)).await;
        let config = Config::load(config_path)?;
        if !config.obs.scenes.roles(scene).is_empty() {
            hand_over(config_path, &config, scene, name)?;
        }
        rename_kept(home, scene, name);
    }
    println!(
        "{}",
        match &edit {
            SceneEdit::New { name } | SceneEdit::Copy { name, .. } => format!("{name} is made"),
            SceneEdit::Rename { scene, name } => format!("{scene} is {name} now"),
            SceneEdit::Remove { scene, .. } => format!("{scene} is deleted"),
            SceneEdit::Transition { scene, .. } => match scene {
                Some(s) => format!("changed for {s}"),
                None => "changed for every scene without its own".into(),
            },
        }
    );
    Ok(exit::OK)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_scene_in_use_stays_until_another_takes_over() {
        let config = Config::default();
        let scenes = ["Code", "BRB", "Extra"].map(String::from);
        let go = |scene, instead, airing| may_go(&config, &scenes, scene, instead, airing);
        assert!(go("Extra", None, false).is_ok());
        assert!(go("Extra", None, true).is_err());
        assert!(go("BRB", None, false).unwrap_err().contains("break"));
        assert!(go("BRB", Some("BRB"), false).is_err());
        assert!(go("BRB", Some("Nowhere"), false).is_err());
        assert!(go("BRB", Some("Extra"), false).is_ok());
        assert!(may_go(&config, &scenes[..1], "Code", Some("BRB"), false).is_err());
    }

    #[test]
    fn a_new_name_keeps_the_role_the_order_and_the_folders() {
        let dir = tempfile::tempdir().unwrap();
        let home = Home::resolve(Some(dir.path().to_path_buf())).unwrap();
        let path = dir.path().join("aftercast.toml");
        std::fs::write(&path, "[obs.scenes]\nprivacy = \"Privacy\" # hidden\n").unwrap();
        let config = Config::load(&path).unwrap();
        hand_over(&path, &config, "Privacy", "Hidden").unwrap();
        assert_eq!(Config::load(&path).unwrap().obs.scenes.privacy, "Hidden");

        save_order(&home, &["Privacy".into(), "Code".into()]).unwrap();
        let layers = dir.path().join("overlays/layers.json");
        std::fs::write(&layers, r#"{"folders":{"Privacy":{"list":[1]}}}"#).unwrap();
        rename_kept(&home, "Privacy", "Hidden");
        let names = |l: [&str; 3]| l.map(String::from).to_vec();
        assert_eq!(
            ordered(&home, names(["New", "Code", "Hidden"])),
            names(["Hidden", "Code", "New"])
        );
        assert!(
            std::fs::read_to_string(layers)
                .unwrap()
                .contains(r#"{"Hidden""#)
        );
    }
}
