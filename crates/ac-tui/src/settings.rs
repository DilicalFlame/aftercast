//! The settings page (`,`): the settings worth changing from the TUI, grouped in
//! sections, each saved to `aftercast.toml` the moment it changes (comments kept), then
//! reloaded so it applies live where it can.

use std::path::Path;
use std::time::{Duration, Instant};

use ac_core::command::Command;
use ac_core::config::{Config, Value};
use ac_core::obs::Media;
use ratatui::Frame;
use ratatui::layout::{Alignment, Constraint, Layout};
use ratatui::style::{Color, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Clear, Padding, Paragraph, Wrap};

pub use aftercast::settings::*;

use crate::theme::{ACCENT, FAINT, INFO, MUTED, OK, RAISED, SELECTED, TEXT, WARN, hint, mix};

/// One row of the page: a setting from `aftercast.toml`, or something live in OBS.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Row {
    Setting(usize),
    Audio(usize),
    Item(usize),
}

/// What a key press asks of the TUI.
#[derive(Debug, PartialEq)]
pub enum Outcome {
    Stay,
    Close,
    /// The file changed: reload it.
    Reload,
    /// Send this to the controller (an OBS change).
    Command(Command),
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Page {
    section: usize,
    row: usize,
    /// The search filter; `typing` while the search box has the keyboard.
    search: String,
    typing: bool,
    /// Inline editor for a number or text.
    edit: Option<String>,
    /// The last change: which key, when (for the switch animation and the status line).
    changed: Option<(&'static str, Instant)>,
    status: Option<(String, bool)>,
}

impl Page {
    /// The rows listed right now: the section's, or every match of the search (settings,
    /// OBS audio inputs and sources alike).
    fn visible(&self, all: &[Setting], obs: &Media) -> Vec<Row> {
        let q = self.search.to_lowercase();
        let hit = |texts: &[&str]| texts.iter().any(|t| t.to_lowercase().contains(&q));
        let mut rows: Vec<Row> = (0..all.len())
            .filter(|&i| {
                let s = &all[i];
                if q.is_empty() {
                    s.section == self.section
                } else {
                    hit(&[s.label, s.key, s.help, SECTIONS[s.section]])
                }
            })
            .map(Row::Setting)
            .collect();
        let live = q.is_empty() && self.section == OBS_LIVE;
        if live || !q.is_empty() {
            for (i, a) in obs.audio.iter().enumerate() {
                if live || hit(&[&a.name, "mute volume audio mic", SECTIONS[OBS_LIVE]]) {
                    rows.push(Row::Audio(i));
                }
            }
            // Sources grouped by scene, scenes in OBS's order.
            for scene in &obs.scenes {
                for (i, item) in obs.items.iter().enumerate() {
                    if item.scene == *scene
                        && (live || hit(&[&item.source, scene, "show hide source"]))
                    {
                        rows.push(Row::Item(i));
                    }
                }
            }
        }
        rows
    }

    fn selected(&self, all: &[Setting], obs: &Media) -> Option<Row> {
        self.visible(all, obs).get(self.row).copied()
    }

    /// The selected row when it is a setting.
    fn setting<'a>(&self, all: &'a [Setting], obs: &Media) -> Option<&'a Setting> {
        match self.selected(all, obs)? {
            Row::Setting(i) => Some(&all[i]),
            _ => None,
        }
    }

    /// A key on an OBS row: what to ask OBS.
    fn obs_key(
        &mut self,
        code: ratatui::crossterm::event::KeyCode,
        row: Row,
        obs: &Media,
    ) -> Option<Command> {
        use ratatui::crossterm::event::KeyCode as K;
        let cmd = match row {
            Row::Audio(i) => {
                let a = obs.audio.get(i)?;
                let volume = |db: f64| Command::Volume {
                    input: a.name.clone(),
                    db,
                };
                match code {
                    K::Enter | K::Char(' ') => Command::Mute {
                        input: a.name.clone(),
                        on: Some(!a.muted),
                    },
                    K::Char('l') | K::Right | K::Char('+') => volume((a.volume_db + 1.0).round()),
                    K::Char('h') | K::Left | K::Char('-') => volume((a.volume_db - 1.0).round()),
                    K::Char('r') => volume(0.0),
                    _ => return None,
                }
            }
            Row::Item(i) => {
                let item = obs.items.get(i)?;
                let visible = match code {
                    K::Enter | K::Char(' ') => !item.enabled,
                    K::Char('l') | K::Right => true,
                    K::Char('h') | K::Left => false,
                    _ => return None,
                };
                Command::Source {
                    source: item.source.clone(),
                    scene: Some(item.scene.clone()),
                    visible: Some(visible),
                }
            }
            Row::Setting(_) => return None,
        };
        self.changed = Some(("obs", Instant::now()));
        self.status = Some(("Sent to OBS".into(), true));
        Some(cmd)
    }

