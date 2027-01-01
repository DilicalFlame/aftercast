//! The checks before a session starts.

use super::*;

impl Controller {
    /// Pre-flight checklist (specs/02-cli-and-tui.md); failures stay red until resolved.
    pub(super) fn preflight(&self) -> Vec<Check> {
        let check = |label: &str, state, detail: String| Check {
            label: label.into(),
            state,
            detail,
            fix: String::new(),
        };
        let ok_if = |ok: bool| if ok { CheckState::Ok } else { CheckState::Fail };
        let local = self.local();
        let meta = &self.session.meta;
        let mut list = vec![
            check(
                "Config valid",
                CheckState::Ok,
                self.config_path.display().to_string(),
            ),
            check(
                "Templates found",
                ok_if(self.render_error.is_none()),
                self.render_error.clone().unwrap_or_default(),
            ),
            check(
                "YouTube signed in, broadcast resolved",
                CheckState::Ok,
                meta.video_id.clone(),
            ),
            check(
                "liveChatId present",
                ok_if(meta.live_chat_id.is_some()),
                String::new(),
            ),
        ];
        let obs = &self.config.obs;
        let connected = self.obs_scenes.is_some();
        let missing: Vec<&str> = obs
            .scenes
            .all()
            .into_iter()
            .filter(|s| {
                self.obs_scenes
                    .as_ref()
                    .is_some_and(|have| !have.iter().any(|h| h == s))
            })
            .collect();
        list.push(check("OBS connected", ok_if(connected), obs.url.clone()));
        list.push(check(
            "OBS scenes exist",
            match (connected, missing.is_empty()) {
                (false, _) => CheckState::Pending,
                (true, ok) => ok_if(ok),
            },
            if missing.is_empty() {
                String::new()
            } else {
                format!("missing: {}", missing.join(", "))
            },
        ));
        // Without a connection the output state is unknown, not failed.
        let output = |active: bool, required: bool| match (active, connected) {
            (true, _) => CheckState::Ok,
            (false, true) if required => CheckState::Fail,
            _ => CheckState::Pending,
        };
        // Streaming may start early (a connection costs nothing until the broadcast goes
        // live), so it is only a warning. The recording starts together with Go Live.
        let armed = self.go_live_armed() || (local && !self.begun);
        let streaming = self.state.obs_stream == Some(OutputState::Started);
        list.push(check(
            "OBS streaming",
            output(streaming, true),
            if streaming {
                String::new()
            } else {
                "starts by itself; Go Live starts it too".into()
            },
        ));
        let output = |active: bool, required: bool| match (active, armed) {
            (false, true) => CheckState::Pending,
            _ => output(active, required),
        };
        let note = |active: bool| {
            if armed && !active {
                if local {
                    "starts with Record".to_owned()
                } else {
                    "starts with Go Live".to_owned()
                }
            } else {
                String::new()
            }
        };
        let recording = matches!(
            self.state.obs_record,
            Some(OutputState::Started | OutputState::Resumed)
        );
        list.push(check(
            "OBS recording",
            output(recording, obs.require_recording),
            note(recording),
        ));
        {
            let begun = self.begun;
            let going = self.going_live;
            let (ready, receiving) = match &self.yt_status {
                None => (
                    check(
                        "YouTube broadcast ready",
                        CheckState::Pending,
                        String::new(),
                    ),
                    check(
                        "YouTube receiving video",
                        CheckState::Pending,
                        String::new(),
                    ),
                ),
                Some(s) => {
                    let ready = match s.life_cycle.as_str() {
                        "created" | "complete" | "revoked" => CheckState::Fail,
                        _ => CheckState::Ok,
                    };
                    let receiving = match (s.stream.as_deref(), s.health.as_deref()) {
                        (Some("active"), Some("bad")) => CheckState::Fail,
                        (Some("active"), Some("good" | "ok")) => CheckState::Ok,
                        (Some("active"), _) => CheckState::Pending,
                        _ if !begun || going => CheckState::Pending,
                        _ => CheckState::Fail,
                    };
                    (
                        check("YouTube broadcast ready", ready, s.life_cycle.clone()),
                        check(
                            "YouTube receiving video",
                            receiving,
                            match (receiving, s.health.as_deref()) {
                                (CheckState::Pending, _) if !begun => "starts with Go Live".into(),
                                (_, Some(h)) => format!("stream health: {h}"),
                                _ => String::new(),
                            },
                        ),
                    )
                }
            };
            list.extend([ready, receiving]);
        }
        if obs.record_into_session && matches!(self.obs, obs::ObsLink::Real(_)) {
            list.push(match (&self.record_dir, connected) {
                (Some(dir), _) => check("Recording into the session", CheckState::Ok, dir.clone()),
                (None, true) => check(
                    "Recording into the session",
                    CheckState::Pending,
                    "OBS keeps its own folder".into(),
                ),
                (None, false) => check(
                    "Recording into the session",
                    CheckState::Pending,
                    String::new(),
                ),
            });
        }
        // The mic OBS hears: muted is the classic silent stream.
        let mic = self.obs_media.audio.iter().find(|a| a.is_mic());
        list.push(match (connected, mic) {
            (true, Some(m)) if m.muted => {
                check("Mic live", CheckState::Fail, format!("{} is muted", m.name))
            }
            (true, Some(m)) => check("Mic live", CheckState::Ok, m.name.clone()),
            (true, None) => check(
                "Mic live",
                CheckState::Pending,
                "no mic input in OBS".into(),
            ),
            (false, _) => check("Mic live", CheckState::Pending, String::new()),
        });
        let remaining = self.yt.quota().remaining(self.clock.now_ts());
        let reserve = self.config.youtube.daily_quota_reserve;
        list.push(check(
            "Quota remaining >= reserve",
            ok_if(remaining >= i64::from(reserve)),
            format!("{remaining} left, reserve {reserve}"),
        ));
        list.push(match &self.server {
            Ok(addr) => check(
                "Overlay server listening",
                CheckState::Ok,
                format!("http://{addr}/overlay/<name>"),
            ),
            Err(e) => check("Overlay server listening", CheckState::Fail, e.clone()),
        });
        if self.config.capture.keys {
            list.push(match &self.capture.hook {
                Some(Ok(())) => check("Key capture running", CheckState::Ok, String::new()),
                Some(Err(e)) => check("Key capture running", CheckState::Fail, e.clone()),
                None => check(
                    "Key capture running",
                    CheckState::Pending,
                    "starts with the TUI".into(),
                ),
            });
        }
        if self.config.capture.shell {
            // Optional: shown, never red.
            let spool = self.home.path(&self.config.capture.shell_spool);
            let recent = fs::metadata(&spool)
                .and_then(|m| m.modified())
                .is_ok_and(|t| t.elapsed().is_ok_and(|age| age.as_secs() < 24 * 3600));
            list.push(if recent {
                check(
                    "Shell hook seen in last 24 h",
                    CheckState::Ok,
                    String::new(),
                )
            } else {
                check(
                    "Shell hook seen in last 24 h",
                    CheckState::Pending,
                    "optional".into(),
                )
            });
        }
        if local {
            list.retain(|c| {
                !c.label.starts_with("YouTube")
                    && ![
                        "liveChatId present",
                        "OBS streaming",
                        "Quota remaining >= reserve",
                    ]
                    .contains(&c.label.as_str())
            });
        }
        // How to fix what is not fine yet. A check the TUI fixes with a key (R, S, M)
        // says what the key does.
        let port = self.config.overlay.port;
        for c in list.iter_mut().filter(|c| c.state != CheckState::Ok) {
            c.fix = match (c.label.as_str(), connected) {
                ("Templates found", _) => "fix the README (r) or templates".into(),
                ("liveChatId present", _) => "turn on live chat in YouTube Studio".into(),
                ("OBS connected", _) => "start OBS, enable its WebSocket server".into(),
                ("OBS scenes exist", true) => "create them in OBS, or rename in Settings".into(),
                ("OBS streaming", true) => "start streaming".into(),
                ("OBS recording", true) if !armed => "start recording".into(),
                ("YouTube broadcast ready", _) => {
                    "finish the stream setup in YouTube Studio".into()
                }
                ("YouTube receiving video", _) if c.state == CheckState::Fail => {
                    "check OBS's stream settings and key".into()
                }
                ("Mic live", true) if mic.is_some() => "unmute the mic".into(),
                ("Mic live", true) => "add a mic input in OBS".into(),
                ("Recording into the session", true) => "needs OBS 30.2+".into(),
                ("Quota remaining >= reserve", _) => {
                    "wait for the reset, or lower the reserve".into()
                }
                ("Overlay server listening", _) => format!("port {port} taken: set overlay.port"),
                ("Key capture running", _) if c.state == CheckState::Fail => {
                    "off in Settings › Capture, or restart".into()
                }
                ("Shell hook seen in last 24 h", _) => "aftercast shell-hook pwsh".into(),
                _ => String::new(),
            };
        }
        list
    }

    /// Go Live is on offer: a real broadcast that has not started yet.
    pub(super) fn go_live_armed(&self) -> bool {
        !self.begun && self.state.stream == Some(StreamStatus::Upcoming)
    }
}
