//! The page laid out, and its left side: what it is, the cards, the scenes, the checks.

use super::*;

/// Draws the page over everything but the key hints.
pub fn draw(frame: &mut Frame, view: &View, now: Timestamp, spin: &'static str, focus: &Focus) {
    let area = frame.area();
    // A margin all round: two columns at the sides, one row above and below (a cell is
    // about twice as tall as wide), then the footer of key hints.
    let page = Rect {
        x: area.x + 2,
        y: area.y + 1,
        width: area.width.saturating_sub(4),
        height: area.height.saturating_sub(3),
    };
    // Everything but the footer of key hints.
    frame.render_widget(
        Clear,
        Rect {
            height: area.height.saturating_sub(1),
            ..area
        },
    );
    let scene = scene(view, focus.scene.as_deref());
    let ctx = Ctx {
        view,
        focus,
        spin,
        now,
        scene,
    };
    let [head, _, body] = Layout::vertical([
        Constraint::Length(4),
        Constraint::Length(1),
        Constraint::Min(3),
    ])
    .areas(page);
    // The decision sits over the right pane, flush with its edges.
    let right = match view.config.tui.home_layout {
        HomeLayout::Columns => halves(body)[1],
        HomeLayout::Tabs => split(body)[1],
    };
    ctx.header(frame, head, right.x);

    match view.config.tui.home_layout {
        HomeLayout::Columns => {
            // Checks on the left, YouTube side of the stream on the right.
            let [checks_pane, youtube_pane] = halves(body);
            let youtube = ctx.youtube(youtube_pane.width);
            let checks = ctx
                .checks(checks_pane.width.saturating_sub(4), false)
                .0
                .len() as u16
                + 2;
            let height = checks.max(youtube.len() as u16 + 1).min(body.height / 2);
            let [top, rest] =
                Layout::vertical([Constraint::Length(height), Constraint::Min(3)]).areas(body);
            let [left, right] = halves(rest);
            let [top_left, top_right] = halves(top);
            ctx.card(frame, Card::Checks, top_left, true);
            ctx.info(frame, top_right, "YouTube", youtube);
            ctx.card(frame, Card::Sources, left, true);
            ctx.card(frame, Card::Mixer, right, true);
        }
        HomeLayout::Tabs => {
            let [bar, _, rest] = Layout::vertical([
                Constraint::Length(1),
                Constraint::Length(1),
                Constraint::Min(3),
            ])
            .areas(body);
            frame.render_widget(tab_bar(view, focus.tab), bar);
            let [left, right] = split(rest);
            match focus.tab {
                0 => {
                    ctx.card(frame, Card::Checks, left, false);
                    let youtube = ctx.youtube(right.width);
                    let status = ctx.status(right.width);
                    let devices = ctx.devices(right.width);
                    let session = ctx.session(right.width);
                    let [s0, _, s1, _, s2, _, s3] = Layout::vertical([
                        Constraint::Length(youtube.len() as u16 + 1),
                        Constraint::Length(1),
                        Constraint::Length(status.len() as u16 + 1),
                        Constraint::Length(1),
                        Constraint::Length(devices.len() as u16 + 1),
                        Constraint::Length(1),
                        Constraint::Fill(1),
                    ])
                    .areas(right);
                    ctx.info(frame, s0, "YouTube", youtube);
                    ctx.info(frame, s1, "Status", status);
                    ctx.info(frame, s2, "Devices", devices);
                    ctx.info(frame, s3, "Session", session);
                }
                tab => {
                    let card = if tab == 1 { Card::Mixer } else { Card::Sources };
                    ctx.card(frame, card, left, false);
                    ctx.scene_list(frame, right);
                }
            }
        }
    }
}

/// The `tabs` layout's two panes: the card, and what sits beside it.
pub(super) fn split(area: Rect) -> [Rect; 2] {
    Layout::horizontal([Constraint::Percentage(62), Constraint::Percentage(38)])
        .spacing(2)
        .areas(area)
}