    pub fn key(
        &mut self,
        code: ratatui::crossterm::event::KeyCode,
        config: &Config,
        path: &Path,
        obs: &Media,
    ) -> Outcome {
        use ratatui::crossterm::event::KeyCode as K;
        let all = all();
        if let Some(buffer) = &mut self.edit {
            match code {
                K::Esc => self.edit = None,
                K::Backspace => {
                    buffer.pop();
                }
                K::Char(c) => buffer.push(c),
                K::Enter => {
                    let buffer = self.edit.take().unwrap_or_default();
                    let Some(s) = self.setting(&all, obs) else {
                        return Outcome::Stay;
                    };
                    let value = match s.kind {
                        Kind::Int { min, max, .. } => match buffer.trim().parse::<i64>() {
                            Ok(n) => Value::Int(n.clamp(min, max)),
                            Err(_) => {
                                return self.fail(format!("{:?} is not a whole number", buffer));
                            }
                        },
                        Kind::Float { min, max, .. } => match buffer.trim().parse::<f64>() {
                            Ok(n) if n.is_finite() => Value::Float(n.clamp(min, max)),
                            _ => return self.fail(format!("{:?} is not a number", buffer)),
                        },
                        _ => Value::Text(buffer.trim().to_owned()),
                    };
                    return self.save(s, Some(value), path);
                }
                _ => {}
            }
            return Outcome::Stay;
        }
        if self.typing {
            match code {
                K::Esc => {
                    self.search.clear();
                    self.typing = false;
                }
                K::Enter | K::Down | K::Tab => self.typing = false,
                K::Backspace => {
                    self.search.pop();
                }
                K::Char(c) => self.search.push(c),
                _ => {}
            }
            self.row = 0;
            return Outcome::Stay;
        }
        let len = self.visible(&all, obs).len();
        if let Some(row @ (Row::Audio(_) | Row::Item(_))) = self.selected(&all, obs)
            && let Some(cmd) = self.obs_key(code, row, obs)
        {
            return Outcome::Command(cmd);
        }
        match code {
            // Esc clears a search first, then closes.
            K::Esc if !self.search.is_empty() => {
                self.search.clear();
                self.row = 0;
            }
            K::Esc | K::Char('q') | K::Char(',') => return Outcome::Close,
            K::Char('/') => {
                self.typing = true;
                self.row = 0;
            }
            K::Char('j') | K::Down => self.row = (self.row + 1).min(len.saturating_sub(1)),
            K::Char('k') | K::Up => self.row = self.row.saturating_sub(1),
            K::Char('g') | K::Home => self.row = 0,
            K::Char('G') | K::End => self.row = len.saturating_sub(1),
            K::Tab | K::Char(']') => self.go(self.section as isize + 1),
            K::BackTab | K::Char('[') => self.go(self.section as isize - 1),
            K::Char(c @ '1'..='9') => {
                let n = c as usize - '1' as usize;
                if n < SECTIONS.len() {
                    self.go(n as isize);
                }
            }
            K::Char('r') => {
                if let Some(s) = self.setting(&all, obs) {
                    return self.save(s, None, path);
                }
            }
            K::Enter | K::Char(' ') => {
                let Some(s) = self.setting(&all, obs) else {
                    return Outcome::Stay;
                };
                let current = (s.get)(config);
                return match (s.kind, current) {
                    (Kind::Bool, Value::Bool(b)) => self.save(s, Some(Value::Bool(!b)), path),
                    (Kind::Choice(_), _) => self.step(s, 1, config, path),
                    (_, v) => {
                        self.edit = Some(match v {
                            Value::Text(t) => t,
                            v => show(&v),
                        });
                        Outcome::Stay
                    }
                };
            }
            K::Char('l') | K::Right | K::Char('+') => {
                if let Some(s) = self.setting(&all, obs) {
                    return self.step(s, 1, config, path);
                }
            }
            K::Char('h') | K::Left | K::Char('-') => {
                if let Some(s) = self.setting(&all, obs) {
                    return self.step(s, -1, config, path);
                }
            }
            _ => {}
        }
        Outcome::Stay
    }

