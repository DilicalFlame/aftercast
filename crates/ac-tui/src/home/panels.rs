//! Its panels: sound, sources, YouTube, the state of things, the session.

use super::*;

impl Ctx<'_> {
    /// The shown scene's audio: a meter, level, volume and mute per input.
    pub(super) fn mixer(&self, width: u16) -> Section {
        let audio = scene_audio(self.view, &self.scene);
        if audio.is_empty() {
            return (vec![Line::styled("no audio", Style::new().fg(FAINT))], None);
        }
        let lit_item = self.focused(Card::Mixer);
        let mut lines = Vec::new();
        let mut focus = None;
        for (name, line) in self.meters(&audio, width) {
            let on = lit_item == Some(Item::Audio(name));
            if on {
                focus = Some(lines.len());
            }
            lines.push(lit(line, on, width));
        }
        (lines, focus)
    }

    /// Meter rows for `audio`, each with its input's name.
    pub(super) fn meters(&self, audio: &[&Audio], width: u16) -> Vec<(String, Line<'static>)> {
        let levels = self
            .view
            .levels
            .lock()
            .map(|m| m.clone())
            .unwrap_or_default();
        let name_width = audio
            .iter()
            .map(|a| a.name.chars().count())
            .max()
            .unwrap_or(0)
            .min(22);
        // " name  " + "▕bar▏" + " -38dB" + "  -12" + "  muted": the meter gives way first.
        let bar = usize::from(width)
            .saturating_sub(name_width + 23)
            .clamp(4, 24);
        audio
            .iter()
            .map(|a| {
                let level = levels.get(&a.name).copied();
                let mut spans = vec![
                    Span::raw(" "),
                    Span::styled(
                        format!("{:<name_width$.name_width$}  ", a.name),
                        Style::new().fg(TEXT),
                    ),
                ];
                spans.extend(meter(level, a.muted, bar));
                spans.push(Span::styled(
                    match level {
                        Some(db) if db > -60.0 && !a.muted => format!(" {db:>3.0}dB"),
                        _ => "      ".to_owned(),
                    },
                    Style::new().fg(MUTED),
                ));
                spans.push(Span::styled(
                    format!("  {:+.0}", a.volume_db),
                    Style::new().fg(FAINT),
                ));
                if a.muted {
                    spans.push(Span::styled("  muted", Style::new().fg(ACCENT).bold()));
                }
                (a.name.clone(), Line::from(spans))
            })
            .collect()
    }

    /// The shown scene's sources as switches.
    pub(super) fn sources(&self, width: u16) -> Section {
        let lit_item = self.focused(Card::Sources);
        let mut lines = Vec::new();
        let mut focus = None;
        for item in self.view.obs.sources_in(&self.scene) {
            let (mark, style) = if item.enabled {
                ("━━●", Style::new().fg(OK))
            } else {
                ("●━━", Style::new().fg(FAINT))
            };
            let line = Line::from(vec![
                Span::raw(" "),
                Span::styled(format!("{mark} "), style),
                Span::styled(
                    item.source.clone(),
                    Style::new().fg(if item.enabled { TEXT } else { MUTED }),
                ),
            ]);
            let on = lit_item
                == Some(Item::Source {
                    scene: self.scene.clone(),
                    source: item.source.clone(),
                });
            if on {
                focus = Some(lines.len());
            }
            lines.push(lit(line, on, width));
        }
        if lines.is_empty() {
            lines.push(Line::styled("no sources", Style::new().fg(FAINT)));
        }
        (lines, focus)
    }

    /// YouTube side: the broadcast state and visibility, whether video arrives and how
    /// healthy it is, and what YouTube flags.
    pub(super) fn youtube(&self, width: u16) -> Vec<Line<'static>> {
        let row = |label: &str, value: Vec<Span<'static>>| {
            let mut spans = vec![Span::styled(
                format!(" {label:<11}"),
                Style::new().fg(MUTED),
            )];
            spans.extend(value);
            crate::truncate(Line::from(spans), usize::from(width))
        };
        let dot = |color: Color, text: String| Span::styled(text, Style::new().fg(color));
        if self.view.meta.video_id.is_empty() {
            return vec![row("Broadcast", vec![dot(MUTED, "none: recording".into())])];
        }
        let Some(yt) = &self.view.youtube else {
            return vec![row(
                "Broadcast",
                vec![dot(MUTED, format!("{} asking", self.spin))],
            )];
        };
        let broadcast = match yt.life_cycle.as_str() {
            "live" | "liveStarting" => dot(ACCENT, "● live".into()),
            "testing" | "testStarting" => dot(INFO, "● testing".into()),
            "ready" => dot(OK, "● ready".into()),
            "created" => dot(WARN, "○ created, no stream bound".into()),
            "complete" => dot(MUTED, "■ ended".into()),
            other => dot(MUTED, other.to_owned()),
        };
        let mut lines = vec![row("Broadcast", vec![broadcast])];
        if let Some(p) = &yt.privacy {
            let color = match p.as_str() {
                "public" => OK,
                "unlisted" => INFO,
                _ => WARN,
            };
            lines.push(row("Visibility", vec![dot(color, p.clone())]));
        }
        if let Some(start) = yt.scheduled_start
            && !matches!(yt.life_cycle.as_str(), "live" | "complete")
        {
            let mins = (start.secs_since(self.now) / 60.0).round() as i64;
            let at = start
                .datetime()
                .with_timezone(&chrono::Local)
                .format("%H:%M")
                .to_string();
            let when = match mins {
                m if m > 0 => format!("{at}  in {m} min"),
                0 => format!("{at}  now"),
                m => format!("{at}  {} min ago", -m),
            };
            lines.push(row("Scheduled", vec![dot(TEXT, when)]));
        }
        let ingest = match (yt.stream.as_deref(), yt.health.as_deref()) {
            (None, _) => dot(WARN, "no stream bound".into()),
            (Some("active"), Some("good")) => dot(OK, "● receiving · good".into()),
            (Some("active"), Some("ok")) => dot(OK, "● receiving · ok".into()),
            (Some("active"), Some("bad")) => dot(ACCENT, "✖ receiving · bad".into()),
            (Some("active"), _) => dot(WARN, "● receiving · no data yet".into()),
            _ => dot(MUTED, "○ waiting for video".into()),
        };
        lines.push(row("Ingest", vec![ingest]));
        let video: Vec<&str> = [yt.resolution.as_deref(), yt.frame_rate.as_deref()]
            .into_iter()
            .flatten()
            .collect();
        if !video.is_empty() {
            lines.push(row("Video", vec![dot(TEXT, video.join(" · "))]));
        }
        let mut options = Vec::new();
        if let Some(l) = &yt.latency {
            options.push(format!("{l} latency"));
        }
        if let Some(dvr) = yt.dvr {
            options.push(format!("DVR {}", if dvr { "on" } else { "off" }));
        }
        if !options.is_empty() {
            lines.push(row("Options", vec![dot(TEXT, options.join(" · "))]));
        }
        let auto: Vec<String> = [("start", yt.auto_start), ("stop", yt.auto_stop)]
            .into_iter()
            .filter_map(|(name, on)| Some(format!("{name} {}", if on? { "on" } else { "off" })))
            .collect();
        if !auto.is_empty() {
            lines.push(row("Auto", vec![dot(TEXT, auto.join(" · "))]));
        }
        for issue in &yt.issues {
            lines.push(crate::truncate(
                Line::from(vec![
                    Span::styled(" ⚠ ", Style::new().fg(WARN)),
                    Span::styled(issue.clone(), Style::new().fg(WARN)),
                ]),
                usize::from(width),
            ));
        }
        lines
    }

    /// What is live: stream, OBS, services, keys, quota and latency.
    pub(super) fn status(&self, width: u16) -> Vec<Line<'static>> {
        let view = self.view;
        let state = &view.state;
        let anchors = &view.meta.anchors;
        let service = |name: &str| match state.services.get(name) {
            Some(ServiceStatus::Ok) => Span::styled("●", Style::new().fg(OK)),
            Some(ServiceStatus::Retrying) => Span::styled(self.spin, Style::new().fg(WARN)),
            Some(ServiceStatus::Down) => Span::styled("✖", Style::new().fg(ACCENT).bold()),
            None => Span::styled(self.spin, Style::new().fg(MUTED)),
        };
        let stream = match state.stream {
            Some(StreamStatus::Live) if !state.ended => {
                let since = anchors
                    .yt_actual_start
                    .map(|s| hms(anchors.yt_actual_end.unwrap_or(self.now).secs_since(s)))
                    .unwrap_or_default();
                Span::styled(format!("● LIVE {since}"), Style::new().fg(ACCENT).bold())
            }
            Some(StreamStatus::Upcoming) => Span::styled("○ upcoming", Style::new().fg(WARN)),
            _ if state.ended => Span::styled("■ ended", Style::new().fg(MUTED)),
            _ => Span::styled("○ offline", Style::new().fg(MUTED)),
        };
        let obs = if state.services.get("obs") == Some(&ServiceStatus::Ok) {
            let rec = match state.obs_record {
                Some(OutputState::Started | OutputState::Resumed) => {
                    Span::styled("  ● REC", Style::new().fg(ACCENT).bold())
                }
                Some(OutputState::Paused) => Span::styled("  ‖ REC", Style::new().fg(WARN)),
                _ => Span::styled("  ○ REC", Style::new().fg(FAINT)),
            };
            vec![
                Span::styled(
                    state.scene.clone().unwrap_or_else(|| "?".into()),
                    Style::new().fg(TEXT),
                ),
                rec,
            ]
        } else {
            vec![service("obs")]
        };
        let keys = match view.keys {
            KeysStatus::Off => Span::styled("off", Style::new().fg(FAINT)),
            KeysStatus::Error => Span::styled("✖", Style::new().fg(ACCENT)),
            _ if state.privacy => Span::styled("paused", Style::new().fg(WARN)),
            KeysStatus::Starting => Span::styled(self.spin, Style::new().fg(MUTED)),
            KeysStatus::On => {
                Span::styled(crate::sparkline(&view.keys_per_min), Style::new().fg(INFO))
            }
        };
        let latency = if view.latency_running {
            Span::styled(self.spin, Style::new().fg(WARN))
        } else {
            Span::styled(format!("{:.1}s", view.latency_s), Style::new().fg(TEXT))
        };
        let row = |label: &str, value: Vec<Span<'static>>| {
            let mut spans = vec![Span::styled(format!(" {label:<9}"), Style::new().fg(MUTED))];
            spans.extend(value);
            crate::truncate(Line::from(spans), usize::from(width))
        };
        let mut lines = vec![
            row("Stream", vec![stream]),
            row("OBS", obs),
            row(
                "YouTube",
                vec![
                    service("youtube"),
                    Span::styled("   chat ", Style::new().fg(MUTED)),
                    service("chat"),
                ],
            ),
            row("Keys", vec![keys]),
            row(
                "Quota",
                vec![
                    Span::styled(
                        crate::thousands(view.quota_remaining),
                        Style::new().fg(TEXT),
                    ),
                    Span::styled("   lat ", Style::new().fg(MUTED)),
                    latency,
                ],
            ),
        ];
        if view.meta.video_id.is_empty() {
            lines.retain(|l| {
                let label = l.spans.first().map_or("", |s| s.content.trim());
                !["YouTube", "Quota"].contains(&label)
            });
        }
        let modes: Vec<&str> = [(state.brb, "BRB"), (state.privacy, "PRIVACY")]
            .into_iter()
            .filter_map(|(on, name)| on.then_some(name))
            .collect();
        if !modes.is_empty() {
            lines.push(row(
                "Mode",
                vec![Span::styled(
                    modes.join(" · "),
                    Style::new().fg(WARN).bold(),
                )],
            ));
        }
        lines
    }

    /// The mics' and cameras' hardware, as OBS names it.
    pub(super) fn devices(&self, width: u16) -> Vec<Line<'static>> {
        let mut devices: Vec<_> = self.view.obs.devices.iter().collect();
        devices.sort_by_key(|d| d.video);
        if devices.is_empty() {
            return vec![Line::styled(" ·", Style::new().fg(FAINT))];
        }
        devices
            .into_iter()
            .map(|d| {
                let line = Line::from(vec![
                    Span::styled(
                        format!(" {:<9}", if d.video { "Camera" } else { "Mic" }),
                        Style::new().fg(MUTED),
                    ),
                    Span::styled(d.name.clone(), Style::new().fg(TEXT)),
                ]);
                crate::truncate(line, usize::from(width))
            })
            .collect()
    }

    /// Description size, chapters, last push, overlay address.
    pub(super) fn session(&self, width: u16) -> Vec<Line<'static>> {
        let view = self.view;
        let row = |label: &str, value: Vec<Span<'static>>| {
            let mut spans = vec![Span::styled(format!(" {label:<9}"), Style::new().fg(MUTED))];
            spans.extend(value);
            crate::truncate(Line::from(spans), usize::from(width))
        };
        let readme = match (&view.render_error, &view.description) {
            (Some(e), _) => vec![Span::styled(format!("✖ {e}"), Style::new().fg(ACCENT))],
            (None, Some(d)) => {
                let (bar, color) = crate::gauge(d.chars(), crate::DESCRIPTION_LIMIT, 10);
                vec![
                    Span::styled(bar, Style::new().fg(color)),
                    Span::styled(
                        format!(" {}", crate::thousands(d.chars() as i64)),
                        Style::new().fg(TEXT),
                    ),
                ]
            }
            (None, None) => vec![Span::styled("·", Style::new().fg(FAINT))],
        };
        let published = if ac_template::chapters::block(&view.chapters).is_empty() {
            0
        } else {
            view.chapters.len()
        };
        let push = match view.state.last_push {
            Some((t, _)) => t
                .datetime()
                .with_timezone(&chrono::Local)
                .format("%H:%M")
                .to_string(),
            None => "·".into(),
        };
        let overlays = view
            .preflight
            .iter()
            .find(|c| c.label == "Overlay server listening" && c.state == CheckState::Ok)
            .map_or("·".to_owned(), |c| {
                c.detail
                    .trim_start_matches("http://")
                    .trim_end_matches("/overlay/<name>")
                    .to_owned()
            });
        vec![
            row("README", readme),
            row(
                "Chapters",
                vec![
                    Span::styled(
                        view.state.checkpoints.len().to_string(),
                        Style::new().fg(TEXT),
                    ),
                    Span::styled(format!("  {published} live"), Style::new().fg(MUTED)),
                ],
            ),
            row("Pushed", vec![Span::styled(push, Style::new().fg(TEXT))]),
            row(
                "Overlays",
                vec![Span::styled(overlays, Style::new().fg(INFO))],
            ),
        ]
    }
}

