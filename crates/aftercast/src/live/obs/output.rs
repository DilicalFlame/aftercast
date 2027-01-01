//! The stream and the recording: on, off, the break and the end.

use super::*;

impl Controller {
    /// A recording pauses while BRB or privacy is on and goes on once both are off.
    pub(super) fn break_pause(&mut self) {
        use ac_core::command::OutputAction as A;
        if !self.local() || !self.begun {
            return;
        }
        match (self.state.brb || self.state.privacy, self.state.obs_record) {
            (true, Some(OutputState::Started | OutputState::Resumed)) => self.record(A::Pause),
            (false, Some(OutputState::Paused)) => self.record(A::Resume),
            _ => {}
        }
    }

    /// BRB is a chapter of its own: "Break" from its start, then back to the chapter before it
    /// (unless a chapter was set during the break: that one already carries on).
    pub(super) fn brb_chapter(&mut self, start: bool) {
        if !self.begun || !self.config.stream.chapter_on_brb {
            return;
        }
        let now = self.clock.now_ts();
        let latest = ac_template::chapters::candidates(&self.state, &self.config.stream)
            .into_iter()
            .filter(|c| c.0 <= now)
            .max_by_key(|c| c.0);
        if !start && latest.is_some_and(|c| c.1 != ac_template::chapters::BREAK) {
            return;
        }
        let title = if start {
            ac_template::chapters::BREAK.to_owned()
        } else {
            self.current_chapter()
        };
        self.latency_chapter(title);
    }
}

impl Controller {
    pub(super) fn stream_changed(&mut self, state: OutputState) {
        self.emit("obs", EventKind::ObsStream { state });
        match state {
            OutputState::Started => {
                if self.session.meta.anchors.obs_stream_start.is_none() {
                    self.session.meta.anchors.obs_stream_start = Some(self.output_now());
                    self.save_session();
                }
                self.stream_restarted();
            }
            OutputState::Stopped if !self.state.ended => {
                self.emit(
                    "obs",
                    EventKind::StreamEnded {
                        source: Source::Obs,
                    },
                );
                self.set_status(Status::Ended);
            }
            _ => {}
        }
    }

    /// OBS streams again after its stop ended the session (a flaky connection makes OBS
    /// give up, then the streamer restarts): back to live, unless YouTube has already
    /// reported the broadcast's end or the session was finalized.
    pub(super) fn stream_restarted(&mut self) {
        if !self.state.ended
            || self.session.meta.status != Status::Ended
            || self.session.meta.anchors.yt_actual_end.is_some()
        {
            return;
        }
        self.emit(
            "obs",
            EventKind::StreamStatus {
                status: StreamStatus::Live,
                source: Source::Obs,
            },
        );
        self.session.meta.status = Status::Live;
        self.save_session();
        self.notice = Some("OBS is streaming again; session is live".into());
    }

    /// Now, as far as OBS's outputs are concerned: with `[stream] delay_ms` the recording
    /// and stream carry what happened that much earlier, so their anchors move back by it
    /// and post lines events up with the picture.
    pub(super) fn output_now(&self) -> ac_core::time::Timestamp {
        let delay_ms = match self.obs {
            ObsLink::Real(_) => super::super::stream_delay_ms(&self.config),
            ObsLink::Fake { .. } => 0,
        };
        self.clock.now_ts().add_secs(-(delay_ms as f64) / 1000.0)
    }