    fn go(&mut self, section: isize) {
        self.search.clear();
        self.section = section.rem_euclid(SECTIONS.len() as isize) as usize;
        self.row = 0;
    }

    /// ←/→: a switch goes off/on, a choice moves, a number steps.
    fn step(&mut self, s: &Setting, dir: i64, config: &Config, path: &Path) -> Outcome {
        let value = match (s.kind, (s.get)(config)) {
            (Kind::Bool, Value::Bool(b)) => {
                if b == (dir > 0) {
                    return Outcome::Stay;
                }
                Value::Bool(dir > 0)
            }
            (Kind::Choice(options), Value::Text(t)) => {
                let i = options.iter().position(|o| *o == t).unwrap_or(0) as i64;
                let n = options.len() as i64;
                Value::Text(options[(i + dir).rem_euclid(n) as usize].to_owned())
            }
            (Kind::Int { min, max, step }, Value::Int(v)) => {
                Value::Int((v + dir * step).clamp(min, max))
            }
            (Kind::Float { min, max, step }, Value::Float(v)) => {
                Value::Float((v + dir as f64 * step).clamp(min, max))
            }
            _ => return Outcome::Stay,
        };
        self.save(s, Some(value), path)
    }

    fn save(&mut self, s: &Setting, value: Option<Value>, path: &Path) -> Outcome {
        let reset = value.is_none();
        match ac_core::config::set_value(path, s.key, value) {
            Ok(()) => {
                self.changed = Some((s.key, Instant::now()));
                let what = if reset { "Reset to default" } else { "Saved" };
                self.status = Some((format!("{what} · {}", s.when.text()), true));
                Outcome::Reload
            }
            Err(e) => self.fail(e.to_string()),
        }
    }

    fn fail(&mut self, message: String) -> Outcome {
        self.status = Some((message, false));
        Outcome::Stay
    }

