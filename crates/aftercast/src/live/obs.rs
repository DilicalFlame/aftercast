//! OBS in the controller (specs/07-obs.md): scene control for BRB/privacy, scene changes
//! from any source, stream/record anchors and `media/recordings.json`.

pub(crate) mod keeper;
mod launch;
mod output;
mod scenes;
mod sound;

pub(crate) use launch::*;

use ac_core::event::{By, EventKind, OutputState, ServiceStatus, Source, StreamStatus};
use ac_core::recordings::Reconciled;
use ac_core::session::Status;
use std::sync::Arc;

use ac_obs::{Request, Snapshot, Update};
use tokio::sync::mpsc;

use super::{Controller, Msg, by_src};

/// How the controller reaches OBS.
pub enum ObsLink {
    Real(mpsc::UnboundedSender<Request>),
    /// `--mock`: scene switches are echoed back through the controller's own queue, in
    /// order with script commands, like OBS reports them.
    Fake {
        msgs: mpsc::UnboundedSender<Msg>,
        obs: Box<super::fake::Fake>,
    },
}

/// The URLs our overlay pages have in OBS Browser sources.
fn overlay_prefixes(port: u16) -> Vec<String> {
    ["127.0.0.1", "localhost"]
        .map(|host| format!("http://{host}:{port}/overlay/"))
        .to_vec()
}

impl Controller {
    pub(super) fn on_obs(&mut self, update: Update) {
        match update {
            Update::Connected(snapshot) => self.obs_connected(snapshot),
            Update::Down { error, retry_in } => {
                self.obs_scenes = None;
                self.obs_media = Arc::default();
                self.pending_scenes.clear();
                // One error per outage, not one per retry.
                if self.state.services.get("obs") != Some(&ServiceStatus::Down) {
                    self.emit(
                        "obs",
                        EventKind::ServiceError {
                            service: "obs".into(),
                            error: Some(error),
                            retry_in_s: retry_in.as_secs_f64(),
                        },
                    );
                    self.service_state("obs", ServiceStatus::Down);
                }
            }
            Update::Scene(to) => {
                // Our own switch: BRB/privacy events were already emitted. Switches before it
                // never came (with a stream delay, privacy on cancels a waiting switch).
                if let Some(i) = self.pending_scenes.iter().position(|s| *s == to) {
                    self.pending_scenes.drain(..=i);
                    self.scene_changed(to, false);
                } else {
                    self.scene_changed(to, true);
                }
            }
            Update::Media(mut media) => {
                media.scenes = crate::scenes::ordered(&self.home, media.scenes);
                self.obs_scenes = Some(media.scenes.clone());
                self.obs_media = Arc::new(media);
            }
            Update::SceneRenamed { from, to } => self.scene_renamed(from, to),
            Update::Studio(on) => Arc::make_mut(&mut self.obs_media).studio = on,
            Update::Camera(on) => Arc::make_mut(&mut self.obs_media).camera = on,
            Update::Mute { input, muted } => {
                let media = Arc::make_mut(&mut self.obs_media);
                if let Some(a) = media.audio.iter_mut().find(|a| a.name == input)
                    && a.muted != muted
                {
                    a.muted = muted;
                    self.emit("obs", EventKind::ObsMute { input, muted });
                }
            }
            Update::Volume { input, db } => {
                let media = Arc::make_mut(&mut self.obs_media);
                if let Some(a) = media.audio.iter_mut().find(|a| a.name == input) {
                    a.volume_db = db;
                }
            }
            Update::ItemEnabled { scene, id, enabled } => {
                let media = Arc::make_mut(&mut self.obs_media);
                if let Some(item) = media
                    .items
                    .iter_mut()
                    .find(|i| i.scene == scene && i.id == id)
                    && item.enabled != enabled
                {
                    item.enabled = enabled;
                    let source = item.source.clone();
                    // The pointer flips the facecam all the time; that is not an event.
                    let cam = &self.config.obs.facecam;
                    if cam.enabled && source == cam.source {
                        return;
                    }
                    self.emit(
                        "obs",
                        EventKind::ObsSource {
                            scene,
                            source,
                            visible: enabled,
                        },
                    );
                }
            }
            Update::Place {
                scene,
                id,
                rect,
                canvas,
            } => self.facecam_place = Some((scene, id, rect, canvas)),
            Update::Screen { scene, id, index } => self.facecam_screen = Some((scene, id, index)),
            Update::RecordDirectory(dir) => self.record_dir = Some(dir),
            Update::Stats(s) => self.rec_stats = Some(s),
            Update::Levels(levels) => {
                if let Ok(mut map) = self.obs_levels.lock() {
                    map.clear();
                    map.extend(levels);
                }
            }
            Update::Items(detail) => self.obs_items = Arc::new(detail),
            Update::Source(detail) => self.obs_source = Arc::new(detail),
            Update::Shot(image) => {
                if let Ok(mut g) = self.shot_slot.lock() {
                    *g = image;
                }
            }
            Update::Stream(state) => {
                self.stream_changed(state);
                self.quit_ready();
            }
            Update::Record { state, path } => {
                self.record_changed(state, path);
                self.quit_ready();
            }
            Update::Failed(error) => {
                self.pending_scenes.pop_front();
                self.notice = Some(format!("OBS: {error}"));
            }
        }
    }