/// Two columns of `area`, 2 apart.
pub(super) fn halves(area: Rect) -> [Rect; 2] {
    Layout::horizontal([Constraint::Percentage(50), Constraint::Percentage(50)])
        .spacing(2)
        .areas(area)
}

/// The `tabs` layout's tab bar: the open tab lit, each with a count.
pub(super) fn tab_bar(view: &View, tab: usize) -> Line<'static> {
    let open = view
        .preflight
        .iter()
        .filter(|c| c.state != CheckState::Ok)
        .count();
    // Only Checks carries a mark: what needs you, or that all pass.
    let marks = [
        if open == 0 {
            " ✔".to_owned()
        } else {
            format!(" ✖{open}")
        },
        String::new(),
        String::new(),
    ];
    let mut spans = Vec::new();
    for (i, name) in TABS.iter().enumerate() {
        let style = if i == tab {
            // Not red: the red play button is right above.
            Style::new().fg(Color::Black).bg(INFO).bold()
        } else {
            Style::new().fg(MUTED).bg(RAISED)
        };
        spans.push(Span::styled(
            format!(" {} {name}{}  ", i + 1, marks[i]),
            style,
        ));
        spans.push(Span::raw(" "));
    }
    Line::from(spans)
}

/// A card's rows (already wrapped to its inner width) and the row holding the focus.
pub(super) type Section = (Vec<Line<'static>>, Option<usize>);

/// How far to scroll `lines` (wrapped at `width`) so the line `focus` ends inside `height`
/// rows; 0 when nothing in the card is focused.
pub(super) fn scroll_to(lines: &[Line], focus: Option<usize>, width: u16, height: u16) -> u16 {
    let Some(focus) = focus else {
        return 0;
    };
    let rows = |l: &Line| l.width().div_ceil(usize::from(width.max(1))).max(1);
    let end: usize = lines.iter().take(focus + 1).map(rows).sum();
    end.saturating_sub(usize::from(height)) as u16
}

impl Ctx<'_> {
    /// The item under the focus in `card`, if that card has the focus.
    pub(super) fn focused(&self, card: Card) -> Option<Item> {
        (self.focus.card == card)
            .then(|| {
                items(self.view, card, &self.scene)
                    .into_iter()
                    .nth(self.focus.pick)
            })
            .flatten()
    }

    /// Logo, episode, link; top right the decision: buttons, state and verdict.
    /// `pane` is where the right pane starts: the buttons column begins there.
    pub(super) fn header(&self, frame: &mut Frame, area: Rect, pane: u16) {
        let view = self.view;
        let room = (area.x + area.width).saturating_sub(pane).max(40);
        let [logo, who, right] = Layout::horizontal([
            Constraint::Length(14),
            Constraint::Min(10),
            Constraint::Length(room),
        ])
        .areas(area);
        // A red play button, 11 by 4. The triangle's edges fall an eighth of a row at a time
        // (lower eighth blocks; under the middle, red on white), so they slope smoothly
        // with only Block Elements, which terminals draw themselves.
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
        let title = view
            .meta
            .title_at_start
            .clone()
            .unwrap_or_else(|| format!("Episode {}", view.meta.episode));
        let tag = if view.begun {
            Span::styled(" ● STARTED ", Style::new().fg(Color::Black).bg(OK).bold())
        } else if view.fresh {
            Span::styled(" DRAFT ", Style::new().fg(Color::Black).bg(WARN).bold())
        } else {
            Span::styled(" RESUME ", Style::new().fg(Color::Black).bg(WARN).bold())
        };
        frame.render_widget(
            Paragraph::new(vec![
                Line::from(vec![
                    Span::styled(
                        format!("#{:03}  ", view.meta.episode),
                        Style::new().fg(ACCENT).bold(),
                    ),
                    Span::styled(title, Style::new().fg(TEXT).bold()),
                ]),
                Line::styled(
                    if view.meta.video_id.is_empty() {
                        "recording only, nothing is streamed".into()
                    } else {
                        format!("youtu.be/{}", view.meta.video_id)
                    },
                    Style::new().fg(INFO),
                ),
                // The series is what went wrong when a stream started in the wrong one: a loud
                // block, with the way to change it right beside it.
                Line::from(vec![
                    Span::styled(
                        " SERIES ",
                        Style::new()
                            .fg(Color::Black)
                            .bg(WARN)
                            .add_modifier(Modifier::DIM),
                    ),
                    Span::styled(
                        format!(" {} ", view.series.name.to_uppercase()),
                        Style::new().fg(Color::Black).bg(WARN).bold(),
                    ),
                    Span::styled(
                        if view.begun || view.series.all.len() < 2 {
                            String::new()
                        } else {
                            "  c: change".into()
                        },
                        Style::new().fg(WARN).bold(),
                    ),
                    Span::styled(
                        format!(
                            "  ·  {} episodes  ·  {} on air  ·  {}",
                            view.series.episodes,
                            ac_core::time::hms(view.series.aired_s),
                            view.session
                        ),
                        Style::new().fg(FAINT),
                    ),
                ]),
                Line::from(tag),
            ]),
            who,
        );

        // The buttons: as tall as the logo, each with its key under the label. Keys work
        // from anywhere on Home, so the buttons never take the focus.
        let buttons: Vec<(&str, String, Style)> = if view.begun {
            vec![(
                "Dashboard",
                "esc".into(),
                Style::new().fg(Color::Black).bg(ACCENT),
            )]
        } else {
            let start = if go_live(view) {
                "Go Live"
            } else if view.meta.video_id.is_empty() {
                "Record"
            } else if view.fresh {
                "Start"
            } else {
                "Resume"
            };
            vec![
                // With several series the button says which one it starts in.
                (
                    start,
                    if view.series.all.len() > 1 {
                        format!("s · {}", view.series.short)
                    } else {
                        "s".into()
                    },
                    Style::new().fg(Color::Black).bg(ACCENT),
                ),
                ("Quit", "q".into(), Style::new().fg(TEXT).bg(RAISED)),
            ]
        };
        let mut x = right.x + right.width;
        for (label, key, style) in buttons.into_iter().rev() {
            let width = (label.chars().count().max(key.chars().count()) as u16 + 8).max(12);
            x = x.saturating_sub(width);
            let area = Rect { x, width, ..right };
            frame.render_widget(
                Paragraph::new(vec![
                    Line::raw(""),
                    Line::styled(label.to_owned(), style.bold()),
                    Line::styled(key.clone(), style.add_modifier(Modifier::DIM)),
                    Line::raw(""),
                ])
                .alignment(Alignment::Center)
                .style(style),
                area,
            );
            x = x.saturating_sub(2);
        }
    }

    /// Information that is only read: a small label and rows, no border.
    pub(super) fn info(
        &self,
        frame: &mut Frame,
        area: Rect,
        label: &str,
        rows: Vec<Line<'static>>,
    ) {
        let mut lines = vec![Line::styled(
            label.to_uppercase(),
            Style::new().fg(FAINT).bold(),
        )];
        lines.extend(rows);
        frame.render_widget(Paragraph::new(lines), area);
    }

    /// A card you act on: a rounded border (lit when it has the focus), its title, the
    /// content scrolled to the focus, and in the bottom border what Enter does there.
    pub(super) fn card(&self, frame: &mut Frame, card: Card, area: Rect, scene_tabs: bool) {
        let view = self.view;
        let lit = self.focus.card == card;
        let mut title = Vec::new();
        if let Some(n) = number(view, card).filter(|_| scene_tabs) {
            let chip = if lit {
                // Dark red: Home's header above has bright red of its own.
                // Sky blue: Home's header above is red.
                Style::new().fg(Color::Black).bg(INFO).bold()
            } else {
                Style::new().fg(MUTED).bg(RAISED)
            };
            title.push(Span::raw(" "));
            title.push(Span::styled(format!(" {n} "), chip));
        }
        title.push(Span::styled(
            match card {
                Card::Checks => " Checks ",
                Card::Mixer => " Mixer ",
                Card::Sources => " Sources ",
            },
            Style::new().fg(if lit { TEXT } else { MUTED }).bold(),
        ));
        if scene_tabs && matches!(card, Card::Mixer | Card::Sources) {
            title.extend(self.scene_tabs(area.width.saturating_sub(14)));
        }
        let mut block = Block::bordered()
            .border_type(BorderType::Rounded)
            .border_style(Style::new().fg(if lit { ACCENT } else { BORDER }))
            .title(Line::from(title))
            .padding(Padding::horizontal(1));
        if card == Card::Checks {
            let (ok, _, total) = counts(&view.preflight);
            block = block.title(
                Span::styled(format!(" ✔ {ok}/{total} "), Style::new().fg(OK))
                    .into_right_aligned_line(),
            );
        }
        let inner = block.inner(area);
        let (lines, focus) = match card {
            Card::Checks => self.checks(inner.width, !scene_tabs),
            Card::Mixer => self.mixer(inner.width),
            Card::Sources => self.sources(inner.width),
        };
        let scroll = scroll_to(&lines, focus, inner.width, inner.height);
        if let Some(item) = self.focused(card) {
            block = block.title_bottom(hint(&item, view));
        }
        if lines.len() > usize::from(scroll) + usize::from(inner.height) {
            block = block
                .title_bottom(Span::styled(" ↓ ", Style::new().fg(WARN)).into_right_aligned_line());
        }
        frame.render_widget(block, area);
        frame.render_widget(Paragraph::new(lines).scroll((scroll, 0)), inner);
    }

    /// Scenes as tabs for a card's top border: shortest unique names, the shown one lit,
    /// the one on air marked; a window around the shown one when they do not all fit.
    pub(super) fn scene_tabs(&self, room: u16) -> Vec<Span<'static>> {
        let scenes = &self.view.obs.scenes;
        if scenes.is_empty() {
            return Vec::new();
        }
        let short = short_names(scenes);
        let on_air = self.view.state.scene.as_deref();
        let at = scenes.iter().position(|s| *s == self.scene).unwrap_or(0);
        let air = |i: usize| on_air == Some(scenes[i].as_str());
        let width = |i: usize| short[i].chars().count() + 2 + usize::from(air(i));
        // Widen the window around the shown scene, alternating sides, while it fits.
        let room = usize::from(room).saturating_sub(4);
        let (mut from, mut to) = (at, at);
        let mut used = width(at);
        loop {
            let mut grew = false;
            if to + 1 < scenes.len() && used + width(to + 1) <= room {
                to += 1;
                used += width(to);
                grew = true;
            }
            if from > 0 && used + width(from - 1) <= room {
                from -= 1;
                used += width(from);
                grew = true;
            }
            if !grew {
                break;
            }
        }
        let mut spans = vec![Span::styled(
            if from > 0 { "‹" } else { " " },
            Style::new().fg(FAINT),
        )];
        for (i, short) in short.iter().enumerate().take(to + 1).skip(from) {
            let name = format!(" {}{short} ", if air(i) { "●" } else { "" });
            let style = if i == at {
                Style::new().fg(Color::Black).bg(ACCENT).bold()
            } else if air(i) {
                Style::new().fg(ACCENT)
            } else {
                Style::new().fg(MUTED)
            };
            spans.push(Span::styled(name, style));
        }
        spans.push(Span::styled(
            if to + 1 < scenes.len() { "› " } else { " " },
            Style::new().fg(FAINT),
        ));
        spans
    }

    /// Every scene, one per line (the `tabs` layout): the shown one lit, the one on air
    /// marked. Ctrl+j/k move through them.
    pub(super) fn scene_list(&self, frame: &mut Frame, area: Rect) {
        let on_air = self.view.state.scene.as_deref();
        let width = area.width.saturating_sub(2);
        let mut lines = Vec::new();
        let mut focus = None;
        for scene in &self.view.obs.scenes {
            let air = on_air == Some(scene.as_str());
            let shown = *scene == self.scene;
            let line = Line::from(vec![
                Span::raw(" "),
                Span::styled(if air { "● " } else { "  " }, Style::new().fg(ACCENT)),
                Span::styled(
                    scene.clone(),
                    Style::new().fg(if shown || air { TEXT } else { MUTED }),
                ),
            ]);
            if shown {
                focus = Some(lines.len());
            }
            lines.push(lit(line, shown, width));
        }
        if lines.is_empty() {
            lines.push(Line::styled(" OBS not connected", Style::new().fg(FAINT)));
        }
        let block = Block::bordered()
            .border_type(BorderType::Rounded)
            .border_style(Style::new().fg(BORDER))
            .title(Span::styled(" Scenes ", Style::new().fg(MUTED).bold()))
            .title_bottom(Span::styled(" ^j/k ", Style::new().fg(MUTED)));
        let inner = block.inner(area);
        let scroll = scroll_to(&lines, focus, inner.width, inner.height);
        frame.render_widget(block, area);
        frame.render_widget(Paragraph::new(lines).scroll((scroll, 0)), inner);
    }

    /// Checks that are not fine, each with its fix; with `passing`, the fine ones after.
    pub(super) fn checks(&self, width: u16, passing: bool) -> Section {
        let w = usize::from(width);
        let checks = sorted_checks(self.view);
        let open: Vec<&&Check> = checks
            .iter()
            .filter(|c| c.state != CheckState::Ok)
            .collect();
        let mut lines = Vec::new();
        let mut focus = None;
        let lit_item = self.focused(Card::Checks);
        if open.is_empty() && !passing {
            lines.push(Line::styled("✔ all pass", Style::new().fg(OK)));
        }
        for c in open {
            let (mark, style) = match c.state {
                CheckState::Fail => ("✖", Style::new().fg(ACCENT).bold()),
                _ => (self.spin, Style::new().fg(MUTED)),
            };
            let key = fix_key(c);
            let on = key.is_some() && lit_item == key.map(Item::Fix);
            let mut spans = vec![
                Span::raw(" "),
                Span::styled(format!("{mark} "), style),
                Span::styled(c.label.clone(), Style::new().fg(TEXT).bold()),
            ];
            if !c.detail.is_empty() {
                spans.push(Span::styled(
                    format!("  {}", c.detail),
                    Style::new().fg(FAINT),
                ));
            }
            let mut rows = crate::wrap(Line::from(spans), w, 3);
            if !c.fix.is_empty() {
                let mut fix = vec![Span::raw("   ")];
                match key {
                    Some(key) => {
                        fix.push(Span::styled(
                            format!(" {key} "),
                            Style::new().fg(Color::Black).bg(WARN).bold(),
                        ));
                        fix.push(Span::raw(" "));
                    }
                    None => fix.push(Span::styled("↳ ", Style::new().fg(WARN))),
                }
                let indent = fix.iter().map(Span::width).sum();
                fix.push(Span::styled(c.fix.clone(), Style::new().fg(WARN)));
                rows.extend(crate::wrap(Line::from(fix), w, indent));
            }
            for row in rows {
                if on {
                    focus = Some(lines.len());
                }
                lines.push(lit(row, on, width));
            }
        }
        if passing {
            for c in checks.iter().filter(|c| c.state == CheckState::Ok) {
                let mut spans = vec![
                    Span::styled(" ✔ ", Style::new().fg(OK)),
                    Span::styled(c.label.clone(), Style::new().fg(MUTED)),
                ];
                if !c.detail.is_empty() {
                    spans.push(Span::styled(
                        format!("  {}", c.detail),
                        Style::new().fg(FAINT),
                    ));
                }
                lines.push(crate::truncate(Line::from(spans), w));
            }
        }
        (lines, focus)
    }
}
