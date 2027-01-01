//! The screen drawn.

use super::*;

impl Browser {
    pub(super) fn draw(&self, frame: &mut ratatui::Frame) {
        let t = self.started.elapsed();
        let [head, input, body, bottom] = Layout::vertical([
            Constraint::Length(4),
            Constraint::Length(3),
            Constraint::Min(3),
            Constraint::Length(1),
        ])
        .areas(frame.area());
        self.draw_header(frame, head);
        self.draw_input(frame, input, t);
        let [list, preview] = Self::split(body);
        self.draw_list(frame, list, t);
        let block = self.card(
            vec![Span::styled(
                format!(" {} ", self.preview_title()),
                Style::new().fg(MUTED).bold(),
            )],
            false,
            t,
        );
        frame.render_widget(
            Paragraph::new(style_preview(&self.preview))
                .wrap(Wrap { trim: false })
                .block(block),
            preview,
        );
        if !self.popup.is_empty() && !self.popup_off {
            self.draw_popup(frame, list);
        }
        self.draw_footer(frame, bottom, t);
        if let Some(m) = &self.modal {
            self.draw_modal(frame, m);
        }
    }

    pub(super) fn preview_title(&self) -> &'static str {
        match self.items.get(self.selected) {
            Some(Item::Hit(_)) => "Around the hit",
            Some(Item::Session(_)) => "Session",
            Some(Item::Series(_)) => "Series",
            Some(Item::Command(_)) => "What it does",
            Some(Item::Menu(_)) => "This list",
            None => "",
        }
    }

    pub(super) fn split(body: Rect) -> [Rect; 2] {
        if body.width >= 110 {
            Layout::horizontal([Constraint::Percentage(58), Constraint::Percentage(42)]).areas(body)
        } else {
            Layout::vertical([Constraint::Percentage(60), Constraint::Percentage(40)]).areas(body)
        }
    }

    /// The play button, what this is, and the library in numbers.
    pub(super) fn draw_header(&self, frame: &mut ratatui::Frame, area: Rect) {
        let [logo, who] =
            Layout::horizontal([Constraint::Length(14), Constraint::Min(10)]).areas(area);
        let fill = Style::new().bg(ACCENT);
        let white = Style::new().fg(Color::White).bg(ACCENT);
        let under = Style::new().fg(ACCENT).bg(Color::White);
        let red = || Span::styled("           ", fill);
        let row = |cells: Vec<Span<'static>>| {
            let mut spans = vec![Span::styled("    ", fill)];
            spans.extend(cells);
            spans.push(Span::styled("   ", fill));
            Line::from(spans)
        };
        frame.render_widget(
            Paragraph::new(vec![
                Line::from(red()),
                row(vec![Span::styled("█▅▃▁", white)]),
                row(vec![Span::styled("█", white), Span::styled("▃▅▇", under)]),
                Line::from(red()),
            ]),
            logo,
        );
        let breathe = mix(
            ACCENT_DIM,
            ACCENT,
            pulse(self.started.elapsed(), Duration::from_secs(3)),
        );
        frame.render_widget(
            Paragraph::new(vec![
                Line::from(vec![
                    Span::styled("browse", Style::new().fg(TEXT).bold()),
                    Span::styled("  your library", Style::new().fg(MUTED)),
                ]),
                Line::from(vec![
                    Span::styled(
                        format!("{}", self.totals.episodes),
                        Style::new().fg(TEXT).bold(),
                    ),
                    Span::styled(" episodes in ", Style::new().fg(MUTED)),
                    Span::styled(
                        format!("{}", self.totals.series),
                        Style::new().fg(TEXT).bold(),
                    ),
                    Span::styled(" series", Style::new().fg(MUTED)),
                ]),
                Line::from(match &self.totals.next {
                    Some((name, n)) => vec![
                        Span::styled("▶ ", Style::new().fg(breathe)),
                        Span::styled("next stream: ", Style::new().fg(MUTED)),
                        Span::styled(name.clone(), Style::new().fg(INFO).bold()),
                        Span::styled(format!("  #{n}"), Style::new().fg(ACCENT).bold()),
                    ],
                    None => vec![],
                }),
                Line::raw(""),
            ]),
            who,
        );
    }

    /// A card like Home's: rounded, lit (and breathing) when it has the focus.
    pub(super) fn card(
        &self,
        title: Vec<Span<'static>>,
        focus: bool,
        t: Duration,
    ) -> Block<'static> {
        let border = if focus {
            mix(
                ACCENT_DIM,
                ACCENT,
                0.55 + 0.45 * pulse(t, Duration::from_secs(2)),
            )
        } else {
            BORDER
        };
        Block::bordered()
            .border_type(BorderType::Rounded)
            .border_style(Style::new().fg(border))
            .title(Line::from(title))
            .padding(Padding::horizontal(1))
    }

    /// The prompt: the list it is for, its filters as chips, the caret.
    pub(super) fn draw_input(&self, frame: &mut ratatui::Frame, area: Rect, t: Duration) {
        let q = self.query();
        let mut title = vec![Span::styled(
            format!(" {} ", q.scope.name()),
            Style::new().fg(Color::Black).bg(color(q.scope)).bold(),
        )];
        if q.scope == Scope::Actions
            && let Some(target) = &self.target
        {
            title.push(Span::styled(
                format!(" for {} ", item_name(target)),
                Style::new().fg(MUTED),
            ));
        }
        let count = self
            .items
            .iter()
            .filter(|i| !matches!(i, Item::Menu(_)))
            .count();
        title.push(Span::styled(format!(" {count} "), Style::new().fg(FAINT)));
        let caret = if (t.as_millis() / 500).is_multiple_of(2) {
            "▏"
        } else {
            " "
        };
        let sigil = q.scope.sigil();
        let mut line = vec![Span::styled(
            if sigil.is_empty() {
                "❯ ".to_owned()
            } else {
                format!("{sigil} ")
            },
            Style::new().fg(color(q.scope)).bold(),
        )];
        let rest = self
            .input
            .strip_prefix(['@', '#', '>'])
            .unwrap_or(&self.input);
        line.extend(filter_spans(rest));
        line.push(Span::styled(caret, Style::new().fg(ACCENT)));
        if self.input.is_empty() {
            line.push(Span::styled(
                " words to search, @ sessions, # series, > actions, or a filter like kind:chat",
                Style::new().fg(FAINT),
            ));
        }
        if self.searching {
            line.push(Span::styled(
                format!("   {} by meaning...", crate::theme::spinner(t)),
                Style::new().fg(WARN),
            ));
        }
        frame.render_widget(
            Paragraph::new(Line::from(line)).block(self.card(title, true, t)),
            area,
        );
    }

    pub(super) fn draw_list(&self, frame: &mut ratatui::Frame, area: Rect, t: Duration) {
        let q = self.query();
        let words = query_words(&q.text);
        let longest = self
            .items
            .iter()
            .filter_map(|i| {
                if let Item::Series(x) = i {
                    Some(x.episodes)
                } else {
                    None
                }
            })
            .max()
            .unwrap_or(1)
            .max(1);
        let mut colors = self.colors.borrow_mut();
        let lines: Vec<Line> = self
            .items
            .iter()
            .map(|item| match item {
                Item::Hit(r) => {
                    let mut spans = vec![kind_chip(&r.kind), Span::raw(" ")];
                    spans.push(Span::styled(short(&r.session), Style::new().fg(FAINT)));
                    spans.push(Span::styled(
                        format!(" {:>8} ", r.when),
                        Style::new().fg(MUTED),
                    ));
                    if !r.who.is_empty() {
                        spans.push(Span::styled(
                            format!("{} ", r.who),
                            Style::new().fg(colors.get(&r.who)).bold(),
                        ));
                    }
                    spans.extend(highlight(&flat(&r.text), &words));
                    match r.how.as_str() {
                        "words+meaning" => spans.push(Span::styled(" ◆", Style::new().fg(OK))),
                        "meaning" => spans.push(Span::styled(" ◇", Style::new().fg(INFO))),
                        _ => {}
                    }
                    Line::from(spans)
                }
                Item::Session(s) => {
                    let mut spans = vec![
                        kind_chip("session"),
                        Span::styled(
                            format!(" {} ", short(&s.name)),
                            Style::new().fg(if s.rehearse { FAINT } else { TEXT }),
                        ),
                        Span::styled(
                            format!("{:<12} ", s.series),
                            Style::new().fg(colors.get(&s.series)),
                        ),
                        status_chip(&s.status),
                        Span::styled(format!(" {:>8} ", s.length), Style::new().fg(MUTED)),
                    ];
                    spans.extend(step_chips(&s.steps));
                    spans.push(Span::styled(
                        format!(" {}", s.title),
                        Style::new().fg(MUTED),
                    ));
                    Line::from(spans)
                }
                Item::Series(s) => {
                    let color = colors.get(&s.slug);
                    let width = 16;
                    let full = (s.episodes * width / longest).min(width);
                    Line::from(vec![
                        Span::styled(
                            if s.current { "★ " } else { "  " },
                            Style::new().fg(ACCENT).bold(),
                        ),
                        Span::styled(format!("{:<16}", s.slug), Style::new().fg(color).bold()),
                        Span::styled("█".repeat(full), Style::new().fg(color)),
                        Span::styled("░".repeat(width - full), Style::new().fg(FAINT)),
                        Span::styled(format!(" {:>3} ep ", s.episodes), Style::new().fg(TEXT)),
                        Span::styled(format!("{:>9}  ", s.length), Style::new().fg(MUTED)),
                        Span::styled(format!("next #{:<3} ", s.next), Style::new().fg(INFO)),
                        Span::styled(s.name.clone(), Style::new().fg(MUTED)),
                    ])
                }
                Item::Command(c) => Line::from(vec![
                    Span::styled("▸ ", Style::new().fg(WARN).bold()),
                    Span::styled(format!("{:<26}", c.title), Style::new().fg(TEXT).bold()),
                    Span::styled(c.detail.clone(), Style::new().fg(MUTED)),
                ]),
                Item::Menu(m) => {
                    let sigil = m.scope.sigil();
                    Line::from(vec![
                        Span::styled(
                            format!(" {:<2}", if sigil.is_empty() { "…" } else { sigil }),
                            Style::new().fg(Color::Black).bg(color(m.scope)).bold(),
                        ),
                        Span::styled(
                            format!(" {:<12}", m.scope.name()),
                            Style::new().fg(TEXT).bold(),
                        ),
                        Span::styled(m.scope.describe(), Style::new().fg(MUTED)),
                    ])
                }
            })
            .collect();
        drop(colors);
        let mut title = vec![Span::styled(
            if self.input.is_empty() {
                " Lists and newest sessions "
            } else {
                " Results "
            },
            Style::new().fg(TEXT).bold(),
        )];
        if let Some(n) = self.notes.first() {
            title.push(Span::styled(
                format!(" {n} "),
                Style::new().fg(Color::Black).bg(WARN),
            ));
        }
        let mut block = self.card(title, false, t);
        let inner = block.inner(area);
        let height = usize::from(inner.height);
        let first = self.selected.saturating_sub(height.saturating_sub(1));
        if lines.len() > first + height {
            block = block
                .title_bottom(Span::styled(" ↓ ", Style::new().fg(WARN)).into_right_aligned_line());
        }
        *self.list_rect.borrow_mut() = (inner, first);
        let width = usize::from(inner.width);
        let shown: Vec<Line> = lines
            .into_iter()
            .enumerate()
            .skip(first)
            .take(height)
            .map(|(i, line)| {
                let mut line = truncate_line(line, width.saturating_sub(2));
                if i == self.selected {
                    let used: usize = line.spans.iter().map(|s| s.content.chars().count()).sum();
                    line.spans
                        .insert(0, Span::styled("▌", Style::new().fg(ACCENT)));
                    line.spans
                        .push(Span::raw(" ".repeat(width.saturating_sub(used + 1))));
                    line.style = Style::new().bg(SELECTED);
                } else {
                    line.spans.insert(0, Span::raw(" "));
                }
                line
            })
            .collect();
        frame.render_widget(block, area);
        if shown.is_empty() {
            frame.render_widget(
                Paragraph::new(Line::styled(
                    "nothing matches; F1 shows what can be typed",
                    Style::new().fg(FAINT),
                )),
                inner,
            );
        } else {
            frame.render_widget(Paragraph::new(shown), inner);
        }
    }

    /// The completions, floating over the top of the list.
    pub(super) fn draw_popup(&self, frame: &mut ratatui::Frame, list: Rect) {
        let n = self.popup.len().min(8);
        let rect = Rect {
            x: list.x + 1,
            y: list.y,
            width: list.width.saturating_sub(2).min(96),
            height: n as u16 + 2,
        };
        let lines: Vec<Line> = self
            .popup
            .iter()
            .take(n)
            .enumerate()
            .map(|(i, s)| {
                let mut line = Line::from(vec![
                    Span::styled(format!(" {:<14}", s.label), Style::new().fg(INFO).bold()),
                    Span::styled(s.detail.clone(), Style::new().fg(MUTED)),
                ]);
                if self.popup_sel == Some(i) {
                    line.style = Style::new().bg(SELECTED);
                }
                line
            })
            .collect();
        frame.render_widget(Clear, rect);
        let mut keys = Vec::new();
        keys.extend(hint("Tab", "complete"));
        keys.extend(hint("Esc", "close"));
        frame.render_widget(
            Paragraph::new(lines).block(
                Block::bordered()
                    .border_type(BorderType::Rounded)
                    .border_style(Style::new().fg(INFO))
                    .title(Span::styled(" complete ", Style::new().fg(INFO).bold()))
                    .title_bottom(Line::from(keys)),
            ),
            rect,
        );
    }

    pub(super) fn draw_footer(&self, frame: &mut ratatui::Frame, area: Rect, t: Duration) {
        let say = if !self.status.is_empty() {
            Span::styled(
                format!(" {} ", self.status),
                Style::new().fg(Color::Black).bg(OK).bold(),
            )
        } else if self.searching {
            Span::styled(
                format!(" {} searching ", crate::theme::spinner(t)),
                Style::new().fg(ACCENT).bold(),
            )
        } else {
            Span::raw("")
        };
        let mut spans = vec![say, Span::raw("  ")];
        let enter = match self.items.get(self.selected) {
            Some(Item::Menu(_)) => "pick",
            Some(Item::Command(_)) => "run",
            Some(Item::Series(_)) => "use it",
            Some(_) => "open",
            None => "",
        };
        if !enter.is_empty() {
            spans.extend(hint("Enter", enter));
        }
        spans.extend(hint("Ctrl-O", "actions"));
        if !self.query().text.is_empty() {
            spans.extend(hint("Ctrl-S", "by meaning"));
        }
        spans.extend(hint("F1", "guide"));
        spans.extend(hint(
            "Esc",
            if self.input.is_empty() {
                "quit"
            } else {
                "clear"
            },
        ));
        frame.render_widget(Paragraph::new(Line::from(spans)), area);
    }

    pub(super) fn draw_modal(&self, frame: &mut ratatui::Frame, m: &Modal) {
        let area = frame.area();
        let w = area.width.saturating_sub(8).min(90);
        let (title, mut lines): (&str, Vec<Line>) = match m {
            Modal::Confirm {
                text, need, typed, ..
            } => {
                let mut l: Vec<Line> = text
                    .lines()
                    .map(|x| {
                        if x.starts_with("WARNING") {
                            Line::styled(x.to_owned(), Style::new().fg(ACCENT).bold())
                        } else {
                            Line::styled(x.to_owned(), Style::new().fg(TEXT))
                        }
                    })
                    .collect();
                l.push(Line::raw(""));
                match need {
                    Some(word) => {
                        l.push(Line::from(vec![
                            Span::styled("Type ", Style::new().fg(MUTED)),
                            Span::styled(word.clone(), Style::new().fg(WARN).bold()),
                            Span::styled(" and press Enter to do it:", Style::new().fg(MUTED)),
                        ]));
                        l.push(Line::from(vec![
                            Span::styled("❯ ", Style::new().fg(ACCENT)),
                            Span::styled(typed.clone(), Style::new().fg(TEXT)),
                            Span::styled("▏", Style::new().fg(ACCENT)),
                        ]));
                    }
                    None => l.push(Line::from(
                        [hint("y", "do it"), hint("any other key", "cancel")].concat(),
                    )),
                }
                (" Are you sure? ", l)
            }
            Modal::Name { input } => (
                " New series ",
                vec![
                    Line::styled("name of the new series:", Style::new().fg(MUTED)),
                    Line::from(vec![
                        Span::styled("❯ ", Style::new().fg(ACCENT)),
                        Span::styled(input.clone(), Style::new().fg(TEXT)),
                        Span::styled("▏", Style::new().fg(ACCENT)),
                    ]),
                    Line::raw(""),
                    Line::from([hint("Enter", "make it"), hint("Esc", "cancel")].concat()),
                ],
            ),
        };
        let rows: usize = lines
            .iter()
            .map(|l| l.width().div_ceil(usize::from(w.max(5) - 4)).max(1))
            .sum();
        let h = (rows as u16 + 2).min(area.height.saturating_sub(2));
        let rect = Rect {
            x: area.x + area.width.saturating_sub(w) / 2,
            y: area.y + area.height.saturating_sub(h) / 2,
            width: w,
            height: h,
        };
        frame.render_widget(Clear, rect);
        lines.truncate(usize::from(h));
        frame.render_widget(
            Paragraph::new(lines).wrap(Wrap { trim: false }).block(
                Block::bordered()
                    .border_type(BorderType::Rounded)
                    .border_style(Style::new().fg(ACCENT))
                    .padding(Padding::horizontal(1))
                    .title(Span::styled(title, Style::new().fg(ACCENT).bold())),
            ),
            rect,
        );
    }
}