    /// Quitting from Home waited for this: OBS has stopped the stream and let go of the
    /// recording's file.
    fn quit_ready(&mut self) {
        let busy = |s: Option<OutputState>, on: &[OutputState]| s.is_some_and(|s| on.contains(&s));
        if self.quit_by.is_some()
            && !busy(
                self.state.obs_record,
                &[
                    OutputState::Started,
                    OutputState::Resumed,
                    OutputState::Paused,
                ],
            )
            && !busy(
                self.state.obs_stream,
                &[OutputState::Started, OutputState::Reconnecting],
            )
        {
            self.done = true;
        }
    }

    /// Reconciles session state with what OBS reports after a (re)connect.
    fn obs_connected(&mut self, mut snap: Snapshot) {
        snap.scenes = crate::scenes::ordered(&self.home, snap.scenes);
        snap.media.scenes.clone_from(&snap.scenes);
        self.service_state("obs", ServiceStatus::Ok);
        self.obs_scenes = Some(snap.scenes);
        self.readied = None; // a new connection starts without
        self.obs_media = Arc::new(snap.media);
        let now = self.output_now();
        // Overlay pages OBS loaded while aftercast was down show an error and never retry.
        self.refresh_overlays();
        // The overlay editor shows what OBS shows through its Virtual Camera.
        if self.samples || self.rehearse {
            self.obs_request(Request::StartVirtualCam);
        }
        if let Some(scene) = snap.scene {
            self.scene_changed(scene, true);
        }
        self.auto_stream();

        let streaming = matches!(
            self.state.obs_stream,
            Some(OutputState::Started | OutputState::Reconnecting)
        );
        if snap.stream.active && !streaming {
            let anchors = &mut self.session.meta.anchors;
            if anchors.obs_stream_start.is_none() {
                anchors.obs_stream_start = Some(now.add_secs(-snap.stream.duration_s));
                self.save_session();
            }
            self.emit(
                "obs",
                EventKind::ObsStream {
                    state: OutputState::Started,
                },
            );
            self.stream_restarted();
        } else if !snap.stream.active && streaming {
            self.stream_changed(OutputState::Stopped);
        }

        let rec = snap.record;
        match self
            .recordings
            .reconcile(rec.active, rec.paused, rec.duration_s, now)
        {
            Reconciled::Started => {
                let start = self.recordings.open().map(|r| r.start);
                let anchors = &mut self.session.meta.anchors;
                anchors.obs_record_start = anchors.obs_record_start.or(start);
                self.time_from_recording(start);
            }
            Reconciled::Stopped => tracing::warn!("recording stopped while OBS was unreachable"),
            Reconciled::Unchanged => {}
        }
        let want = match (rec.active, rec.paused) {
            (false, _) => OutputState::Stopped,
            (true, true) => OutputState::Paused,
            (true, false) if self.state.obs_record == Some(OutputState::Paused) => {
                OutputState::Resumed
            }
            (true, false) => OutputState::Started,
        };
        let have = match self.state.obs_record {
            None => OutputState::Stopped,
            Some(OutputState::Resumed) => OutputState::Started,
            Some(s) => s,
        };
        if want != have {
            self.emit(
                "obs",
                EventKind::ObsRecord {
                    state: want,
                    path: None,
                },
            );
        }
        self.save_recordings();
    }