    pub fn hints(&self) -> Vec<Span<'static>> {
        let pairs: &[(&str, &str)] = if self.edit.is_some() {
            &[("Enter", "save"), ("Esc", "cancel")]
        } else if self.typing {
            &[
                ("type", "to search"),
                ("Enter", "results"),
                ("Esc", "clear"),
            ]
        } else {
            &[
                ("j/k", "move"),
                ("Space", "toggle / edit"),
                ("h/l", "change"),
                ("Tab", "section"),
                ("/", "search"),
                ("r", "reset"),
                ("Esc", "close"),
            ]
        };
        let mut spans = vec![Span::raw(" ")];
        for (k, l) in pairs {
            spans.extend(hint(k, l));
        }
        spans
    }

    /// The page, in cards like Home: Sections on the left; the section's settings in a lit
    /// card (keys act there); under it, the selected setting described in one line and a
    /// row of tags (key, default, when it applies).
    pub fn draw(
        &self,
        frame: &mut Frame,
        config: &Config,
        path: &Path,
        obs: &Media,
        scene: Option<&str>,
        motion: bool,
    ) {
        let all = all();
        let defaults = Config::default();
        let area = frame.area();
        let full = ratatui::layout::Rect {
            height: area.height.saturating_sub(1),
            ..area
        };
        frame.render_widget(Clear, full);
        let page = ratatui::layout::Rect {
            x: full.x + 1,
            width: full.width.saturating_sub(2),
            ..full
        };
        let [head, _, body, status] = Layout::vertical([
            Constraint::Length(1),
            Constraint::Length(1),
            Constraint::Min(4),
            Constraint::Length(1),
        ])
        .areas(page);

        // Header: the title and file; on the right, the search box.
        let visible = self.visible(&all, obs);
        let search = if self.typing || !self.search.is_empty() {
            let caret = if self.typing { "▏" } else { "" };
            vec![
                Span::styled(" / ", Style::new().fg(Color::Black).bg(INFO).bold()),
                Span::styled(format!(" {}{caret} ", self.search), Style::new().fg(TEXT)),
                Span::styled(format!("{} ", visible.len()), Style::new().fg(FAINT)),
            ]
        } else {
            vec![
                Span::styled(" / ", Style::new().fg(MUTED).bg(RAISED)),
                Span::styled(" search ", Style::new().fg(FAINT)),
            ]
        };
        let [title, find] =
            Layout::horizontal([Constraint::Min(10), Constraint::Length(30)]).areas(head);
        frame.render_widget(
            Line::from(vec![
                Span::styled(" ◉ ", Style::new().fg(Color::Black).bg(ACCENT).bold()),
                Span::styled(" Settings  ", Style::new().fg(TEXT).bold()),
                Span::styled(path.display().to_string(), Style::new().fg(FAINT)),
            ]),
            title,
        );
        frame.render_widget(Line::from(search).alignment(Alignment::Right), find);

        let [side, main] = Layout::horizontal([Constraint::Length(26), Constraint::Min(20)])
            .spacing(1)
            .areas(body);

        // Sections: number, name, and a dot with how many settings differ from the default.
        let mut lines = Vec::new();
        for (i, name) in SECTIONS.iter().enumerate() {
            let changed = all
                .iter()
                .filter(|s| s.section == i && (s.get)(config) != (s.get)(&defaults))
                .count();
            let active = self.search.is_empty() && i == self.section;
            let (chip, label) = if active {
                (
                    Style::new().fg(Color::Black).bg(ACCENT).bold(),
                    Style::new().fg(TEXT).bold(),
                )
            } else {
                (Style::new().fg(MUTED).bg(RAISED), Style::new().fg(MUTED))
            };
            let mut spans = vec![
                Span::styled(format!(" {} ", i + 1), chip),
                Span::styled(format!(" {name}"), label),
            ];
            if i == OBS_LIVE {
                if obs.scenes.is_empty() {
                    spans.push(Span::styled(" ○", Style::new().fg(FAINT)));
                } else if obs.audio.iter().any(|a| a.is_mic() && a.muted) {
                    spans.push(Span::styled(" mic off", Style::new().fg(ACCENT)));
                }
            }
            if changed > 0 {
                spans.push(Span::styled(
                    format!(" •{changed}"),
                    Style::new().fg(ACCENT),
                ));
            }
            lines.push(Line::from(spans));
            lines.push(Line::raw(""));
        }
        let sections = Block::bordered()
            .border_type(BorderType::Rounded)
            .border_style(Style::new().fg(crate::theme::BORDER))
            .title(Span::styled(" Sections ", Style::new().fg(MUTED).bold()))
            .title_bottom(Span::styled(" Tab 1-9 ", Style::new().fg(FAINT)))
            .padding(Padding::new(1, 1, 1, 0));
        frame.render_widget(Paragraph::new(lines).block(sections), side);

        // The settings: the lit card.
        let [list_area, _, about] = Layout::vertical([
            Constraint::Min(3),
            Constraint::Length(1),
            Constraint::Length(3),
        ])
        .areas(main);
        let heading = if self.search.is_empty() {
            format!(" {} ", SECTIONS[self.section])
        } else {
            format!(" “{}” ", self.search)
        };
        let list_block = Block::bordered()
            .border_type(BorderType::Rounded)
            .border_style(Style::new().fg(ACCENT))
            .title(Span::styled(heading, Style::new().fg(TEXT).bold()))
            .padding(Padding::new(0, 1, 1, 0));
        let list = list_block.inner(list_area);
        let width = list.width as usize;
        let mut rows = Vec::new();
        if visible.is_empty() {
            let empty = if self.search.is_empty() && self.section == OBS_LIVE {
                "  OBS not connected"
            } else {
                "  nothing matches"
            };
            rows.push(Line::styled(empty, Style::new().fg(FAINT)));
        }
        let mut group = "";
        let mut selected_line = 0;
        for (r, &row) in visible.iter().enumerate() {
            if r == self.row {
                selected_line = rows.len();
            }
            let i = match row {
                Row::Setting(i) => i,
                other => {
                    let prefix = !self.search.is_empty();
                    rows.push(obs_row(other, obs, scene, r == self.row, prefix, width));
                    continue;
                }
            };
            let s = &all[i];
            // A sub-heading where the group changes (not in search results).
            if self.search.is_empty() && !s.group.is_empty() && s.group != group {
                if !rows.is_empty() {
                    rows.push(Line::raw(""));
                }
                rows.push(Line::styled(
                    format!("  {}", s.group.to_uppercase()),
                    Style::new().fg(MUTED).bold(),
                ));
                if r == self.row {
                    selected_line = rows.len();
                }
            }
            group = s.group;
            let value = (s.get)(config);
            let modified = value != (s.get)(&defaults);
            let selected = r == self.row;
            let mut label = String::new();
            if !self.search.is_empty() {
                label.push_str(&format!("{} › ", SECTIONS[s.section]));
            }
            label.push_str(s.label);
            let mut left = vec![
                Span::styled(if selected { "▍" } else { " " }, Style::new().fg(ACCENT)),
                Span::styled(if modified { "• " } else { "  " }, Style::new().fg(ACCENT)),
                Span::styled(
                    label,
                    if selected {
                        Style::new().fg(TEXT).bold()
                    } else {
                        Style::new().fg(TEXT)
                    },
                ),
            ];
            if s.when == When::Restart {
                left.push(Span::styled(" ↻", Style::new().fg(FAINT)));
            }
            let just = self
                .changed
                .filter(|(k, at)| *k == s.key && at.elapsed() < Duration::from_millis(400))
                .map(|(_, at)| at.elapsed().as_secs_f64() / 0.4);
            let right = if selected && self.edit.is_some() {
                let buffer = self.edit.clone().unwrap_or_default();
                vec![Span::styled(
                    format!(" {buffer}▏ "),
                    Style::new().fg(TEXT).bg(RAISED),
                )]
            } else {
                widget(&s.kind, &value, selected, if motion { just } else { None })
            };
            let used: usize = left.iter().chain(&right).map(Span::width).sum();
            let mut spans = left;
            spans.push(Span::raw(" ".repeat(width.saturating_sub(used))));
            spans.extend(right);
            let mut line = Line::from(spans);
            if selected {
                line = line.style(Style::new().bg(SELECTED));
            }
            rows.push(line);
        }
        let skip = (selected_line + 1).saturating_sub(list.height as usize);
        let rows: Vec<Line> = rows.into_iter().skip(skip).collect();
        frame.render_widget(list_block, list_area);
        frame.render_widget(Paragraph::new(rows), list);

        // The selected one, described: its name and one line, then tags.
        let tag = |text: String, color: Color| {
            Span::styled(format!(" {text} "), Style::new().fg(color).bg(RAISED))
        };
        let described =
            if let Some(text) = self.selected(&all, obs).and_then(|row| obs_about(row, obs)) {
                Some(text)
            } else {
                self.setting(&all, obs).map(|s| {
                    let default = show(&(s.get)(&defaults));
                    let when = if s.when == When::Now { OK } else { WARN };
                    vec![
                        Line::styled(format!(" {}", s.help), Style::new().fg(TEXT)),
                        Line::raw(""),
                        Line::from(vec![
                            Span::raw(" "),
                            tag(s.key.to_owned(), FAINT),
                            Span::raw(" "),
                            tag(format!("default {default}"), MUTED),
                            Span::raw(" "),
                            tag(s.when.short().to_owned(), when),
                        ]),
                    ]
                })
            };
        if let Some(text) = described {
            frame.render_widget(Paragraph::new(text).wrap(Wrap { trim: false }), about);
        }

        // Result of the last change, fading after a few seconds.
        if let Some((message, ok)) = &self.status {
            let age = self
                .changed
                .map_or(0.0, |(_, at)| at.elapsed().as_secs_f64());
            let base = if *ok { OK } else { ACCENT };
            let color = if *ok {
                mix(base, FAINT, (age - 3.0) / 2.0)
            } else {
                base
            };
            let mark = if *ok { "✔" } else { "✖" };
            frame.render_widget(
                Paragraph::new(Line::styled(
                    format!(" {mark} {message}"),
                    Style::new().fg(color),
                )),
                status,
            );
        }
    }
}