    pub(super) fn record_changed(&mut self, state: OutputState, path: Option<String>) {
        let now = self.output_now();
        let r = &mut self.recordings;
        match state {
            OutputState::Started => {
                r.start(path.clone(), now);
                let anchors = &mut self.session.meta.anchors;
                anchors.obs_record_start = anchors.obs_record_start.or(Some(now));
                self.time_from_recording(Some(now));
            }
            OutputState::Stopped => {
                r.stop(path.clone(), now);
                // A recording is over once its file is closed, however that happened.
                if self.local() && self.begun && !self.state.ended {
                    self.emit("obs", EventKind::ObsRecord { state, path });
                    self.save_recordings();
                    self.emit(
                        "obs",
                        EventKind::StreamEnded {
                            source: Source::Obs,
                        },
                    );
                    self.set_status(Status::Ended);
                    return;
                }
            }
            OutputState::Paused => r.pause(now),
            OutputState::Resumed => r.resume(now),
            OutputState::FileChanged => match path.clone() {
                Some(p) => r.file_changed(p, now),
                None => return,
            },
            OutputState::Reconnecting => return,
        }
        self.emit("obs", EventKind::ObsRecord { state, path });
        self.save_recordings();
    }

    /// `b`, `:brb`, `:back`, the BRB hotkey. `on: None` toggles.
    pub(crate) fn brb(&mut self, on: Option<bool>, by: By) {
        let on = on.unwrap_or(!self.state.brb);
        if on == self.state.brb {
            self.notice = Some(format!("BRB is already {}", if on { "on" } else { "off" }));
            return;
        }
        let scenes = self.config.obs.scenes.clone();
        if on {
            let return_scene = self
                .state
                .scene
                .clone()
                .filter(|s| *s != scenes.brb && *s != scenes.privacy);
            self.emit(
                by_src(by),
                EventKind::BrbStart {
                    return_scene,
                    countdown_s: None,
                },
            );
            self.brb_chapter(true);
            self.switch_scene(scenes.brb);
        } else {
            let back = self.state.brb_return.clone().unwrap_or(scenes.main);
            self.emit(by_src(by), EventKind::BrbEnd {});
            self.brb_chapter(false);
            self.switch_scene(back);
        }
        self.break_pause();
    }

    /// `p`, `:privacy on|off`, the privacy hotkey. `on: None` toggles.
    pub(crate) fn privacy(&mut self, on: Option<bool>, by: By) {
        let on = on.unwrap_or(!self.state.privacy);
        if on == self.state.privacy {
            self.notice = Some(format!(
                "privacy is already {}",
                if on { "on" } else { "off" }
            ));
            return;
        }
        let scenes = self.config.obs.scenes.clone();
        if on {
            self.privacy_return = self
                .state
                .scene
                .clone()
                .filter(|s| *s != scenes.privacy && *s != scenes.brb);
            self.emit(by_src(by), EventKind::PrivacyStart { by });
            self.switch_scene(scenes.privacy);
        } else {
            // ponytail: the return scene lives in memory; after a restart privacy off goes to main.
            let back = self.privacy_return.take().unwrap_or(scenes.main);
            self.emit(by_src(by), EventKind::PrivacyEnd {});
            self.switch_scene(back);
        }
        self.break_pause();
    }

    /// `:end`: the end screen (the `ending` scene) for `screen_s` seconds, then
    /// [`Self::end_now`]. With 0 seconds, or no such scene in OBS, it ends at once.
    pub(crate) fn end_stream(&mut self, screen_s: u32) {
        if self.obs_scenes.is_none() {
            self.notice = Some("OBS is not connected".into());
            return;
        }
        if self.ending.is_some() && screen_s == 0 {
            self.end_now(); // the rest of the end screen is skipped
            return;
        }
        if self.ending.is_some() {
            self.notice = Some("already ending; :end cancel stays live".into());
            return;
        }
        let scene = self.config.obs.scenes.ending.clone();
        let has_scene = self.obs_scenes.as_ref().is_some_and(|s| s.contains(&scene));
        if screen_s == 0 || !has_scene {
            self.end_now();
            if screen_s > 0 {
                self.notice = Some(format!(
                    "stream ended without an end screen: OBS has no scene {scene:?}"
                ));
            }
            return;
        }
        self.switch_scene(scene);
        // On the session clock (scripts move it), checked when the timer fires and before
        // every command.
        self.ending = Some(self.clock.now_ts().add_secs(screen_s.into()));
        let tx = self.msg_tx.clone();
        tokio::spawn(async move {
            tokio::time::sleep(std::time::Duration::from_secs(screen_s.into())).await;
            let _ = tx.send(Msg::EndDue);
        });
        self.notice = Some(format!(
            "end screen for {screen_s} s, then the stream ends (:end cancel stays live)"
        ));
    }