    /// A recording has no broadcast: chapters are timed from the recording's start.
    // ponytail: a paused recording shifts later chapter times; map through the recordings if
    // that is ever used.
    fn time_from_recording(&mut self, start: Option<ac_core::time::Timestamp>) {
        if self.local() {
            let anchors = &mut self.session.meta.anchors;
            anchors.yt_actual_start = anchors.yt_actual_start.or(start);
            self.save_session();
        }
    }

    /// Sends a request to OBS; the mock echoes what OBS would report back.
    pub(super) fn obs_request(&mut self, request: Request) {
        let sent = match &mut self.obs {
            ObsLink::Real(tx) => tx.send(request).is_ok(),
            ObsLink::Fake { msgs, obs, .. } => obs
                .answer(request)
                .into_iter()
                .all(|echo| msgs.send(Msg::Obs(echo)).is_ok()),
        };
        if !sent {
            self.notice = Some("OBS is not connected".into());
        }
    }

    /// The cameras and screens of a scene that is edited run too, as long as another is on and
    /// nobody watches or records: what is done to a scene on air must not wait for studio mode.
    fn keep_ready(&mut self) {
        let free = self.obs_scenes.is_some() && !self.obs_media.studio && !self.on_air();
        let edited = self.watch_scene.as_ref().map(|(scene, _)| scene.as_str());
        let want = to_ready(edited, self.state.scene.as_deref(), free).map(str::to_owned);
        if want != self.readied {
            self.readied.clone_from(&want);
            self.obs_request(Request::Ready(want));
        }
    }

    /// Whether anybody watches, or it is recorded: OBS's own stream and recording count too.
    pub(super) fn on_air(&self) -> bool {
        let on = |s: Option<OutputState>| s.is_some_and(|s| !matches!(s, OutputState::Stopped));
        (self.begun && !self.state.ended && !self.samples)
            || on(self.state.obs_stream)
            || on(self.state.obs_record)
    }

