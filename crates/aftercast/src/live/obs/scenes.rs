//! Scenes and what is in them: changed, ordered, and the overlays kept on top.

use super::*;

impl Controller {
    /// Reloads (without cache) every OBS browser source showing one of our overlays.
    pub(crate) fn refresh_overlays(&self) {
        if let (ObsLink::Real(tx), Ok(addr)) = (&self.obs, &self.server) {
            let _ = tx.send(Request::RefreshBrowsers(overlay_prefixes(addr.port())));
        }
    }

    /// Stacks the overlay sources in OBS as `[overlay] order` says.
    pub(crate) fn stack_overlays(&self) {
        if let (ObsLink::Real(tx), Ok(addr)) = (&self.obs, &self.server) {
            let order = self.config.overlay.order().into_iter();
            let _ = tx.send(Request::OverlayOrder {
                prefixes: overlay_prefixes(addr.port()),
                order: order.collect(),
            });
        }
    }
}

impl Controller {
    /// Everything that knows the scene by its name goes on knowing it: what it is for (the
    /// privacy scene must stay the privacy scene), its folders, and where a break returns to.
    pub(super) fn scene_renamed(&mut self, from: String, to: String) {
        if !self.config.obs.scenes.roles(&from).is_empty() {
            match crate::scenes::hand_over(&self.config_path, &self.config, &from, &to) {
                Ok(()) => self.scenes_reloaded(),
                Err(e) => self.notice = Some(format!("settings cannot follow the scene: {e}")),
            }
        }
        crate::scenes::rename_kept(&self.home, &from, &to);
        for name in [&mut self.privacy_return, &mut self.state.brb_return] {
            if name.as_ref() == Some(&from) {
                *name = Some(to.clone());
            }
        }
        for name in self.pending_scenes.iter_mut().filter(|n| **n == from) {
            name.clone_from(&to);
        }
        // The same picture goes on: only the name it is known by changes.
        if self.state.scene.as_ref() == Some(&from) {
            let from = Some(from);
            self.emit("obs", EventKind::ObsScene { from, to });
        }
    }

    /// The settings name other scenes now. A switch to the privacy scene never waits for the
    /// stream delay, whatever that scene is called.
    pub(super) fn scenes_reloaded(&mut self) {
        self.reload();
        self.notice = None;
        if crate::live::stream_delay_ms(&self.config) > 0 {
            let delay = crate::live::obs_delay(&self.home, &self.config);
            self.obs_request(Request::Delay(delay));
        }
    }

    /// Makes, copies, renames or deletes a scene, or sets how it comes on (the editor).
    pub(crate) fn edit_scene(&mut self, mut edit: ac_core::obs::SceneEdit) {
        use ac_core::obs::SceneEdit as E;
        let Some(scenes) = self.obs_scenes.clone() else {
            self.notice = Some("OBS is not connected".into());
            return;
        };
        if let E::New { name } | E::Copy { name, .. } | E::Rename { name, .. } = &mut edit {
            *name = name.trim().to_owned();
            // OBS has one list of names for its scenes and its sources.
            let taken =
                scenes.contains(name) || self.obs_media.items.iter().any(|i| i.source == *name);
            if name.is_empty() || taken {
                self.notice = Some(if taken {
                    format!("{name:?} is the name of something in OBS already")
                } else {
                    "a scene cannot be without a name".into()
                });
                return;
            }
        }
        if let E::Remove { scene, instead } = &edit {
            let airing =
                self.begun && !self.state.ended && self.state.scene.as_ref() == Some(scene);
            if let Err(why) =
                crate::scenes::may_go(&self.config, &scenes, scene, instead.as_deref(), airing)
            {
                self.notice = Some(why);
                return;
            }
            if let Some(instead) = instead {
                if let Err(e) =
                    crate::scenes::hand_over(&self.config_path, &self.config, scene, instead)
                {
                    self.notice = Some(format!("{scene:?} cannot be deleted: {e}"));
                    return;
                }
                self.scenes_reloaded();
            }
        }
        self.obs_request(Request::Scene(edit));
    }

