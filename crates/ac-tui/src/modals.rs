//! What lies over the panes: the command line and the questions asked.

use super::*;

impl App {
    /// The command palette: the line being typed, what the command does, and a list of
    /// suggestions (command names, then OBS scenes, inputs, sources, settings and values).
    pub(super) fn draw_palette(&self, frame: &mut Frame, text: &str, view: &View) {
        let world = palette::World {
            obs: &view.obs,
            scene: view.state.scene.as_deref(),
            config: &view.config,
            recent: self.history.as_deref().unwrap_or_default(),
            local: local(view),
        };
        let (spec, suggestions) = palette::suggest(text, &world);
        const ROWS: usize = 9;
        let area = frame.area();
        let width = area.width.saturating_sub(8).min(96);
        let rows = suggestions.len().min(ROWS);
        let height = (4 + rows + usize::from(rows > 0)) as u16;
        let popup = Rect {
            x: area.x + (area.width.saturating_sub(width)) / 2,
            y: area.y + (area.height / 5).min(6),
            width,
            height: height.min(area.height),
        };
        frame.render_widget(Clear, popup);
        let block = modal_block(" Command ".into());
        let inner = block.inner(popup);
        frame.render_widget(block, popup);

        let caret = if !self.motion || self.tick().as_millis() % 1000 < 600 {
            "▏"
        } else {
            " "
        };
        let pick = self.pick.min(suggestions.len().saturating_sub(1));
        // Ghost text: the rest of the highlighted suggestion, when it extends the line.
        let ghost = suggestions
            .get(pick)
            .and_then(|s| s.line.strip_prefix(text))
            .unwrap_or("")
            .to_owned();
        let mut lines = vec![Line::from(vec![
            Span::styled(":", Style::new().fg(ACCENT).bold()),
            Span::styled(text.to_owned(), Style::new().fg(TEXT)),
            Span::styled(caret, Style::new().fg(ACCENT)),
            Span::styled(ghost, Style::new().fg(FAINT)),
        ])];
        lines.push(match spec {
            Some(s) => Line::from(vec![
                Span::styled(
                    format!("{} {}", s.name, s.usage).trim_end().to_owned(),
                    Style::new().fg(INFO),
                ),
                Span::styled(format!("  {}", s.about), Style::new().fg(MUTED)),
            ]),
            None if text.contains(' ') => {
                Line::styled("unknown command (Esc, then :help)", Style::new().fg(ACCENT))
            }
            None => Line::styled(
                "type a command; Ctrl+j/k or ↑↓ choose, Tab completes, Enter runs",
                Style::new().fg(FAINT),
            ),
        });
        if rows > 0 {
            lines.push(Line::styled(
                "─".repeat(inner.width as usize),
                Style::new().fg(RAISED),
            ));
        }
        // Keep the highlighted row in view.
        let skip = (pick + 1).saturating_sub(ROWS);
        let label_width = suggestions
            .iter()
            .map(|s| s.label.chars().count())
            .max()
            .unwrap_or(0)
            .min(inner.width as usize / 2);
        for (i, s) in suggestions.iter().enumerate().skip(skip).take(ROWS) {
            let selected = i == pick;
            let style = if selected {
                Style::new().fg(TEXT).bg(SELECTED).bold()
            } else {
                Style::new().fg(TEXT)
            };
            let mut row = Line::from(vec![
                Span::styled(if selected { "▍" } else { " " }, Style::new().fg(ACCENT)),
                Span::styled(format!("{:<label_width$}  ", s.label), style),
                Span::styled(s.detail.clone(), Style::new().fg(MUTED)),
            ]);
            if selected {
                row = row.style(Style::new().bg(SELECTED));
            }
            lines.push(row);
        }
        frame.render_widget(Paragraph::new(lines), inner);
    }

