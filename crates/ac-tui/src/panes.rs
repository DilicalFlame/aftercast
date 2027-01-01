//! The panes and lines of a live session.

use super::*;

impl App {
    pub(super) fn draw(&mut self, frame: &mut Frame, view: &View) {
        self.motion = view.config.tui.animations;
        let [status, body, info, keys] = Layout::vertical([
            Constraint::Length(1),
            Constraint::Min(5),
            Constraint::Length(1),
            Constraint::Length(1),
        ])
        .areas(frame.area());
        let rows = |n: usize| (n.max(2) + 2).min(usize::from(u16::MAX)) as u16;
        let local = local(view);
        let want = [
            rows(if local {
                takes(view).len()
            } else {
                view.chat.len()
            }),
            rows(if local {
                outline(view).len()
            } else {
                self.inbox(&view.state).len()
            }),
            rows(view.state.checkpoints.len()),
            rows(view.state.log.len()),
        ];
        self.split_target = target_split(self.focus, body, want);
        self.animate_split();
        let [chat, questions, chapters, log] = pane_areas(body, self.split);

        // Left side wins when the status bar is too narrow; the session name gives way.
        let status_left = self.status_line(view);
        let session = Line::styled(format!("{} ", view.session), Style::new().fg(FAINT));
        let [a, b] = Layout::horizontal([
            Constraint::Length(status_left.width() as u16),
            Constraint::Min(0),
        ])
        .areas(status);
        frame.render_widget(status_left, a);
        if b.width as usize >= session.width() {
            frame.render_widget(session.alignment(Alignment::Right), b);
        }

        if local {
            self.draw_takes(frame, chat, view);
            self.draw_outline(frame, questions, view);
        } else {
            self.draw_chat(frame, chat, view);
            self.draw_questions(frame, questions, view);
        }
        self.draw_chapters(frame, chapters, view);
        self.draw_log(frame, log, view);
        let banner = self.banner_up(view);
        if banner && self.mode == Mode::Normal {
            let main = &view.config.obs.scenes.main;
            // The clock is the overlay's: 0 until OBS shows the scene, then the same count.
            let up = view
                .starting_since
                .map_or(0.0, |t| self.clock.now_ts().secs_since(t));
            let up = Duration::from_secs_f64(up.max(0.0));
            starting::draw(frame, body, up, self.tick(), self.motion, main);
        } else if let Some(at) = view.ending_at
            && self.mode == Mode::Normal
        {
            let left = Duration::from_secs_f64(at.secs_since(self.clock.now_ts()).max(0.0));
            starting::draw_ending(frame, body, left, self.tick(), self.motion);
        }

        // The notice wins on the info line; the README summary gives way.
        let notice = self.notice_line(view);
        let [a, b] = Layout::horizontal([
            Constraint::Min(0),
            Constraint::Length(notice.width() as u16),
        ])
        .areas(info);
        frame.render_widget(readme_line(view), a);
        frame.render_widget(notice, b);
        frame.render_widget(Line::from(self.keys_line(view)), keys);
        self.draw_modal(frame, view);
    }