/// An OBS row: an audio input with its volume and mute switch, or a source with its
/// visibility switch.
fn obs_row(
    row: Row,
    obs: &Media,
    program: Option<&str>,
    selected: bool,
    prefix: bool,
    width: usize,
) -> Line<'static> {
    let arrows = Style::new().fg(if selected { MUTED } else { FAINT });
    let name_style = if selected {
        Style::new().fg(TEXT).bold()
    } else {
        Style::new().fg(TEXT)
    };
    let mut left = vec![
        Span::styled(if selected { "▍" } else { " " }, Style::new().fg(ACCENT)),
        Span::raw("  "),
    ];
    if prefix {
        left.push(Span::styled(
            format!("{} › ", SECTIONS[OBS_LIVE]),
            Style::new().fg(TEXT),
        ));
    }
    let right = match row {
        Row::Audio(i) => {
            let a = &obs.audio[i];
            left.push(Span::styled(a.name.clone(), name_style));
            let kind = if a.is_mic() {
                "mic"
            } else if a.kind.contains("output_capture") {
                "desktop"
            } else {
                "audio"
            };
            left.push(Span::styled(format!("  {kind}"), Style::new().fg(FAINT)));
            let (track, label, color) = if a.muted {
                ("●━━", " muted ", ACCENT)
            } else {
                ("━━●", " live  ", OK)
            };
            vec![
                Span::styled("‹ ", arrows),
                Span::styled(format!("{:.1} dB", a.volume_db), Style::new().fg(TEXT)),
                Span::styled(" ›  ", arrows),
                Span::styled(track, Style::new().fg(color)),
                Span::styled(label, Style::new().fg(if a.muted { ACCENT } else { TEXT })),
            ]
        }
        Row::Item(i) => {
            let item = &obs.items[i];
            let on_air = program == Some(item.scene.as_str());
            left.push(Span::styled(
                if on_air { "● " } else { "  " },
                Style::new().fg(ACCENT),
            ));
            left.push(Span::styled(
                format!("{} › ", item.scene),
                Style::new().fg(MUTED),
            ));
            left.push(Span::styled(item.source.clone(), name_style));
            let (track, label, color) = if item.enabled {
                ("━━●", " shown ", OK)
            } else {
                ("●━━", " hidden", FAINT)
            };
            vec![
                Span::styled(track, Style::new().fg(color)),
                Span::styled(
                    label,
                    Style::new().fg(if item.enabled { TEXT } else { MUTED }),
                ),
            ]
        }
        Row::Setting(_) => Vec::new(),
    };
    let used: usize = left.iter().chain(&right).map(Span::width).sum();
    let mut spans = left;
    spans.push(Span::raw(" ".repeat(width.saturating_sub(used + 1))));
    spans.extend(right);
    let line = Line::from(spans);
    if selected {
        line.style(Style::new().bg(SELECTED))
    } else {
        line
    }
}

