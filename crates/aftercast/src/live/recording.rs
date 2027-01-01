//! Recording without a stream: begun, taken again, left.

use super::*;

impl Controller {
    /// A recording (`aftercast record`): no video on YouTube.
    pub(super) fn local(&self) -> bool {
        self.session.meta.video_id.is_empty()
    }

    pub(super) fn recording(&self) -> bool {
        matches!(
            self.state.obs_record,
            Some(OutputState::Started | OutputState::Resumed | OutputState::Paused)
        )
    }

    /// The labels of the checks that keep the session from starting.
    pub(super) fn blockers(&self) -> Vec<String> {
        self.preflight()
            .into_iter()
            .filter(|c| c.state == CheckState::Fail && c.label != "OBS streaming")
            // A recording is made without the overlays too (their port may be taken).
            .filter(|c| !(self.local() && c.label == "Overlay server listening"))
            .map(|c| c.label)
            .collect()
    }

    /// Start on a recording's Home: the session and the OBS recording together.
    pub(super) async fn start_recording(&mut self) {
        if self.begun {
            return;
        }
        let blockers = self.blockers();
        if !blockers.is_empty() {
            self.notice = Some(format!("not ready to record: {}", blockers.join(", ")));
            return;
        }
        self.begin().await;
        if !self.recording() {
            self.record(ac_core::command::OutputAction::Start);
        }
    }

    /// Marks the last take as bad: from the last mark, chapter or retake (or the
    /// recording's start) with `since_mark`, else the last `[record] retake_s` seconds.
    /// Never from before the file being recorded began.
    pub(super) fn retake(&mut self, since_mark: bool, to: Timestamp, by: ac_core::event::By) {
        let Some(start) = self.recordings.open().map(|r| r.start) else {
            self.notice = Some("not recording: nothing to retake".into());
            return;
        };
        let s = &self.state;
        let from = if since_mark {
            s.checkpoints
                .iter()
                .map(|c| c.pressed_at)
                .chain(s.marks.iter().map(|m| m.0))
                .chain(s.retakes.iter().map(|r| r.1))
                .filter(|t| *t < to)
                .max()
                .unwrap_or(start)
        } else {
            to.add_secs(-f64::from(self.config.record.retake_s))
        }
        .max(start);
        let secs = to.secs_since(from);
        if secs < 0.5 {
            self.notice = Some("nothing recorded since the last mark".into());
            return;
        }
        self.emit(by_src(by), EventKind::Retake { from, to, by });
        self.notice = Some(format!("retake: the last {secs:.0} s are cut in the edit"));
    }

    /// Ends the run. A recording is stopped first and waited for: nothing else would end it.
    pub(super) fn leave(&mut self) {
        if self.config.obs.privacy_cut {
            self.obs_request(ac_obs::Request::PrivacyCut { on: false }); // your transition back
        }
        if self.local() {
            self.set_status(Status::Ended);
            if self.recording() {
                self.obs_request(ac_obs::Request::Record(
                    ac_core::command::OutputAction::Stop,
                ));
                self.quit_by = Some(Instant::now() + Duration::from_secs(8));
                self.notice = Some("stopping OBS, then quitting".into());
                return;
            }
        }
        self.done = true;
    }
}