    /// The last action's feedback, bright when new, fading to gray after a few seconds.
    pub(super) fn notice_line(&mut self, view: &View) -> Line<'static> {
        let text = self.message.as_ref().or(view.notice.as_ref()).cloned();
        let text = text.unwrap_or_default();
        if text != self.notice.0 {
            self.notice = (text.clone(), Instant::now());
        }
        if text.is_empty() {
            return Line::default();
        }
        let age = self.notice.1.elapsed().as_secs_f64();
        let color = mix(ACCENT, MUTED, (age - 2.0) / 3.0);
        Line::from(vec![
            Span::styled("› ", Style::new().fg(color)),
            Span::styled(format!("{text} "), Style::new().fg(color)),
        ])
    }

    /// A recording's status bar: how long it has recorded, breaks, the mic, what OBS
    /// says about the file and the disk, and key capture.
    pub(super) fn rec_status_line(&self, view: &View) -> Line<'static> {
        let state = &view.state;
        let breathing = mix(ACCENT, ACCENT_DIM, self.pulse(Duration::from_secs(2)));
        let (dot, label, color) = match state.obs_record {
            _ if state.ended => ("■", "SAVED", MUTED),
            Some(OutputState::Started | OutputState::Resumed) => ("●", "REC", breathing),
            Some(OutputState::Paused) => ("‖", "PAUSED", WARN),
            _ => ("○", "READY", MUTED),
        };
        let chip = |text: String, bg: Color| {
            [
                Span::styled(text, Style::new().fg(Color::Black).bg(bg).bold()),
                Span::raw(" "),
            ]
        };
        let label_span = |text: &str| Span::styled(format!("{text} "), Style::new().fg(MUTED));
        let dot_sep = || Span::styled(" · ", Style::new().fg(FAINT));
        let mut spans = vec![
            Span::styled(
                format!(" ◉ #{:03} ", view.meta.episode),
                Style::new().fg(Color::Black).bg(ACCENT).bold(),
            ),
            Span::styled(format!(" {dot} "), Style::new().fg(color).bold()),
            Span::styled(
                format!("{label} {} ", hms(view.rec_s)),
                Style::new().fg(color).bold(),
            ),
        ];
        for (on, text) in [(state.brb, "BRB"), (state.privacy, "PRIVACY")] {
            if on {
                spans.extend(chip(format!(" {text} "), WARN));
            }
        }
        let mic = home::mic(&view.obs);
        if mic.is_some_and(|m| m.muted) {
            spans.extend(chip(" MIC MUTED ".into(), ACCENT));
        } else if self.mic_silent(view) {
            let name = mic.map_or("the mic", |m| m.name.as_str());
            spans.extend(chip(format!(" NO SOUND FROM {name} "), ACCENT));
        }
        spans.push(label_span(" OBS"));
        spans.push(Span::styled(
            state.scene.clone().unwrap_or_else(|| "?".into()),
            Style::new().fg(TEXT),
        ));
        if let Some(rec) = view.rec {
            let gb = |b: f64| format!("{:.1} GB", b / 1e9);
            if rec.bytes > 0 {
                spans.extend([
                    dot_sep(),
                    label_span("file"),
                    Span::styled(gb(rec.bytes as f64), Style::new().fg(TEXT)),
                ]);
            }
            let disk = match rec.disk_mb {
                mb if mb < 1024.0 => ACCENT,
                mb if mb < 5120.0 => WARN,
                _ => TEXT,
            };
            spans.extend([
                dot_sep(),
                label_span("free"),
                Span::styled(gb(rec.disk_mb * 1e6), Style::new().fg(disk)),
            ]);
            let pct = f64::from(rec.dropped) * 100.0 / f64::from(rec.frames.max(1));
            let drop = match pct {
                p if p >= 5.0 => ACCENT,
                p if p >= 1.0 => WARN,
                _ => TEXT,
            };
            spans.extend([
                dot_sep(),
                label_span("dropped"),
                Span::styled(format!("{pct:.1}%"), Style::new().fg(drop)),
            ]);
        }
        spans.extend([dot_sep(), label_span("keys")]);
        spans.push(match view.keys {
            KeysStatus::Off => Span::styled("off", Style::new().fg(FAINT)),
            KeysStatus::Error => Span::styled("✖", Style::new().fg(ACCENT).bold()),
            _ if state.privacy => Span::styled("✖ privacy", Style::new().fg(WARN)),
            KeysStatus::Starting => Span::styled(self.spin(), Style::new().fg(MUTED)),
            KeysStatus::On => Span::styled(sparkline(&view.keys_per_min), Style::new().fg(INFO)),
        });
        spans.push(Span::raw(" "));
        Line::from(spans)
    }

    pub(super) fn status_line(&self, view: &View) -> Line<'static> {
        if local(view) {
            return self.rec_status_line(view);
        }
        let now = self.clock.now_ts();
        let anchors = &view.meta.anchors;
        let state = &view.state;
        let breathing = mix(ACCENT, ACCENT_DIM, self.pulse(Duration::from_secs(2)));
        let (dot, label, color) = match state.stream {
            Some(StreamStatus::Live) if !state.ended => ("●", "LIVE", breathing),
            Some(StreamStatus::Upcoming) => ("○", "UPCOMING", WARN),
            Some(_) | None if state.ended => ("■", "ENDED", MUTED),
            _ => ("○", "OFFLINE", MUTED),
        };
        let elapsed = anchors
            .yt_actual_start
            .map(|start| hms(anchors.yt_actual_end.unwrap_or(now).secs_since(start)))
            .unwrap_or_default();
        let service = |name: &str| match state.services.get(name) {
            Some(ServiceStatus::Ok) => Span::styled("●", Style::new().fg(OK)),
            Some(ServiceStatus::Retrying) => Span::styled(self.spin(), Style::new().fg(WARN)),
            Some(ServiceStatus::Down) => Span::styled("✖", Style::new().fg(ACCENT).bold()),
            None => Span::styled(self.spin(), Style::new().fg(MUTED)),
        };
        let label_span = |text: &str| Span::styled(format!("{text} "), Style::new().fg(MUTED));
        let dot_sep = || Span::styled(" · ", Style::new().fg(FAINT));

        // A hotkey pressed in another app flashes the episode chip.
        let flash = self
            .flash_until
            .and_then(|until| until.checked_duration_since(Instant::now()))
            .map_or(0.0, |left| left.as_secs_f64() / FLASH.as_secs_f64());
        let chip_bg = mix(ACCENT, TEXT, flash);
        let mut spans = vec![
            Span::styled(
                format!(" ◉ #{:03} ", view.meta.episode),
                Style::new().fg(Color::Black).bg(chip_bg).bold(),
            ),
            Span::styled(format!(" {dot} "), Style::new().fg(color).bold()),
            Span::styled(
                format!("{label} {elapsed} "),
                Style::new().fg(ACCENT).bold(),
            ),
        ];
        for (on, text) in [(state.brb, "BRB"), (state.privacy, "PRIVACY")] {
            if on {
                spans.push(Span::styled(
                    format!(" {text} "),
                    Style::new().fg(Color::Black).bg(WARN).bold(),
                ));
                spans.push(Span::raw(" "));
            }
        }
        // A muted mic is easy to miss and ruins a stream: say so loudly.
        if view.obs.audio.iter().any(|a| a.is_mic() && a.muted) {
            spans.push(Span::styled(
                " MIC MUTED ",
                Style::new().fg(Color::Black).bg(ACCENT).bold(),
            ));
            spans.push(Span::raw(" "));
        }

        spans.push(label_span(" OBS"));
        if state.services.get("obs") == Some(&ServiceStatus::Ok) {
            spans.push(Span::styled(
                state.scene.clone().unwrap_or_else(|| "?".into()),
                Style::new().fg(TEXT),
            ));
            spans.push(match state.obs_record {
                Some(OutputState::Started | OutputState::Resumed) => {
                    Span::styled(" ● REC", Style::new().fg(breathing).bold())
                }
                Some(OutputState::Paused) => Span::styled(" ‖ REC", Style::new().fg(WARN)),
                // The local recording is the editing source: say so loudly.
                _ => Span::styled(" ○ not recording", Style::new().fg(ACCENT).bold()),
            });
        } else {
            spans.push(service("obs"));
        }
        spans.extend([
            dot_sep(),
            label_span("YouTube"),
            service("youtube"),
            dot_sep(),
            label_span("chat"),
            service("chat"),
            dot_sep(),
            label_span("keys"),
        ]);
        spans.push(match view.keys {
            KeysStatus::Off => Span::styled("off", Style::new().fg(FAINT)),
            KeysStatus::Error => Span::styled("✖", Style::new().fg(ACCENT).bold()),
            _ if state.privacy => Span::styled("✖ privacy", Style::new().fg(WARN)),
            KeysStatus::Starting => Span::styled(self.spin(), Style::new().fg(MUTED)),
            KeysStatus::On => Span::styled(sparkline(&view.keys_per_min), Style::new().fg(INFO)),
        });
        spans.extend([
            dot_sep(),
            label_span("quota"),
            Span::styled(thousands(view.quota_remaining), Style::new().fg(TEXT)),
            dot_sep(),
        ]);
        if view.latency_running {
            spans.push(Span::styled(
                format!("lat {} measuring", self.spin()),
                Style::new().fg(WARN),
            ));
        } else {
            spans.push(label_span("lat"));
            spans.push(Span::styled(
                format!("{:.1}s", view.latency_s),
                Style::new().fg(TEXT),
            ));
        }
        let failing = view
            .preflight
            .iter()
            .filter(|c| c.state == CheckState::Fail)
            .count();
        if failing > 0 {
            spans.push(dot_sep());
            spans.push(Span::styled(
                format!("✖ {failing} pre-flight"),
                Style::new().fg(ACCENT).bold(),
            ));
        }
        spans.push(Span::raw(" "));
        Line::from(spans)
    }

    pub(super) fn draw_chapters(&mut self, frame: &mut Frame, area: Rect, view: &View) {
        let anchors = &view.meta.anchors;
        // Same format rule as the description: H:MM:SS once the video reaches an hour.
        let now = self.clock.now_ts();
        let long = if local(view) {
            view.rec_s >= 3600.0
        } else {
            anchors.yt_actual_start.is_some_and(|start| {
                let end = anchors.yt_actual_end.unwrap_or(now);
                vod_t(end, start, anchors.vod_offset_ms) >= 3600.0
            })
        };
        let checkpoints = sorted_checkpoints(&view.state);
        let items: Vec<ListItem> = checkpoints
            .iter()
            .enumerate()
            .map(|(i, c)| {
                let ts = video_t(view, c.pressed_at)
                    .map(|t| chapter_ts(t, long))
                    .unwrap_or_else(|| "--:--".into());
                ListItem::new(Line::from(vec![
                    Span::styled(format!("{:>2} ", i + 1), Style::new().fg(FAINT)),
                    Span::styled(format!("{ts:>8}  "), Style::new().fg(INFO)),
                    Span::styled(c.title.clone(), Style::new().fg(TEXT)),
                ]))
            })
            .collect();
        let published = if ac_template::chapters::block(&view.chapters).is_empty() {
            0
        } else {
            view.chapters.len()
        };
        let mut extra = vec![Span::styled(
            format!("· {published} published "),
            Style::new().fg(MUTED),
        )];
        if !self.pending.is_empty() {
            extra.push(Span::styled(
                format!("· {} waiting for a title ", self.pending.len()),
                Style::new().fg(WARN).bold(),
            ));
        }
        let focused = self.focus == Pane::Chapters;
        let block = pane_block(Pane::Chapters, "Chapters", extra, focused);
        let block = match self.pane_keys(Pane::Chapters, view) {
            Some(keys) => block.title_bottom(keys),
            None => block,
        };
        if items.is_empty() {
            let hint = empty_state(&[
                "No chapters yet.",
                "Press c to add one at this moment, or Ctrl+Alt+C from any app.",
            ]);
            frame.render_widget(hint.block(block), area);
            return;
        }
        if self.chapters.selected().is_none() {
            self.chapters.select(Some(items.len() - 1));
        }
        let list = List::new(items)
            .block(block)
            .highlight_symbol("▍")
            .highlight_spacing(ratatui::widgets::HighlightSpacing::Always)
            .highlight_style(selected_style(focused));
        frame.render_stateful_widget(list, area, &mut self.chapters);
    }

    pub(super) fn draw_chat(&mut self, frame: &mut Frame, area: Rect, view: &View) {
        // Colors are handed out in the order people first speak.
        for m in view.chat.iter() {
            self.users.get(&m.author_channel_id);
        }
        let (width, height) = inner(area);
        let focused = self.focus == Pane::Chat;
        let now = self.clock.now_ts();
        let ids: Vec<&str> = view.chat.iter().map(|m| m.id.as_str()).collect();
        let users = &self.users;
        let colors = view.config.tui.name_colors;
        let make = |i: usize| {
            let m = &view.chat[i];
            let fresh = now.secs_since(m.t_received) < FRESH_S;
            let color = if colors {
                users.peek(&m.author_channel_id)
            } else {
                TEXT
            };
            let line = chat_line(m, color, fresh);
            let indent = line
                .width()
                .saturating_sub(Span::raw(m.text.as_str()).width());
            (line, indent)
        };
        let (rows, newer) = self.chat_feed.layout(
            &ids,
            make,
            focused,
            view.config.tui.wrap_lines,
            (width, height),
        );
        let block = pane_block(Pane::Chat, "Chat", scrolled_hint(newer), focused);
        let block = match self.pane_keys(Pane::Chat, view) {
            Some(keys) => block.title_bottom(keys),
            None => block,
        };
        if rows.is_empty() {
            let connected = view.state.services.get("chat") == Some(&ServiceStatus::Ok);
            let text = if connected {
                "No messages yet.".to_owned()
            } else {
                format!("{} waiting for chat", self.spin())
            };
            frame.render_widget(empty_state(&[&text]).block(block), area);
            return;
        }
        frame.render_widget(Paragraph::new(rows).block(block), area);
    }

    /// A recording's Takes: marks, retakes and notes at their time in the recording,
    /// newest at the bottom.
    pub(super) fn draw_takes(&self, frame: &mut Frame, area: Rect, view: &View) {
        let focused = self.focus == Pane::Chat;
        let all = takes(view);
        let retakes = all.iter().filter(|t| t.1 == "✂").count();
        let extra = vec![Span::styled(
            format!("· {retakes} to cut "),
            Style::new().fg(MUTED),
        )];
        let block = pane_block(Pane::Chat, "Takes", extra, focused);
        if all.is_empty() {
            let hint = empty_state(&[
                "x: the last seconds were a bad take, cut them.",
                "X: cut back to the last mark or chapter. m marks a good moment.",
            ]);
            frame.render_widget(hint.block(block), area);
            return;
        }
        let (width, height) = inner(area);
        let rows: Vec<Line> = all
            .iter()
            .skip(all.len().saturating_sub(height))
            .map(|(ts, icon, color, text)| {
                truncate(
                    Line::from(vec![
                        Span::styled(format!("{ts:>8} "), Style::new().fg(INFO)),
                        Span::styled(format!("{icon} "), Style::new().fg(*color)),
                        Span::styled(text.clone(), Style::new().fg(TEXT)),
                    ]),
                    width,
                )
            })
            .collect();
        frame.render_widget(Paragraph::new(rows).block(block), area);
    }

    /// A recording's Outline: the planned chapters, those done ticked, the one running lit.
    pub(super) fn draw_outline(&mut self, frame: &mut Frame, area: Rect, view: &View) {
        let focused = self.focus == Pane::Questions;
        let plan = outline(view);
        let titles: Vec<String> = sorted_checkpoints(&view.state)
            .iter()
            .map(|c| c.title.to_lowercase())
            .collect();
        let current = titles.last();
        let done = plan
            .iter()
            .filter(|p| titles.contains(&p.to_lowercase()))
            .count();
        let extra = vec![Span::styled(
            format!("· {done}/{} done ", plan.len()),
            Style::new().fg(MUTED),
        )];
        let mut block = pane_block(Pane::Questions, "Outline", extra, focused);
        if focused {
            block = block.title_bottom(Line::from(vec![
                Span::raw(" "),
                Span::styled("Enter", Style::new().fg(MUTED)),
                Span::styled(" start this chapter", Style::new().fg(FAINT)),
                Span::styled(" · ", Style::new().fg(FAINT)),
                Span::styled("o", Style::new().fg(MUTED)),
                Span::styled(" edit ", Style::new().fg(FAINT)),
            ]));
        }
        if plan.is_empty() {
            let hint = empty_state(&[
                "No outline. o writes one: a planned chapter a line.",
                "Enter on one starts it as a chapter.",
            ]);
            frame.render_widget(hint.block(block), area);
            return;
        }
        let items: Vec<ListItem> = plan
            .iter()
            .map(|p| {
                let key = p.to_lowercase();
                let (mark, style) = if current == Some(&key) {
                    ("● ", Style::new().fg(ACCENT).bold())
                } else if titles.contains(&key) {
                    ("✔ ", Style::new().fg(MUTED))
                } else {
                    ("  ", Style::new().fg(TEXT))
                };
                ListItem::new(Line::from(vec![
                    Span::styled(mark, style),
                    Span::styled(p.clone(), style),
                ]))
            })
            .collect();
        match self.outline.selected() {
            None => self.outline.select(Some(done.min(plan.len() - 1))),
            Some(i) if i >= plan.len() => self.outline.select(Some(plan.len() - 1)),
            _ => {}
        }
        let list = List::new(items)
            .block(block)
            .highlight_symbol("▍")
            .highlight_spacing(ratatui::widgets::HighlightSpacing::Always)
            .highlight_style(selected_style(focused));
        frame.render_stateful_widget(list, area, &mut self.outline);
    }

    pub(super) fn draw_questions(&mut self, frame: &mut Frame, area: Rect, view: &View) {
        let all = queue(&view.state);
        let queue = self.inbox(&view.state);
        let live = mix(ACCENT, ACCENT_DIM, self.pulse(Duration::from_secs(2)));
        let items: Vec<Line> = queue
            .iter()
            .map(|q| {
                use ac_core::session_state::QuestionState;
                let mark = match (q.state, q.support.is_some()) {
                    (QuestionState::Shown, _) => Span::styled("● ", Style::new().fg(live).bold()),
                    (QuestionState::Answered, false) => Span::styled("✔ ", Style::new().fg(OK)),
                    (QuestionState::Answered, true) => Span::styled("♥ ", Style::new().fg(WARN)),
                    (QuestionState::Dismissed, _) => Span::styled("✕ ", Style::new().fg(FAINT)),
                    _ => Span::raw("  "),
                };
                let when = q.done_at.map(|t| {
                    let at = t.datetime().with_timezone(&Local).format("%H:%M ");
                    Span::styled(at.to_string(), Style::new().fg(FAINT))
                });
                let color = if view.config.tui.name_colors {
                    self.users.get(&q.author_id)
                } else {
                    TEXT
                };
                let mut spans = vec![mark];
                spans.extend(when);
                if let Some(support) = &q.support {
                    let bg = if support.kind == ChatKind::Membership {
                        OK
                    } else {
                        WARN
                    };
                    spans.push(Span::styled(
                        format!(" {} ", support.label),
                        Style::new().fg(Color::Black).bg(bg).bold(),
                    ));
                    spans.push(Span::raw(" "));
                }
                spans.extend([
                    Span::styled(q.author.clone(), Style::new().fg(color).bold()),
                    Span::styled(": ", Style::new().fg(FAINT)),
                    Span::styled(q.text.clone(), Style::new().fg(TEXT)),
                ]);
                Line::from(spans)
            })
            .collect();
        let focused = self.focus == Pane::Questions;
        // Keep a valid selection before anything reads it (the border hints do).
        let last = items.len().checked_sub(1);
        match self.questions.selected() {
            None if last.is_some() => self.questions.select(Some(0)),
            Some(i) if last.is_none_or(|l| i > l) => self.questions.select(last),
            _ => {}
        }
        // The selected question opens in full while the pane has focus; the rest stay
        // on one line (the highlight symbol takes a cell).
        let width = inner(area).0.saturating_sub(1);
        let items: Vec<ListItem> = items
            .into_iter()
            .enumerate()
            .map(|(i, line)| {
                if view.config.tui.wrap_lines || (focused && self.questions.selected() == Some(i)) {
                    let text = line.spans.last().map_or(0, Span::width);
                    let indent = line.width() - text;
                    ListItem::new(wrap(line, width, indent))
                } else {
                    ListItem::new(truncate(line, width))
                }
            })
            .collect();
        // Focused: filter tabs with their counts, the active one underlined. Unfocused
        // (narrow): the active tab and how many supporters wait.
        let mut extra = Vec::new();
        let tabs = if focused {
            &Filter::ORDER[..]
        } else {
            std::slice::from_ref(&self.filter)
        };
        let count = |f: Filter| view.state.questions.iter().filter(|q| f.keeps(q)).count();
        // When every tab does not fit, the empty ones (but the active one) give way.
        let full: usize = tabs
            .iter()
            .map(|f| f.label().len() + count(*f).to_string().len() + 4)
            .sum();
        let room = (area.width as usize).saturating_sub(14);
        let tabs: Vec<Filter> = tabs
            .iter()
            .copied()
            .filter(|&f| full <= room || f == self.filter || count(f) > 0)
            .collect();
        for (i, &f) in tabs.iter().enumerate() {
            if i > 0 {
                extra.push(Span::styled("· ", Style::new().fg(FAINT)));
            }
            let n = count(f);
            let style = if f == self.filter {
                Style::new().fg(TEXT).bold().underlined()
            } else if n == 0 {
                Style::new().fg(FAINT)
            } else {
                Style::new().fg(MUTED)
            };
            extra.push(Span::styled(format!("{} {n}", f.label()), style));
            extra.push(Span::raw(" "));
        }
        let to_thank = all.iter().filter(|q| q.support.is_some()).count();
        if !focused && to_thank > 0 {
            extra.push(Span::styled(
                format!("· {to_thank} to thank "),
                Style::new().fg(WARN).bold(),
            ));
        }
        let block = pane_block(Pane::Questions, "Inbox", extra, focused);
        let block = match self.pane_keys(Pane::Questions, view) {
            Some(keys) => block.title_bottom(keys),
            None => block,
        };
        if items.is_empty() {
            let other = format!(
                "Nothing under {}; ] shows the next filter.",
                self.filter.label()
            );
            let hint = if self.filter == Filter::Done {
                empty_state(&["Nothing handled yet. What you answer, thank or dismiss lands here."])
            } else if all.is_empty() {
                empty_state(&[
                    "Nothing waiting. Questions (!q), Super Chats and memberships land here",
                    "and leave once handled: Enter shows on stream, x dismisses a question,",
                    "t thanks a supporter, u undoes the last one.",
                ])
            } else {
                empty_state(&[&other])
            };
            frame.render_widget(hint.block(block), area);
            return;
        }
        let list = List::new(items)
            .block(block)
            .highlight_symbol("▍")
            .highlight_spacing(ratatui::widgets::HighlightSpacing::Always)
            .highlight_style(selected_style(focused));
        frame.render_stateful_widget(list, area, &mut self.questions);
    }

    pub(super) fn draw_log(&mut self, frame: &mut Frame, area: Rect, view: &View) {
        let (width, height) = inner(area);
        let focused = self.focus == Pane::Log;
        let events: Vec<&Event> = view.state.log.iter().collect();
        let ids: Vec<&str> = events.iter().map(|e| e.id.as_str()).collect();
        let make = |i: usize| {
            let e = events[i];
            let time =
                e.t.datetime()
                    .with_timezone(&Local)
                    .format("%H:%M:%S")
                    .to_string();
            let (text, dim) = summary(e);
            let (icon, color) = event_icon(e);
            let style = Style::new().fg(if dim { MUTED } else { TEXT });
            let line = Line::from(vec![
                Span::styled(format!("{time} "), Style::new().fg(FAINT)),
                Span::styled(format!("{icon} "), Style::new().fg(color)),
                Span::styled(text, style),
            ]);
            (line, 11)
        };
        let (rows, newer) = self.log_feed.layout(
            &ids,
            make,
            focused,
            view.config.tui.wrap_lines,
            (width, height),
        );
        let block = pane_block(Pane::Log, "Event log", scrolled_hint(newer), focused);
        let block = match self.pane_keys(Pane::Log, view) {
            Some(keys) => block.title_bottom(keys),
            None => block,
        };
        frame.render_widget(Paragraph::new(rows).block(block), area);
    }

    /// Hints for the current mode and pane, most useful first (cut at the right edge).
    /// The focused pane's own keys, drawn faded in its bottom border.
    pub(super) fn pane_keys(&self, pane: Pane, view: &View) -> Option<Line<'static>> {
        if self.focus != pane {
            return None;
        }
        use ac_core::session_state::QuestionState;
        let mut live = false;
        let pairs: Vec<(&str, String)> = match pane {
            // Questions are answered or dismissed; supporters are thanked. The hint follows
            // what is on stream right now.
            Pane::Questions => {
                let can_undo = view.state.questions.iter().any(|q| q.done_at.is_some());
                let mut pairs: Vec<(&str, String)> = match self.selected_item(view) {
                    None => Vec::new(),
                    // Done: Enter and u both put it back to waiting.
                    Some(_) if self.filter == Filter::Done => {
                        vec![("Enter/u", "back to waiting".into())]
                    }
                    Some(q) => {
                        let supporter = q.support.is_some();
                        let enter = if q.state == QuestionState::Shown {
                            live = true;
                            if supporter {
                                "mark thanked"
                            } else {
                                "mark answered"
                            }
                            .to_owned()
                        } else {
                            // The overlay shows one card: the one shown last.
                            let on_screen = view
                                .state
                                .questions
                                .iter()
                                .filter(|o| o.state == QuestionState::Shown)
                                .max_by_key(|o| o.shown_at);
                            match on_screen {
                                Some(o) => format!("show instead of {}", o.author),
                                None => "show on stream".into(),
                            }
                        };
                        let other = if supporter {
                            ("t", "thank".into())
                        } else {
                            ("x", "dismiss".into())
                        };
                        let mut pairs = vec![("Enter", enter), other];
                        if can_undo {
                            pairs.push(("u", "undo".into()));
                        }
                        pairs
                    }
                };
                pairs.push(("[ ]", "filter".into()));
                pairs
            }
            Pane::Chapters => vec![
                ("e", "edit".into()),
                ("d", "delete".into()),
                ("j/k", "move".into()),
            ],
            Pane::Chat | Pane::Log => vec![("j/k", "read".into()), ("G", "newest".into())],
        };
        let mut spans = vec![Span::raw(" ")];
        if live {
            let dot = mix(ACCENT, ACCENT_DIM, self.pulse(Duration::from_secs(2)));
            spans.push(Span::styled("● ", Style::new().fg(dot)));
            spans.push(Span::styled("ON STREAM", Style::new().fg(ACCENT).bold()));
            spans.push(Span::styled(" · ", Style::new().fg(FAINT)));
        }
        for (i, (k, label)) in pairs.iter().enumerate() {
            if i > 0 {
                spans.push(Span::styled(" · ", Style::new().fg(FAINT)));
            }
            spans.push(Span::styled(*k, Style::new().fg(MUTED)));
            spans.push(Span::styled(format!(" {label}"), Style::new().fg(FAINT)));
        }
        spans.push(Span::raw(" "));
        Some(Line::from(spans))
    }

    pub(super) fn keys_line(&self, view: &View) -> Vec<Span<'static>> {
        if self.mode == Mode::Preflight {
            let mut spans = vec![Span::raw(" ")];
            for (k, label) in home::hints() {
                spans.extend(hint(&k, &label));
            }
            return spans;
        }
        let pairs: &[(&str, &str)] = match &self.mode {
            Mode::Settings(page) => return page.hints(),
            Mode::Input {
                prompt: Prompt::Palette,
                ..
            } => &[
                ("Ctrl+j/k", "choose"),
                ("Tab", "complete"),
                ("Enter", "run"),
                ("Esc", "cancel"),
            ],
            Mode::Input { .. } => &[("Enter", "save"), ("Esc", "cancel")],
            Mode::Preview { .. } => &[("Enter", "push"), ("j/k", "scroll"), ("Esc", "close")],
            // Global keys only, so this line never shifts; each pane shows its own keys
            // in its bottom border.
            _ if local(view) => {
                let global: &[(&str, &str)] = &[
                    ("c", "chapter"),
                    ("m", "mark"),
                    ("x", "retake"),
                    ("X", "retake to mark"),
                    ("space", "pause"),
                    ("b", "brb"),
                    ("p", "privacy"),
                    ("o", "outline"),
                    ("s", "stop"),
                    ("1-4", "pane"),
                    ("?", "help"),
                    ("n", "note"),
                    (",", "settings"),
                    (":", "command"),
                    ("q", "quit"),
                ];
                let mut spans = vec![Span::raw(" ")];
                for (k, label) in global {
                    spans.extend(hint(k, label));
                }
                return spans;
            }
            _ => {
                let global: &[(&str, &str)] = &[
                    ("c", "checkpoint"),
                    ("m", "mark"),
                    ("b", "brb"),
                    ("p", "privacy"),
                    ("s", "sync"),
                    ("1-4", "pane"),
                    ("?", "help"),
                    ("n", "note"),
                    ("r", "readme"),
                    (",", "settings"),
                    (":", "command"),
                    ("q", "quit"),
                ];
                let mut spans = vec![Span::raw(" ")];
                for (k, label) in global {
                    spans.extend(hint(k, label));
                }
                return spans;
            }
        };
        let mut spans = vec![Span::raw(" ")];
        for (k, label) in pairs {
            spans.extend(hint(k, label));
        }
        spans
    }

    pub(super) fn draw_home(&self, frame: &mut Frame, view: &View) {
        home::draw(frame, view, self.clock.now_ts(), self.spin(), &self.home);
        if let Some(at) = self.countdown {
            let total = u64::from(view.config.record.countdown_s);
            let left = total.saturating_sub(at.elapsed().as_secs()).max(1);
            starting::draw_countdown(frame, frame.area(), left, self.tick(), self.motion);
        }
    }
}
