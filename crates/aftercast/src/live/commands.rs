//! What a command of the terminal app, the desktop app or a script does.

use super::*;

impl Controller {
    pub(super) async fn command(&mut self, cmd: Command) {
        self.notice = None;
        self.end_due();
        match cmd {
            Command::Checkpoint {
                title,
                pressed_at,
                by,
            } => {
                let title: String = title.trim().chars().take(100).collect();
                let cid = ulid::Ulid::generate().to_string();
                self.emit_render(
                    by_src(by),
                    EventKind::Checkpoint {
                        cid,
                        title,
                        pressed_at,
                        by,
                        latency_corrected_s: None,
                    },
                );
            }
            Command::EditCheckpoint { cid, title } => {
                let title = title.trim().chars().take(100).collect();
                self.emit_render(
                    "tui",
                    EventKind::CheckpointEdit {
                        cid,
                        title,
                        pressed_at: None,
                    },
                );
            }
            Command::DeleteCheckpoint { cid } => {
                self.emit_render("tui", EventKind::CheckpointDelete { cid })
            }
            Command::Mark {
                label,
                pressed_at,
                by,
            } => {
                let label = label.map(|l| l.trim().to_owned()).filter(|l| !l.is_empty());
                self.emit(
                    by_src(by),
                    EventKind::Mark {
                        label,
                        pressed_at,
                        by,
                        replay_path: None,
                    },
                );
            }
            Command::Note { text, pressed_at } => {
                self.emit("tui", EventKind::Note { text, pressed_at })
            }
            Command::Retake {
                since_mark,
                pressed_at,
                by,
            } => self.retake(since_mark, pressed_at, by),
            Command::Title { title } => self.set_title(title).await,
            Command::RemoveMessage { id } => self.remove_message(id).await,
            Command::Block {
                channel_id,
                seconds,
            } => self.block(channel_id, seconds).await,
            Command::Brb { on, by } => self.brb(on, by),
            Command::Privacy { on, by } => self.privacy(on, by),
            Command::Scene { name } => {
                // Typed names match case-insensitively.
                let known = self
                    .obs_scenes
                    .as_ref()
                    .map(|s| s.iter().find(|s| s.eq_ignore_ascii_case(&name)).cloned());
                match known {
                    Some(None) => self.notice = Some(format!("OBS has no scene named {name:?}")),
                    Some(Some(name)) => self.switch_scene(name),
                    None => self.switch_scene(name),
                }
            }
            Command::Mute { input, on } => self.mute(&input, on),
            Command::Volume { input, db } => self.volume(&input, db),
            Command::AddOverlay { scene, overlay } => self.add_overlay(scene, overlay),
            Command::WatchScene { scene } => {
                self.watch_scene = Some((scene.clone(), Instant::now() + Duration::from_secs(10)));
                if self.obs_media.studio {
                    self.obs_request(ac_obs::Request::Preview(scene.clone()));
                }
                self.obs_request(ac_obs::Request::Items { scene });
            }
            Command::Project { of, screen } => {
                self.obs_request(ac_obs::Request::Project { of, screen });
            }
            Command::Studio { on } => self.obs_request(ac_obs::Request::Studio(on)),
            Command::Collection { name, new } => self.collection(&name, new),
            Command::EditScene { edit } => self.edit_scene(edit),
            Command::OrderScenes { scenes } => self.order_scenes(&scenes),
            Command::Camera => self.obs_request(ac_obs::Request::StartVirtualCam),
            Command::AddSource {
                scene,
                kind,
                name,
                settings,
            } => {
                self.obs_request(ac_obs::Request::AddSource {
                    scene,
                    kind,
                    name,
                    settings,
                });
            }
            Command::WatchShot { scene, clear } => {
                // Another scene: the last picture is of the old one, so it goes.
                if self
                    .watch_shot
                    .as_ref()
                    .is_none_or(|(old, ..)| *old != scene)
                    && let Ok(mut image) = self.shot_slot.lock()
                {
                    image.clear();
                }
                self.watch_shot = Some((
                    scene.clone(),
                    clear,
                    Instant::now() + Duration::from_secs(10),
                ));
                self.obs_request(ac_obs::Request::Shot { scene, clear });
            }
            Command::WatchSource { source } => {
                self.watch_source =
                    Some((source.clone(), Instant::now() + Duration::from_secs(10)));
                self.obs_request(ac_obs::Request::Source { name: source });
            }
            Command::EditSource { source, edit } => {
                self.obs_request(ac_obs::Request::EditSource { name: source, edit });
            }
            Command::EditItem { scene, id, edit } => {
                self.obs_request(ac_obs::Request::EditItem {
                    scene,
                    id,
                    edit: *edit,
                });
            }
            Command::Source {
                source,
                scene,
                visible,
            } => self.source_visible(&source, scene.as_deref(), visible),
            Command::Record { action } => self.record(action),
            Command::Stream { on } => self.stream(on),
            Command::End { screen_s } => self.end_stream(screen_s),
            Command::CancelEnd => self.cancel_end(),
            Command::Meters { on } => self.meters(on),
            Command::Series { name } => self.switch_series(&name).await,
            Command::Find { query } => self.find_earlier(&query),
            Command::Quest { title } => self.emit_render(
                "tui",
                EventKind::QuestSet {
                    id: None,
                    title,
                    source: QuestSource::Manual,
                    extra: None,
                },
            ),
            Command::Render => {
                self.render();
            }
            Command::Sync => self.push(PushTrigger::Manual, false).await,
            Command::Finalize => self.finalize().await,

            Command::Reload => self.reload(),
            // Quitting from Home, before the session began: what aftercast started in OBS
            // (the stream) is stopped, and a recording too (a new draft keeps nothing: its file is deleted once OBS lets go of it).
            Command::Quit if !self.begun => {
                if self.resumed {
                    self.emit(
                        "core",
                        EventKind::SessionEnd {
                            reason: Some(EndReason::Quit),
                        },
                    );
                } else {
                    self.discard = true;
                }
                let recording = matches!(
                    self.state.obs_record,
                    Some(OutputState::Started | OutputState::Resumed | OutputState::Paused)
                );
                let streaming = matches!(
                    self.state.obs_stream,
                    Some(OutputState::Started | OutputState::Reconnecting)
                );
                if !matches!(self.obs, obs::ObsLink::Real(_)) || !(recording || streaming) {
                    self.done = true;
                    return;
                }
                if recording {
                    self.obs_request(ac_obs::Request::Record(
                        ac_core::command::OutputAction::Stop,
                    ));
                }
                if streaming {
                    self.obs_request(ac_obs::Request::Stream(false));
                }
                // Waits for OBS to say the outputs stopped (quit_ready), but not for long.
                self.quit_by = Some(Instant::now() + Duration::from_secs(8));
                self.notice = Some("stopping OBS, then quitting".into());
            }
            Command::Quit => {
                self.emit(
                    "core",
                    EventKind::SessionEnd {
                        reason: Some(EndReason::Quit),
                    },
                );
                self.leave();
            }
            Command::Begin if self.local() => self.start_recording().await,
            Command::Begin => self.begin().await,
            Command::GoLive => self.go_live().await,
            Command::Question { qid, action } => self.question(qid, action),
            Command::Say { text } => {
                self.send_chat(text.clone());
                self.emit(
                    "tui",
                    EventKind::BotReply {
                        cmd: "say".into(),
                        mode: ac_core::event::BotReplyMode::Chat,
                        text,
                    },
                );
            }
            Command::Overlay { name, on } => {
                if !ac_server::OVERLAYS.contains(&name.as_str()) {
                    self.notice = Some(format!(
                        "no overlay {name:?} (have: {})",
                        ac_server::OVERLAYS.join(", ")
                    ));
                } else if on {
                    self.overlays_off.remove(&name);
                } else {
                    self.overlays_off.insert(name);
                }
            }
            Command::Latency => self.latency_toggle(),
            Command::LatencySample { counter, at } => self.latency_sample(counter, at),
            Command::ConfirmTitle { ok } => self.confirm_title(ok).await,
        }
    }
}
