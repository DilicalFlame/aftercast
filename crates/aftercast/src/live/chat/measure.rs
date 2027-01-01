//! How far the viewers are behind: measured through a word they send.

use super::*;

/// A latency measurement ends after this many samples.
pub(super) const LATENCY_SAMPLES: usize = 3;

/// A running latency measurement: the overlay counter started at `start` and counts
/// tenths of a second.
pub(crate) struct LatencyRun {
    pub(super) start: Timestamp,
    pub(super) samples: Vec<f64>,
    /// Chapter to return to when the check ends; `None` when no chapter was added.
    pub(super) resume: Option<String>,
}

/// Chapter title while a latency measurement runs (`stream.chapter_on_latency`).
pub(super) const LATENCY_CHAPTER: &str = "Latency check";

impl Controller {
    /// `:latency`: shows the counter overlay, or stops a running measurement.
    pub(crate) fn latency_toggle(&mut self) {
        if let Some(run) = self.latency_run.take() {
            self.latency_end(run);
            self.notice = Some("latency measurement stopped".into());
            return;
        }
        let resume = self.config.stream.chapter_on_latency.then(|| {
            let current = self.current_chapter();
            self.latency_chapter(LATENCY_CHAPTER.into());
            current
        });
        self.latency_run = Some(LatencyRun {
            start: self.clock.now_ts(),
            samples: Vec::new(),
            resume,
        });
        self.notice = Some(
            "latency: watch the stream, type the number you see as !lat <n> in chat (or :lat <n>)"
                .into(),
        );
    }

    /// One reading: the stream showed `counter` at time `at`.
    pub(crate) fn latency_sample(&mut self, counter: u64, at: Timestamp) {
        let Some(run) = &mut self.latency_run else {
            self.notice = Some("no latency measurement running (start it with :latency)".into());
            return;
        };
        let shown = run.start.add_secs(counter as f64 / 10.0);
        let latency = at.secs_since(shown);
        if latency < 0.0 {
            self.notice = Some(format!(
                "LAT {counter} has not been shown yet; check the number"
            ));
            return;
        }
        run.samples.push(latency);
        let samples = run.samples.len();
        let latency_s = run.samples.iter().sum::<f64>() / samples as f64;
        let latency_s = (latency_s * 10.0).round() / 10.0;
        if samples >= LATENCY_SAMPLES
            && let Some(run) = self.latency_run.take()
        {
            self.latency_end(run);
        }
        self.latency_record(latency_s, samples as u32);
        self.notice = Some(format!(
            "latency {latency_s:.1} s ({samples} of {LATENCY_SAMPLES} samples)"
        ));
    }

    /// A latency reading becomes the stream's latency.
    pub(super) fn latency_record(&mut self, latency_s: f64, samples: u32) {
        self.emit("core", EventKind::LatencyMeasured { latency_s, samples });
        self.session.meta.anchors.latency_s = Some(latency_s);
        self.save_session();
    }

    /// Every few seconds: starts, runs and stops the automatic measurement while live.
    pub(crate) fn latency_tick(&mut self) {
        let live = self.state.stream == Some(StreamStatus::Live) && !self.state.ended;
        if !live || !self.config.stream.auto_latency {
            self.latency_auto = None;
            return;
        }
        // The counter must have been on stream as long as viewers are behind.
        let first = Duration::from_secs_f64(self.latency() + 30.0);
        let (start, config) = (self.clock.now_ts(), self.config.clone());
        let auto = self.latency_auto.get_or_insert_with(|| latency::Auto {
            start,
            next: Instant::now() + first,
            delay: latency::RETRY,
            busy: false,
        });
        if auto.busy || self.latency_run.is_some() || Instant::now() < auto.next {
            return;
        }
        auto.busy = true;
        let job = latency::Job {
            home: self.home.clone(),
            config,
            clock: self.clock.clone(),
            video_id: self.session.meta.video_id.clone(),
            start: auto.start,
        };
        let tx = self.msg_tx.clone();
        tokio::task::spawn_blocking(move || {
            let _ = tx.send(Msg::LatencyAuto(latency::measure(&job)));
        });
    }

    /// An automatic reading arrived (or failed: it is tried again, less and less often).
    pub(crate) fn latency_auto_done(&mut self, result: std::result::Result<f64, String>) {
        let interval = Duration::from_secs(u64::from(
            self.config.stream.auto_latency_interval_s.clamp(60, 3600),
        ));
        let manual = self.latency_run.is_some();
        let Some(auto) = &mut self.latency_auto else {
            return;
        };
        auto.busy = false;
        let result = result.and_then(|s| {
            (0.0..=latency::MAX_S)
                .contains(&s)
                .then_some(s)
                .ok_or_else(|| format!("counter read as {s:.0} s, ignored"))
        });
        auto.delay = if result.is_ok() {
            latency::RETRY
        } else {
            (auto.delay * 2).min(interval)
        };
        auto.next = Instant::now() + if result.is_ok() { interval } else { auto.delay };
        match result {
            Ok(_) if manual => {}
            Ok(s) => self.latency_record((s * 10.0).round() / 10.0, 1),
            Err(e) => self.notice = Some(format!("auto latency: {e}")),
        }
    }

    /// Ends the "Latency check" chapter by returning to the one before it.
    pub(super) fn latency_end(&mut self, run: LatencyRun) {
        if let Some(title) = run.resume {
            self.latency_chapter(title);
        }
    }

    /// Title of the chapter the stream is in now (last checkpoint, quest, ... so far).
    pub(crate) fn current_chapter(&self) -> String {
        let now = self.clock.now_ts();
        ac_template::chapters::candidates(&self.state, &self.config.stream)
            .into_iter()
            .filter(|c| c.0 <= now && c.1 != ac_template::chapters::BREAK)
            .max_by_key(|c| c.0)
            .map_or_else(|| self.config.stream.first_chapter_title.clone(), |c| c.1)
    }

    /// A chapter starting now, set by the streamer.
    pub(crate) fn latency_chapter(&mut self, title: String) {
        let pressed_at = self.clock.now_ts();
        self.emit_render(
            "tui",
            EventKind::Checkpoint {
                cid: ulid::Ulid::generate().to_string(),
                title,
                pressed_at,
                by: By::Tui,
                latency_corrected_s: None,
            },
        );
    }

    /// Seconds viewers are behind: measured, else `stream.default_latency_s`.
    pub(crate) fn latency(&self) -> f64 {
        self.state
            .latency_s
            .or(self.session.meta.anchors.latency_s)
            .unwrap_or(self.config.stream.default_latency_s)
    }

    pub(super) fn live_since(&self) -> Option<Timestamp> {
        let anchors = &self.session.meta.anchors;
        anchors.yt_actual_start.or(anchors.obs_stream_start)
    }
}