/// The description under the list for an OBS row: its name, what the keys do, tags.
fn obs_about(row: Row, obs: &Media) -> Option<Vec<Line<'static>>> {
    let (title, keys, tag) = match row {
        Row::Audio(i) => {
            let a = obs.audio.get(i)?;
            (
                a.name.clone(),
                "Space mute · h/l volume · r 0 dB",
                a.kind.clone(),
            )
        }
        Row::Item(i) => {
            let item = obs.items.get(i)?;
            (
                format!("{} · {}", item.source, item.scene),
                "Space show/hide · h hide · l show",
                "scene item".to_owned(),
            )
        }
        Row::Setting(_) => return None,
    };
    let chip = |text: String, color: Color| {
        Span::styled(format!(" {text} "), Style::new().fg(color).bg(RAISED))
    };
    Some(vec![
        Line::from(vec![
            Span::styled(format!(" {title}  "), Style::new().fg(TEXT).bold()),
            Span::styled(keys, Style::new().fg(MUTED)),
        ]),
        Line::raw(""),
        Line::from(vec![
            Span::raw(" "),
            chip(tag, FAINT),
            Span::raw(" "),
            chip("now, in OBS".into(), OK),
        ]),
    ])
}

/// The value column: a switch, `‹ choice ›`, a number or a text value. `just` is the
/// progress (0..1) of a switch that was just flipped, for its knob to slide.
fn widget(kind: &Kind, value: &Value, selected: bool, just: Option<f64>) -> Vec<Span<'static>> {
    let arrows = Style::new().fg(if selected { MUTED } else { FAINT });
    match (kind, value) {
        (Kind::Bool, Value::Bool(on)) => {
            let track = match just {
                Some(p) if p < 0.5 => "━●━",
                _ if *on => "━━●",
                _ => "●━━",
            };
            let color = if *on { OK } else { FAINT };
            vec![
                Span::styled(track, Style::new().fg(color)),
                Span::styled(
                    if *on { " on  " } else { " off " },
                    Style::new().fg(if *on { TEXT } else { MUTED }),
                ),
            ]
        }
        (Kind::Choice(_) | Kind::Int { .. } | Kind::Float { .. }, v) => vec![
            Span::styled("‹ ", arrows),
            Span::styled(show(v), Style::new().fg(TEXT).bold()),
            Span::styled(" › ", arrows),
        ],
        (_, v) => {
            let empty = matches!(v, Value::Text(t) if t.is_empty());
            vec![
                Span::styled(show(v), Style::new().fg(if empty { FAINT } else { TEXT })),
                Span::styled(if selected { " ✎ " } else { "   " }, Style::new().fg(MUTED)),
            ]
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ac_core::config::ReplyMode;
    use ratatui::crossterm::event::KeyCode as K;

    #[test]
    fn every_setting_reads_its_default_and_saves_back_valid() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("aftercast.toml");
        std::fs::write(&path, "# mine\n").unwrap();
        let defaults = Config::default();
        for s in all() {
            // Writing the default back must give a valid config with the same value.
            let value = (s.get)(&defaults);
            ac_core::config::set_value(&path, s.key, Some(value.clone()))
                .unwrap_or_else(|e| panic!("{}: {e}", s.key));
            let config = Config::load(&path).unwrap();
            assert_eq!((s.get)(&config), value, "{}", s.key);
            if let Kind::Choice(options) = s.kind {
                for o in options {
                    ac_core::config::set_value(&path, s.key, Some(Value::Text((*o).into())))
                        .unwrap_or_else(|e| panic!("{} = {o}: {e}", s.key));
                }
            }
        }
    }

    #[test]
    fn keys_toggle_step_edit_search_and_reset() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("aftercast.toml");
        std::fs::write(&path, "").unwrap();
        let load = || Config::load(&path).unwrap();
        let mut page = Page::default();

        // Display › Wrap long lines: Space flips it and asks for a reload.
        page.key(K::Char('4'), &load(), &path, &Media::default());
        assert_eq!(
            page.key(K::Char(' '), &load(), &path, &Media::default()),
            Outcome::Reload
        );
        assert!(load().tui.wrap_lines);
        // l on an "on" switch does nothing; h turns it off.
        assert_eq!(
            page.key(K::Char('l'), &load(), &path, &Media::default()),
            Outcome::Stay
        );
        page.key(K::Char('h'), &load(), &path, &Media::default());
        assert!(!load().tui.wrap_lines);

        // Stream › First chapter title (fifth row): typed text.
        page.key(K::Char('8'), &load(), &path, &Media::default());
        for _ in 0..4 {
            page.key(K::Char('j'), &load(), &path, &Media::default());
        }
        page.key(K::Enter, &load(), &path, &Media::default());
        for _ in 0..5 {
            page.key(K::Backspace, &load(), &path, &Media::default());
        }
        for c in "Intro".chars() {
            page.key(K::Char(c), &load(), &path, &Media::default());
        }
        assert_eq!(
            page.key(K::Enter, &load(), &path, &Media::default()),
            Outcome::Reload
        );
        assert_eq!(load().stream.first_chapter_title, "Intro");

        // YouTube › Default latency (fourth row): a number refuses garbage and keeps the file.
        page.key(K::Char('9'), &load(), &path, &Media::default());
        for _ in 0..3 {
            page.key(K::Char('j'), &load(), &path, &Media::default());
        }
        page.key(K::Enter, &load(), &path, &Media::default());
        page.key(K::Char('x'), &load(), &path, &Media::default());
        assert_eq!(
            page.key(K::Enter, &load(), &path, &Media::default()),
            Outcome::Stay
        );
        assert!(page.status.as_ref().is_some_and(|(_, ok)| !ok));
        // ...and steps with l.
        page.key(K::Char('l'), &load(), &path, &Media::default());
        assert_eq!(load().stream.default_latency_s, 5.5);
        // r resets it.
        page.key(K::Char('r'), &load(), &path, &Media::default());
        assert_eq!(load().stream.default_latency_s, 5.0);

        // Search finds settings in any section; choices cycle.
        page.key(K::Char('/'), &load(), &path, &Media::default());
        for c in "replies go".chars() {
            page.key(K::Char(c), &load(), &path, &Media::default());
        }
        page.key(K::Enter, &load(), &path, &Media::default());
        page.key(K::Char(' '), &load(), &path, &Media::default());
        assert_eq!(load().bot.default_reply, ReplyMode::Chat);
        // Esc clears the search, a second Esc closes the page.
        assert_eq!(
            page.key(K::Esc, &load(), &path, &Media::default()),
            Outcome::Stay
        );
        assert_eq!(
            page.key(K::Esc, &load(), &path, &Media::default()),
            Outcome::Close
        );
    }
}
