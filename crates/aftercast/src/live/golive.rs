//! From the draft to the stream: the broadcast made, and when it may start.

use super::*;

impl Controller {
    /// Starts the session prepared on Home: the episode number is used up and it becomes
    /// the last session, `session.start` is logged, key capture starts, the bot answers and
    /// the description is pushed if `push_on_start`.
    pub(super) async fn begin(&mut self) {
        if self.begun {
            return;
        }
        self.begun = true;
        self.begun_flag
            .store(true, std::sync::atomic::Ordering::Relaxed);
        // A rehearse goes live now: its broadcast starts and its demo chat plays.
        for start in self.on_air.drain(..) {
            start();
        }
        if let Some(mut live) = self.rehearse_live.take() {
            live.actual_start = Some(self.clock.now_ts());
            self.on_broadcast(Ok(live));
        }
        if !self.rehearse
            && let Err(e) = self.session.commit(&self.home, &self.config)
        {
            tracing::error!("saving state.toml: {e}");
        }
        if !self.rehearse && !self.resumed && !self.local() {
            self.apply_title_format().await;
        }
        self.emit(
            "core",
            EventKind::SessionStart {
                episode: self.session.meta.episode,
                video_id: self.session.meta.video_id.clone(),
                resumed: self.resumed,
            },
        );
        self.capture_start();
        if self.config.youtube.push_on_start {
            self.push(PushTrigger::Start, false).await;
        }
        self.notice = Some(format!(
            "session {} started",
            if self.resumed {
                "resumed and"
            } else {
                "created and"
            }
        ));
    }

    /// Go Live: the session, the OBS recording and the OBS stream start together, then the
    /// broadcast is taken live as soon as YouTube receives the video. Anything not ready
    /// stops it before anything starts.
    pub(super) async fn go_live(&mut self) {
        if self.begun || self.going_live {
            return;
        }
        let blockers = self.blockers();
        if !blockers.is_empty() {
            self.notice = Some(format!("not ready to go live: {}", blockers.join(", ")));
            return;
        }
        self.begin().await;
        // Viewers arrive on the starting screen; Enter in the TUI moves on to the main scene.
        let starting = self.config.obs.scenes.starting.clone();
        if self.config.stream.starting_screen
            && self
                .obs_scenes
                .as_ref()
                .is_some_and(|s| s.contains(&starting))
        {
            self.switch_scene(starting);
        }
        let recording = matches!(
            self.state.obs_record,
            Some(OutputState::Started | OutputState::Resumed | OutputState::Paused)
        );
        if !recording {
            self.record(ac_core::command::OutputAction::Start);
        }
        self.going_live = true;
        if self.rehearse {
            // Rehearse is all pretend on YouTube: OBS records, nothing is streamed.
            tokio::spawn(fake_take_live(self.clock.now_ts(), self.msg_tx.clone()));
            self.notice = Some("rehearse: recording starts, YouTube goes live (pretend)".into());
            return;
        }
        if self.state.obs_stream != Some(OutputState::Started) {
            self.stream(true);
        }
        let (yt, id, tx) = (
            self.yt.clone(),
            self.session.meta.video_id.clone(),
            self.msg_tx.clone(),
        );
        tokio::spawn(take_live(yt, id, tx));
        self.notice = Some("going live: recording and streaming start, then YouTube".into());
    }

    pub(super) fn on_yt_status(
        &mut self,
        result: Result<ac_youtube::LiveStatus, String>,
        note: Option<String>,
    ) {
        // A failed read keeps the last known status.
        if let Ok(status) = result {
            if self.going_live && status.life_cycle == "live" {
                self.going_live = false;
                self.notice = Some("you are live".into());
            }
            self.yt_status = Some(status);
        }
        if let Some(note) = note {
            self.notice = Some(note);
        }
        self.auto_stream();
    }

    /// Until the session begins, OBS streams as soon as it is connected (once per run): YouTube
    /// receives the video before Go Live, which only has to take the broadcast live. Going
    /// live is then the one step left.
    pub(super) fn auto_stream(&mut self) {
        if !self.config.obs.auto_stream
            || self.auto_streamed
            || self.begun
            || self.local()
            || self.obs_scenes.is_none()
        {
            return;
        }
        self.auto_streamed = true;
        if self.state.obs_stream != Some(OutputState::Started) {
            self.stream(true);
            self.notice = Some("OBS streaming started; Go Live takes the broadcast live".into());
        }
    }
}