    pub(super) fn draw_modal(&self, frame: &mut Frame, view: &View) {
        let t = self.tick();
        let chips = |pairs: &[(&str, &str)]| -> Line<'static> {
            Line::from(
                pairs
                    .iter()
                    .flat_map(|(k, l)| hint(k, l))
                    .collect::<Vec<_>>(),
            )
        };
        let (title, body, width, height): (String, Vec<Line>, u16, u16) = match &self.mode {
            Mode::Normal => return,
            Mode::Input {
                prompt: Prompt::Palette,
                text,
                ..
            } => {
                // Opened from Home: Home stays underneath, not the dashboard.
                if self.from_home {
                    self.draw_home(frame, view);
                }
                self.draw_palette(frame, text, view);
                return;
            }
            Mode::Settings(page) => {
                page.draw(
                    frame,
                    &view.config,
                    &view.config_path,
                    &view.obs,
                    view.state.scene.as_deref(),
                    self.motion,
                );
                return;
            }
            Mode::Input {
                prompt,
                text,
                pressed_at,
            } => {
                let label = match prompt {
                    Prompt::Checkpoint { by: By::Hotkey } => "Checkpoint title (hotkey)",
                    Prompt::Checkpoint { .. } => "Checkpoint title",
                    Prompt::Mark => "Mark label (optional)",
                    Prompt::Note => "Private note",
                    Prompt::Edit { .. } => "Edit chapter title",
                    Prompt::Palette => "Command",
                    Prompt::EndScreen => {
                        "End screen seconds, then the stream ends (Esc stays live)"
                    }
                };
                let at = pressed_at
                    .datetime()
                    .with_timezone(&Local)
                    .format("%H:%M:%S");
                let palette = *prompt == Prompt::Palette;
                let hint = if palette {
                    String::new()
                } else {
                    format!(" (time {at})")
                };
                // A blinking caret, and the palette's Tab completion as gray ghost text.
                let caret = if !self.motion || t.as_millis() % 1000 < 600 {
                    "▏"
                } else {
                    " "
                };
                let mut line = vec![];
                if palette {
                    line.push(Span::styled(":", Style::new().fg(ACCENT).bold()));
                }
                line.push(Span::styled(text.clone(), Style::new().fg(TEXT)));
                line.push(Span::styled(caret, Style::new().fg(ACCENT)));
                (format!(" {label}{hint} "), vec![Line::from(line)], 70, 3)
            }
            Mode::Preview { scroll } => {
                let mut lines: Vec<Line> = Vec::new();
                if let Some(error) = &view.render_error {
                    lines.push(Line::styled(
                        format!("Render error: {error}"),
                        Style::new().fg(ACCENT),
                    ));
                    lines.push(Line::styled(
                        "Showing the last good render:",
                        Style::new().fg(MUTED),
                    ));
                    lines.push(Line::raw(""));
                }
                match &view.description {
                    Some(d) => lines.extend(d.text.lines().map(|l| Line::raw(l.to_owned()))),
                    None => lines.push(Line::raw("(nothing rendered yet)")),
                }
                let chars = view.description.as_ref().map_or(0, Description::chars);
                let area = frame.area();
                let title = format!(
                    " Description preview · {} / {} chars · Enter pushes ",
                    thousands(chars as i64),
                    thousands(DESCRIPTION_LIMIT as i64)
                );
                let popup = centered(
                    area,
                    area.width.saturating_sub(8),
                    area.height.saturating_sub(4),
                );
                frame.render_widget(Clear, popup);
                let widget = Paragraph::new(lines)
                    .block(modal_block(title))
                    .wrap(Wrap { trim: false })
                    .scroll((*scroll, 0));
                frame.render_widget(widget, popup);
                return;
            }
            Mode::Help => {
                let lines = help_lines(local(view));
                let height = lines.len() as u16 + 2;
                (" Help · any key closes ".into(), lines, 84, height)
            }
            Mode::Preflight => {
                self.draw_home(frame, view);
                return;
            }
            Mode::ConfirmStreamStop => (
                " Stop the stream ".into(),
                vec![
                    Line::raw("End the live stream on YouTube? Viewers see it end at once."),
                    Line::raw(""),
                    chips(&[("y", "stop streaming"), ("any key", "keep streaming")]),
                ],
                76,
                5,
            ),
            Mode::ConfirmEnd if local(view) => (
                " Stop recording ".into(),
                vec![
                    Line::raw("Stop now? OBS closes the recording."),
                    Line::raw(""),
                    chips(&[("y", "stop recording"), ("any key", "keep recording")]),
                ],
                76,
                5,
            ),
            Mode::ConfirmEnd => (
                " End the stream ".into(),
                vec![
                    Line::raw("End now? OBS stops streaming, recording and the virtual camera."),
                    Line::raw(""),
                    chips(&[("y", "end the stream"), ("any key", "stay live")]),
                ],
                76,
                5,
            ),
            Mode::ConfirmQuit => (
                " Quit ".into(),
                vec![
                    Line::raw(if view.meta.video_id.is_empty() {
                        "Quit aftercast? The recording stops."
                    } else {
                        "Quit aftercast? The session can be resumed later."
                    }),
                    Line::raw(""),
                    chips(&[
                        ("y", "quit"),
                        (
                            "f",
                            if view.meta.video_id.is_empty() {
                                "finalize and quit"
                            } else {
                                "finalize (final description push) and quit"
                            },
                        ),
                        ("n", "cancel"),
                    ]),
                ],
                76,
                5,
            ),
            Mode::SeriesPick(i) => {
                if self.from_home {
                    self.draw_home(frame, view);
                }
                let mut lines: Vec<Line<'static>> = view
                    .series
                    .all
                    .iter()
                    .enumerate()
                    .map(|(n, s)| {
                        let here = s.slug == view.series.slug;
                        let text = format!(
                            " {} {}  {}{} ",
                            n + 1,
                            s.short,
                            s.name,
                            if here { "  (current)" } else { "" }
                        );
                        if n == *i {
                            Line::styled(text, Style::new().fg(Color::Black).bg(theme::INFO).bold())
                        } else {
                            Line::styled(text, Style::new().fg(theme::TEXT))
                        }
                    })
                    .collect();
                lines.push(Line::raw(""));
                lines.push(chips(&[
                    ("j/k", "move"),
                    ("enter", "switch"),
                    ("esc", "cancel"),
                ]));
                let height = lines.len() as u16 + 2;
                (" Change series ".into(), lines, 76, height)
            }
            Mode::ConfirmDelete { title, .. } => (
                " Delete chapter ".into(),
                vec![
                    Line::raw(format!("Delete {title:?}?")),
                    Line::raw(""),
                    chips(&[("y", "delete"), ("any key", "cancel")]),
                ],
                70,
                5,
            ),
            Mode::ConfirmTitle(title) => (
                " Title change from chat ".into(),
                vec![
                    Line::raw(format!("Set the YouTube title to {title:?}?")),
                    Line::raw(""),
                    chips(&[("y", "set (51 quota units)"), ("n", "drop")]),
                ],
                84,
                5,
            ),
            Mode::Ended if local(view) => {
                let steps = self.saved_steps(view);
                ended::draw(
                    frame,
                    frame.area(),
                    Some(Duration::from_secs_f64(view.rec_s)),
                    t,
                    self.motion,
                    self.spin(),
                    &steps,
                    true,
                );
                return;
            }
            Mode::Ended => {
                let anchors = &view.meta.anchors;
                let on_air = anchors.yt_actual_start.map(|start| {
                    let end = anchors
                        .yt_actual_end
                        .or(self.ended_at)
                        .unwrap_or(self.clock.now_ts());
                    Duration::from_secs_f64(end.secs_since(start).max(0.0))
                });
                let steps = self.ended_steps(view);
                ended::draw(
                    frame,
                    frame.area(),
                    on_air,
                    t,
                    self.motion,
                    self.spin(),
                    &steps,
                    view.meta.video_id.is_empty(),
                );
                return;
            }
        };
        let popup = centered(frame.area(), width, height);
        frame.render_widget(Clear, popup);
        let widget = Paragraph::new(body)
            .block(modal_block(title))
            .wrap(Wrap { trim: false });
        frame.render_widget(widget, popup);
    }
}