    /// Ends the stream if the end screen has run its time.
    pub(crate) fn end_due(&mut self) {
        if self.ending.is_some_and(|at| self.clock.now_ts() >= at) {
            self.end_now();
        }
    }

    /// `:end cancel`: back to the main scene, still live.
    pub(crate) fn cancel_end(&mut self) {
        if self.ending.take().is_none() {
            self.notice = Some("not ending".into());
            return;
        }
        self.switch_scene(self.config.obs.scenes.main.clone());
        self.notice = Some("end cancelled: still live".into());
    }

    /// Stops whatever OBS has running: streaming, recording, the virtual camera.
    pub(super) fn end_now(&mut self) {
        self.ending = None;
        if matches!(
            self.state.obs_stream,
            Some(OutputState::Started | OutputState::Reconnecting)
        ) {
            self.obs_request(Request::Stream(false));
        }
        if matches!(
            self.state.obs_record,
            Some(OutputState::Started | OutputState::Resumed | OutputState::Paused)
        ) {
            self.obs_request(Request::Record(ac_core::command::OutputAction::Stop));
        }
        self.obs_request(Request::StopVirtualCam);
        // The stream is over from here: say so now (OBS takes seconds to report its output
        // stopped), so the end prompt is up the moment the end screen's time is.
        if !self.state.ended {
            self.emit(
                "obs",
                EventKind::StreamEnded {
                    source: Source::Obs,
                },
            );
            self.set_status(Status::Ended);
        }
        if self.config.stream.end_on_youtube && !self.session.meta.video_id.is_empty() {
            let (yt, id, tx) = (
                self.yt.clone(),
                self.session.meta.video_id.clone(),
                self.msg_tx.clone(),
            );
            tokio::spawn(async move {
                if let Err(e) = yt.transition(&id, "complete").await {
                    let _ = tx.send(Msg::Notice(format!(
                        "YouTube did not end the broadcast: {e}"
                    )));
                }
            });
        }
        self.notice = Some("stream ended: OBS stopped streaming, recording and the virtual camera; :finalize when ready".into());
    }
}

impl Controller {
    /// `:record`: OBS reports the result as a record state change.
    pub(crate) fn record(&mut self, action: ac_core::command::OutputAction) {
        use ac_core::command::OutputAction as A;
        if self.obs_scenes.is_none() {
            self.notice = Some("OBS is not connected".into());
            return;
        }
        let recording = matches!(
            self.state.obs_record,
            Some(OutputState::Started | OutputState::Resumed | OutputState::Paused)
        );
        let paused = self.state.obs_record == Some(OutputState::Paused);
        let refused = match action {
            A::Start if recording => Some("OBS is already recording"),
            A::Stop | A::Pause if !recording => Some("OBS is not recording"),
            A::Pause if paused => Some("the recording is already paused"),
            A::Resume if !paused => Some("the recording is not paused"),
            _ => None,
        };
        if let Some(why) = refused {
            self.notice = Some(why.into());
            return;
        }
        self.obs_request(Request::Record(action));
    }

    /// `:stream start|stop`.
    pub(crate) fn stream(&mut self, on: bool) {
        if on && self.local() {
            self.notice = Some("a recording: nothing is streamed".into());
            return;
        }
        if self.obs_scenes.is_none() {
            self.notice = Some("OBS is not connected".into());
            return;
        }
        let streaming = matches!(
            self.state.obs_stream,
            Some(OutputState::Started | OutputState::Reconnecting)
        );
        if streaming == on {
            self.notice = Some(
                if on {
                    "OBS is already streaming"
                } else {
                    "OBS is not streaming"
                }
                .into(),
            );
            return;
        }
        self.obs_request(Request::Stream(on));
    }
}