    /// Every 100 ms: hides the facecam while the mouse pointer is over it, shows it again a
    /// moment after the pointer left (`[obs.facecam]`).
    pub(super) fn pointer_tick(&mut self) {
        // The scene the editor looks at is listed again about once a second.
        self.watch_tick = (self.watch_tick + 1) % 10;
        if self.watch_tick == 0
            && let Some((scene, until)) = self.watch_scene.clone()
        {
            if crate::live::Instant::now() < until {
                self.obs_request(Request::Items { scene });
            } else {
                self.watch_scene = None;
            }
        }
        self.keep_ready();
        // A few pictures a second of the scene being edited.
        if self.watch_tick % 3 == 1
            && let Some((scene, clear, until)) = self.watch_shot.clone()
        {
            if crate::live::Instant::now() < until {
                self.obs_request(Request::Shot { scene, clear });
            } else {
                self.watch_shot = None;
            }
        }
        if self.watch_tick == 5
            && let Some((name, until)) = self.watch_source.clone()
        {
            if crate::live::Instant::now() < until {
                self.obs_request(Request::Source { name });
            } else {
                self.watch_source = None;
            }
        }
        let cam = &self.config.obs.facecam;
        // In studio mode viewers would get it only with everything else that waits to be put on.
        if !cam.enabled || self.obs_scenes.is_none() || self.obs_media.studio {
            // Switched off meanwhile: the camera must not stay hidden.
            if self.facecam_hidden.is_some() {
                self.facecam_release();
            }
            return;
        }
        let Some((px, py)) = ac_capture::pointer::pointer() else {
            return;
        };
        if self
            .screens
            .as_ref()
            .is_none_or(|(t, _)| t.elapsed() >= std::time::Duration::from_secs(3))
        {
            self.screens = Some((tokio::time::Instant::now(), ac_capture::pointer::screens()));
        }
        let scene = self.state.scene.clone().unwrap_or_default();
        let item = self.obs_media.item(&scene, &cam.source).cloned();
        // The camera's place comes from OBS, scene by scene: asked again each second (and at
        // once in a new scene), since it can be moved or resized any time.
        let mut rect = cam.rect();
        let mut canvas = (1920.0, 1080.0);
        if cam.auto
            && let Some(item) = &item
        {
            let known = self
                .facecam_place
                .as_ref()
                .filter(|p| p.0 == item.scene && p.1 == item.id);
            if let Some(p) = known {
                (rect, canvas) = (p.2, p.3);
            }
            let unknown = known.is_none();
            let stale = self
                .facecam_asked
                .is_none_or(|t| t.elapsed() >= std::time::Duration::from_secs(1));
            if stale || unknown {
                self.facecam_asked = Some(tokio::time::Instant::now());
                self.obs_request(Request::Place {
                    scene: item.scene.clone(),
                    id: item.id,
                });
                if self.config.obs.facecam.monitor == 0 {
                    self.obs_request(Request::Screen {
                        scene: item.scene.clone(),
                    });
                }
            }
        }
        // The screen OBS captures in this scene (asked with the camera's place).
        let on_air = self
            .facecam_screen
            .as_ref()
            .filter(|s| s.0 == scene)
            .map_or((None, None), |s| (s.1.as_deref(), s.2));
        let cam = &self.config.obs.facecam;
        let screens = self.screens.as_ref().map_or(&[][..], |s| &s.1[..]);
        let Some(screen) = ac_capture::pointer::choose(screens, cam.monitor, on_air.0, on_air.1)
        else {
            return;
        };
        let (fx, fy) = screen.fraction(px, py);
        let over = cam.over(rect, fx * canvas.0, fy * canvas.1);
        let seen = format!(
            "scene {scene:?} source found {} auto {} screen {} (OBS capture: id {:?}, index {:?}) of {} rect {rect:?} canvas {canvas:?}",
            item.is_some(),
            cam.auto,
            screen.name,
            on_air.0,
            on_air.1,
            screens.len(),
        );
        if seen != self.facecam_logged {
            tracing::info!("facecam: {seen}");
            self.facecam_logged = seen;
        }
        let back = std::time::Duration::from_millis(cam.return_ms.into());
        match self.hover.step(over, std::time::Instant::now(), back) {
            Some(true) => {
                tracing::info!(
                    "facecam: pointer over it at {fx:.2},{fy:.2} of {}",
                    screen.name
                );
                // A camera the owner already hid stays theirs.
                if let Some(item) = item.filter(|i| i.enabled) {
                    self.facecam_hidden = Some((item.scene.clone(), item.id));
                    self.obs_request(Request::Hidden(self.facecam_hidden.clone()));
                    self.obs_request(Request::ItemEnabled {
                        scene: item.scene,
                        id: item.id,
                        enabled: false,
                    });
                }
            }
            Some(false) => self.facecam_release(),
            None => {}
        }
    }

    fn save_recordings(&mut self) {
        self.session.meta.anchors.recordings = self.recordings.files.clone();
        if let Err(e) = self.recordings.save(&self.session.recordings_file()) {
            tracing::error!("saving recordings.json: {e}");
        }
        self.save_session();
    }
}

/// The scene OBS has to run beside the one that is `on`, if it is `free` to.
fn to_ready<'a>(edited: Option<&'a str>, on: Option<&str>, free: bool) -> Option<&'a str> {
    edited.filter(|s| free && on.is_some_and(|on| on != *s))
}

#[cfg(test)]
mod tests;
