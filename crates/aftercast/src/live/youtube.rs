//! YouTube beside the session: the stream found, taken live, and asked how it is.

use super::*;

/// No link given: take the channel's live or upcoming broadcast. With none ready, copy the
/// Studio link to the clipboard and wait for one to appear. If YouTube can't be asked, fall
/// back to resuming the last session.
pub(super) async fn find_stream(yt: &Client, home: &Home, copy: bool) -> Result<String> {
    match yt.find_broadcast().await {
        Ok(Some(id)) => return Ok(id),
        Ok(None) => {}
        Err(e) => return last_session_video(home).or(Err(e.into())),
    }
    let studio = format!(
        "https://studio.youtube.com/channel/{}/livestreaming",
        yt.my_channel().await?.id
    );
    let copied = copy && copy_to_clipboard(&studio);
    eprintln!(
        "No stream is ready to start. Create one in YouTube Studio:
  {studio}"
    );
    if copied {
        eprintln!("(link copied to the clipboard)");
    }
    eprintln!("Waiting for it; Ctrl+C to quit.");
    loop {
        sleep(Duration::from_secs(20)).await;
        if let Some(id) = yt.find_broadcast().await? {
            return Ok(id);
        }
    }
}

/// Takes the broadcast live: waits until YouTube receives the video, then moves it to
/// `testing` and `live` (a broadcast without a monitor stream goes straight to live), then
/// ends; `watch_status` keeps reporting.
pub(super) async fn take_live(yt: Arc<Client>, id: String, tx: mpsc::UnboundedSender<Msg>) {
    let giveup = Instant::now() + Duration::from_secs(180);
    let mut transitions = 0;
    loop {
        let status = yt.live_status(&id).await;
        let mut note = None;
        let mut done = false;
        if let Ok(s) = &status
            && s.life_cycle == "live"
        {
            done = true;
        } else if let Ok(s) = &status {
            if s.stream.as_deref() == Some("active") && transitions < 6 {
                let target = match s.life_cycle.as_str() {
                    "ready" => Some("testing"),
                    "testing" => Some("live"),
                    _ => None,
                };
                if let Some(target) = target {
                    transitions += 1;
                    let mut result = yt.transition(&id, target).await;
                    if target == "testing"
                        && matches!(&result, Err(ac_youtube::Error::Api { reason, .. }) if reason == "invalidTransition")
                    {
                        result = yt.transition(&id, "live").await;
                    }
                    if let Err(e) = result {
                        note = Some(format!("YouTube refused {target}: {e}"));
                    }
                }
            }
            if Instant::now() > giveup {
                note = Some(format!(
                    "YouTube is not live after 3 minutes ({}, stream {}); check OBS, or go live in Studio",
                    s.life_cycle,
                    s.stream.as_deref().unwrap_or("not bound")
                ));
                done = true;
            }
        }
        if tx
            .send(Msg::YtStatus(status.map_err(|e| e.to_string()), note))
            .is_err()
            || done
        {
            return;
        }
        sleep(Duration::from_secs(5)).await;
    }
}

/// Reports the broadcast and stream health: every 30 s while the session has not started
/// (the streaming may start early), every 60 s after. Ends with the UI.
pub(super) async fn watch_status(
    yt: Arc<Client>,
    id: String,
    begun: Arc<std::sync::atomic::AtomicBool>,
    tx: mpsc::UnboundedSender<Msg>,
) {
    use std::sync::atomic::Ordering;
    loop {
        let status = yt.live_status(&id).await.map_err(|e| e.to_string());
        if tx.send(Msg::YtStatus(status, None)).is_err() {
            return;
        }
        sleep(Duration::from_secs(if begun.load(Ordering::Relaxed) {
            60
        } else {
            30
        }))
        .await;
    }
}

/// Polls `videos.list` (30 s while upcoming, 60 s while live) until the stream ends.
pub(super) async fn poll(
    yt: Arc<Client>,
    id: String,
    mut content: LiveContent,
    tx: mpsc::UnboundedSender<Msg>,
) {
    loop {
        let wait = if content == LiveContent::Upcoming {
            30
        } else {
            60
        };
        sleep(Duration::from_secs(wait)).await;
        let result = yt.video(&id).await;
        let ended = result.as_ref().is_ok_and(|b| b.actual_end.is_some());
        if let Ok(b) = &result {
            content = b.content;
        }
        if tx
            .send(Msg::Broadcast(result.map_err(|e| e.to_string())))
            .is_err()
            || ended
        {
            return;
        }
    }
}

impl Controller {
    /// Applies a `videos.list` result: anchors, live/ended status, service state.
    pub(super) fn on_broadcast(&mut self, result: Result<Broadcast, String>) {
        let broadcast = match result {
            Ok(b) => b,
            Err(error) => {
                self.service_state("youtube", ServiceStatus::Retrying);
                self.emit(
                    "youtube",
                    EventKind::ServiceError {
                        service: "youtube".into(),
                        error: Some(error),
                        retry_in_s: 60.0,
                    },
                );
                return;
            }
        };
        self.service_state("youtube", ServiceStatus::Ok);
        self.auto_stream();
        self.viewers = broadcast.viewers;
        self.most_viewers = self.most_viewers.max(broadcast.viewers.unwrap_or(0));
        let anchors = &mut self.session.meta.anchors;
        let mut changed = false;
        // actualStartTime never changes for a video; keep the first one seen.
        if anchors.yt_actual_start.is_none() && broadcast.actual_start.is_some() {
            anchors.yt_actual_start = broadcast.actual_start;
            changed = true;
        }
        if broadcast.actual_end.is_some() && anchors.yt_actual_end != broadcast.actual_end {
            anchors.yt_actual_end = broadcast.actual_end;
            changed = true;
        }
        if broadcast.chat_id.is_some() && self.session.meta.live_chat_id.is_none() {
            self.session.meta.live_chat_id = broadcast.chat_id.clone();
            changed = true;
        }
        if changed {
            self.save_session();
        }

        let status = match (broadcast.content, broadcast.actual_end) {
            (_, Some(_)) => StreamStatus::Ended,
            (LiveContent::Upcoming, None) => StreamStatus::Upcoming,
            _ => StreamStatus::Live,
        };
        if self.state.stream == Some(status) || self.state.ended {
            return;
        }
        if status == StreamStatus::Ended {
            self.emit(
                "youtube",
                EventKind::StreamEnded {
                    source: Source::Youtube,
                },
            );
            self.set_status(Status::Ended);
        } else {
            self.emit(
                "youtube",
                EventKind::StreamStatus {
                    status,
                    source: Source::Youtube,
                },
            );
            if status == StreamStatus::Live {
                self.set_status(Status::Live);
            }
        }
    }

    pub(super) fn service_state(&mut self, service: &str, state: ServiceStatus) {
        if self.state.services.get(service) != Some(&state) {
            self.emit(
                service,
                EventKind::ServiceState {
                    service: service.into(),
                    state,
                },
            );
        }
    }
}