    pub(crate) fn collection(&mut self, name: &str, new: bool) {
        let name = name.trim();
        let on = |s: Option<OutputState>| s.is_some_and(|s| !matches!(s, OutputState::Stopped));
        let airing = self.begun && !self.state.ended && !self.samples;
        let has = self.obs_media.collections.all.iter().any(|c| c == name);
        self.notice = Some(if self.obs_scenes.is_none() {
            "OBS is not connected".into()
        } else if airing || on(self.state.obs_stream) || on(self.state.obs_record) {
            "every scene changes with the collection: stop the stream or the recording first".into()
        } else if name.is_empty() {
            "a collection cannot be without a name".into()
        } else if new && has {
            format!("there is a collection {name:?} already")
        } else if !new && !has {
            format!("OBS has no scene collection {name:?}")
        } else {
            self.obs_request(Request::Collection {
                name: name.to_owned(),
                new,
            });
            return;
        });
    }

    /// The order the scenes are listed in, here and in the terminal.
    pub(crate) fn order_scenes(&mut self, order: &[String]) {
        if let Err(e) = crate::scenes::save_order(&self.home, order) {
            self.notice = Some(format!("the order of the scenes cannot be kept: {e}"));
            return;
        }
        let media = Arc::make_mut(&mut self.obs_media);
        media.scenes = crate::scenes::ordered(&self.home, std::mem::take(&mut media.scenes));
        if self.obs_scenes.is_some() {
            self.obs_scenes = Some(media.scenes.clone());
        }
    }
}

impl Controller {
    /// A program scene change. `infer` is false for switches aftercast requested itself;
    /// otherwise switching to or from the BRB/privacy scene toggles that mode.
    pub(super) fn scene_changed(&mut self, to: String, infer: bool) {
        let from = self.state.scene.clone();
        if from.as_ref() == Some(&to) {
            return;
        }
        self.emit(
            "obs",
            EventKind::ObsScene {
                from: from.clone(),
                to: to.clone(),
            },
        );
        // The starting overlay counts up from when the starting scene came on.
        self.starting_since = (to == self.config.obs.scenes.starting)
            .then(|| self.starting_since.unwrap_or_else(|| self.clock.now_ts()));
        // Starting Soon and Ending are chapters of their own, so viewers can skip them; the
        // chapter after Starting Soon is the stream proper. (BRB: `chapter_on_brb`.)
        if self.begun {
            let scenes = &self.config.obs.scenes;
            let title = if to == scenes.starting {
                Some(self.config.stream.starting_chapter_title.clone())
            } else if to == scenes.ending {
                Some(self.config.stream.ending_chapter_title.clone())
            } else if from.as_deref() == Some(scenes.starting.as_str()) {
                Some(self.config.stream.first_chapter_title.clone())
            } else {
                None
            };
            if let Some(title) = title {
                self.latency_chapter(title);
            }
        }
        if !infer {
            return;
        }
        let scenes = &self.config.obs.scenes;
        let (brb, privacy) = (scenes.brb.clone(), scenes.privacy.clone());
        let left = |name: &str| from.as_deref() == Some(name);
        if self.config.obs.privacy_cut && (to == privacy || left(&privacy)) {
            self.obs_request(Request::PrivacyCut { on: to == privacy });
        }
        if to == brb && !self.state.brb {
            self.emit(
                "obs",
                EventKind::BrbStart {
                    return_scene: from.clone(),
                    countdown_s: None,
                },
            );
            self.brb_chapter(true);
        } else if left(&brb) && self.state.brb {
            self.emit("obs", EventKind::BrbEnd {});
            self.brb_chapter(false);
        }
        if to == privacy && !self.state.privacy {
            self.privacy_return = from.clone();
            self.emit("obs", EventKind::PrivacyStart { by: By::ObsScene });
        } else if left(&privacy) && self.state.privacy {
            self.emit("obs", EventKind::PrivacyEnd {});
        }
        self.break_pause();
    }
}