/// What Enter (and h/l) do on the focused item, faded in its card's bottom border.
pub(super) fn hint(item: &Item, view: &View) -> Line<'static> {
    let mut spans = vec![
        Span::styled(" ⏎ ", Style::new().fg(MUTED)),
        Span::styled(what(item, view), Style::new().fg(FAINT)),
    ];
    let extra = match item {
        Item::Audio(_) => Some("h/l vol"),
        Item::Source { .. } => Some("h/l"),
        _ => None,
    };
    if let Some(extra) = extra {
        spans.push(Span::styled(format!(" · {extra}"), Style::new().fg(FAINT)));
    }
    spans.push(Span::raw(" "));
    Line::from(spans)
}

/// A focused row: a bar in its first cell (keeping the rest of the indent) and a
/// highlight across the width.
pub(super) fn lit(line: Line<'static>, on: bool, width: u16) -> Line<'static> {
    if !on {
        return line;
    }
    let mut spans = vec![Span::styled("▍", Style::new().fg(ACCENT))];
    let mut rest = line.spans.into_iter();
    if let Some(first) = rest.next() {
        let tail: String = first.content.chars().skip(1).collect();
        if !tail.is_empty() {
            spans.push(Span::styled(tail, first.style));
        }
    }
    spans.extend(rest);
    let used: usize = spans.iter().map(Span::width).sum();
    spans.push(Span::raw(
        " ".repeat(usize::from(width).saturating_sub(used)),
    ));
    Line::from(spans).style(Style::new().bg(SELECTED))
}

/// Checks that are fine, failing, and all.
pub(super) fn counts(checks: &[Check]) -> (usize, usize, usize) {
    let of = |s| checks.iter().filter(|c| c.state == s).count();
    (of(CheckState::Ok), of(CheckState::Fail), checks.len())
}

/// A level meter: `cells` wide over -60..0 dBFS, green, amber from -12, red from -3.
pub fn meter(level: Option<f32>, muted: bool, cells: usize) -> Vec<Span<'static>> {
    let db = level.unwrap_or(-60.0);
    let lit = (((db + 60.0) / 60.0).clamp(0.0, 1.0) * cells as f32).round() as usize;
    let color_at = |i: usize| {
        let at = -60.0 + 60.0 * (i as f32 + 0.5) / cells as f32;
        match () {
            _ if muted => FAINT,
            _ if at >= -3.0 => ACCENT,
            _ if at >= -12.0 => WARN,
            _ => OK,
        }
    };
    let mut spans = vec![Span::styled("▕", Style::new().fg(RAISED))];
    for i in 0..cells {
        if i < lit {
            spans.push(Span::styled("█", Style::new().fg(color_at(i))));
        } else {
            spans.push(Span::styled("░", Style::new().fg(RAISED)));
        }
    }
    spans.push(Span::styled("▏", Style::new().fg(RAISED)));
    spans
}

/// Footer hints: the same keys whatever is focused, so the line never shifts.
pub fn hints() -> Vec<(String, String)> {
    [
        ("1-3", "go"),
        ("Tab", "card"),
        ("j/k", "move"),
        ("⏎", "do"),
        ("^j/k", "scene"),
        ("c", "series"),
        ("v", "layout"),
        (",", "settings"),
        (":", "cmd"),
    ]
    .into_iter()
    .map(|(k, l)| (k.to_owned(), l.to_owned()))
    .collect()
}

/// How often the page redraws to keep meters fluid.
pub const FRAME: Duration = Duration::from_millis(50);