pub(super) fn help_lines(local: bool) -> Vec<Line<'static>> {
    let recording: (&str, &[(&str, &str)]) = (
        "Recording",
        &[
            ("space", "pause / resume the recording"),
            (
                "x",
                "the last seconds were a bad take: cut them ([record] retake_s)",
            ),
            ("X", "bad take since the last mark or chapter: cut it"),
            (
                "b / p",
                "BRB / privacy: the recording pauses until both are off",
            ),
            ("o", "edit the outline; Enter in Outline starts its chapter"),
            ("s", "stop recording"),
        ],
    );
    let sections: &[(&str, &[(&str, &str)])] = &[
        (
            "Moments (time is taken when the key is pressed)",
            &[
                ("c", "checkpoint: a chapter, then type its title"),
                ("m", "mark a good moment (optional label)"),
                ("n", "private note (never published)"),
            ],
        ),
        (
            "Stream",
            &[
                ("b", "BRB on/off (OBS BRB scene, then back)"),
                (
                    "p",
                    "privacy on/off (OBS privacy scene, key capture paused)",
                ),
                ("s", "preview the description; Enter pushes it"),
                (
                    "r",
                    "edit the README in Neovim (clean, no config); :wq comes back",
                ),
                (",", "settings: display, chapters, bot, OBS, capture, post"),
            ],
        ),
        (
            "Panes",
            &[
                ("0", "Home: checks, audio meters, what is on air"),
                ("1 2 3 4", "focus Chat, Inbox, Chapters, Event log"),
                ("Tab", "next pane (Shift+Tab: previous)"),
                ("j/k", "move or scroll; g/G first/newest"),
                ("e / d", "edit / delete the selected chapter"),
                ("Enter", "Inbox: show on stream; again: answered / done"),
                ("t", "Inbox: thank a supporter without showing"),
                ("x", "Inbox: dismiss a question"),
                (
                    "u",
                    "Inbox: undo the last answer, thanks or dismissal (Done: Enter too)",
                ),
                (
                    "[ ]",
                    "Inbox: filter All, Questions, Super Chats, Members, Done",
                ),
            ],
        ),
        (
            "Commands (: opens, Tab completes)",
            &[
                (
                    ":cp <title>",
                    "checkpoint at Enter   :mark [label]   :note <text>",
                ),
                (
                    ":sync",
                    "push the description now   :finalize   end the session",
                ),
                (
                    ":brb  :back",
                    ":privacy [on|off]   :scene <name>   :quest <title>",
                ),
                (":say <text>", "chat as the channel (20 quota units)"),
                (
                    ":mute <input>",
                    "mute/unmute OBS audio   :volume <input> <dB>   :unmute <input>",
                ),
                (
                    ":hide <source>",
                    "hide a source in the program scene   :show <source>",
                ),
                (
                    ":record start",
                    "stop, pause, resume   :stream start|stop (stop asks first)",
                ),
                (
                    ":set <key> [v]",
                    "change a setting (no value flips a switch)   :reset <key>",
                ),
                (
                    ":overlay",
                    "<name> on|off: now, question, toast, brb, latency, chapters",
                ),
                (
                    ":latency",
                    "start/stop measuring; :lat <n> enters the number seen",
                ),
                (":preflight", "the checklist again   :reload   :quit"),
                (
                    ":settings",
                    "the settings page (also ,): config and OBS live",
                ),
            ],
        ),
        (
            "Global hotkeys (any app, [hotkeys] in config)",
            &[
                ("Ctrl+Alt+C", "checkpoint   Ctrl+Alt+M mark"),
                ("Ctrl+Alt+B", "BRB   Ctrl+Alt+P privacy"),
            ],
        ),
    ];
    let mut lines = Vec::new();
    let sections = local.then_some(&recording).into_iter().chain(sections);
    for (i, (heading, rows)) in sections.enumerate() {
        if i > 0 {
            lines.push(Line::raw(""));
        }
        lines.push(Line::styled(*heading, Style::new().fg(ACCENT).bold()));
        for (k, what) in *rows {
            lines.push(Line::from(vec![
                Span::styled(format!("  {k:<13}"), Style::new().fg(TEXT).bold()),
                Span::styled(*what, Style::new().fg(MUTED)),
            ]));
        }
    }
    lines
}