impl Controller {
    /// Asks OBS to switch; the resulting `obs.scene` event comes from OBS's echo.
    pub(crate) fn switch_scene(&mut self, name: String) {
        if self.state.scene.as_ref() == Some(&name) {
            if self.obs_media.studio {
                self.obs_request(Request::PutAgain);
            }
            return;
        }
        if self.obs_scenes.is_none() {
            self.notice = Some(format!("OBS is not connected; scene {name:?} not switched"));
            return;
        }
        self.pending_scenes.push_back(name.clone());
        let sent = match &self.obs {
            ObsLink::Real(tx) => tx.send(Request::SetScene(name)).is_ok(),
            ObsLink::Fake { obs, msgs } => {
                let update = if obs.has(&name) {
                    Update::Scene(name)
                } else {
                    Update::Failed(format!("no scene named {name:?}"))
                };
                msgs.send(Msg::Obs(update)).is_ok()
            }
        };
        if !sent {
            self.pending_scenes.pop_back();
        }
    }
}

impl Controller {
    /// The editor's "add to scene": the overlay's page as a Browser source the size of the
    /// canvas. When some scene already has one for this overlay its input is shared.
    pub(crate) fn add_overlay(&mut self, scene: String, overlay: String) {
        if self.obs_scenes.is_none() {
            self.notice = Some("OBS is not connected".into());
            return;
        }
        let Ok(addr) = &self.server else {
            self.notice = Some("the overlay server is not running".into());
            return;
        };
        if self
            .obs_media
            .items
            .iter()
            .any(|i| i.scene == scene && i.overlay.as_deref() == Some(&overlay))
        {
            self.notice = Some(format!("{scene:?} already has the {overlay} overlay"));
            return;
        }
        let shared = self
            .obs_media
            .items
            .iter()
            .find(|i| i.overlay.as_deref() == Some(&overlay))
            .map(|i| i.source.clone());
        self.notice = Some(format!("{overlay} overlay added to {scene}"));
        self.obs_request(Request::AddBrowser {
            scene,
            existing: shared.is_some(),
            source: shared.unwrap_or_else(|| format!("aftercast {overlay}")),
            url: format!("http://{addr}/overlay/{overlay}"),
            // The alert's sound reaches the stream only through OBS's mixer.
            audio: overlay == "alert",
        });
    }

    /// Shows the facecam again if the pointer hid it.
    pub(crate) fn facecam_release(&mut self) {
        if let Some((scene, id)) = self.facecam_hidden.take() {
            self.obs_request(Request::ItemEnabled {
                scene,
                id,
                enabled: true,
            });
        }
    }

    /// `:show` / `:hide`: a source in `scene` (default: the program scene).
    pub(crate) fn source_visible(
        &mut self,
        source: &str,
        scene: Option<&str>,
        visible: Option<bool>,
    ) {
        if self.obs_scenes.is_none() {
            self.notice = Some("OBS is not connected".into());
            return;
        }
        let scene = scene
            .map(str::to_owned)
            .or_else(|| self.state.scene.clone())
            .unwrap_or_default();
        let Some(item) = self.obs_media.item(&scene, source).cloned() else {
            let have: Vec<&str> = self
                .obs_media
                .sources_in(&scene)
                .map(|i| i.source.as_str())
                .collect();
            self.notice = Some(format!(
                "scene {scene:?} has no source {source:?} (has: {})",
                have.join(", ")
            ));
            return;
        };
        let enabled = visible.unwrap_or(!item.enabled);
        self.notice = Some(format!(
            "{} {} in {}",
            item.source,
            if enabled { "shown" } else { "hidden" },
            item.scene
        ));
        self.obs_request(Request::ItemEnabled {
            scene: item.scene,
            id: item.id,
            enabled,
        });
    }
}
