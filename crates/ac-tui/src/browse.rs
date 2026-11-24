//! `aftercast browse`: a search box over a list of hits and a preview of the passages around
//! the selected one. The searching itself is the caller's (a [`Backend`]).
//!
//! Keys: type to edit the search (`series:rdd kind:chat since:2w` work inside it), Enter
//! searches, Tab changes what it searches by, Up Down (Ctrl-N Ctrl-P) pick a hit, PageUp
//! PageDown jump ten, Enter on an unchanged search opens the hit in the pager, Esc quits.

use std::io;
use std::time::Duration;

use ratatui::DefaultTerminal;
use ratatui::crossterm::event::{self, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Paragraph, Wrap};

use crate::pager;

/// One line of the hit list.
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    /// `spoken`, `chat`, `session`...
    pub kind: String,
    pub session: String,
    /// Where in the session (`0:12:30`), or the date for a session.
    pub when: String,
    pub who: String,
    pub text: String,
    /// `words`, `meaning`, `words+meaning`, or empty.
    pub how: String,
}

#[derive(Debug, Default)]
pub struct Outcome {
    pub rows: Vec<Row>,
    pub notes: Vec<String>,
}

/// What the browser searches with.
pub trait Backend {
    /// The ways to search (the Tab key cycles through them).
    fn modes(&self) -> Vec<String>;
    /// Hits for `query` in mode number `mode`.
    fn search(&mut self, query: &str, mode: usize) -> Result<Outcome, String>;
    /// The text around hit number `index` of the last search (`around`: passages each side).
    fn open(&mut self, index: usize, around: usize) -> Result<String, String>;
}

/// Runs the browser until Esc. `initial` is searched at once when not empty.
pub fn browse(backend: &mut dyn Backend, initial: &str) -> io::Result<()> {
    let mut terminal = ratatui::init();
    let result = run(&mut terminal, backend, initial);
    ratatui::restore();
    result
}

fn run(terminal: &mut DefaultTerminal, backend: &mut dyn Backend, initial: &str) -> io::Result<()> {
    let mut b = Browser::new(backend.modes(), initial);
    b.searching = true; // an empty search lists the newest sessions
    loop {
        if b.searching {
            terminal.draw(|f| b.draw(f))?;
            b.search(backend);
        }
        if b.preview_for != Some(b.selected) && !b.rows.is_empty() {
            b.preview = backend.open(b.selected, 2).unwrap_or_else(|e| e);
            b.preview_for = Some(b.selected);
        }
        terminal.draw(|f| b.draw(f))?;
        if !event::poll(Duration::from_millis(250))? {
            continue;
        }
        let Event::Key(k) = event::read()? else {
            continue;
        };
        if k.kind == KeyEventKind::Release {
            continue;
        }
        match b.key(k) {
            Act::Quit => return Ok(()),
            Act::Open => {
                if let Ok(text) = backend.open(b.selected, 40) {
                    pager::show(terminal, "around the hit", &text)?;
                }
            }
            Act::None => {}
        }
    }
}

enum Act {
    None,
    Quit,
    Open,
}

struct Browser {
    modes: Vec<String>,
    mode: usize,
    input: String,
    /// The text of the search the rows come from.
    searched: Option<(String, usize)>,
    rows: Vec<Row>,
    notes: Vec<String>,
    selected: usize,
    preview: String,
    preview_for: Option<usize>,
    searching: bool,
    status: String,
}

impl Browser {
    fn new(modes: Vec<String>, initial: &str) -> Self {
        Self {
            modes,
            mode: 0,
            input: initial.to_owned(),
            searched: None,
            rows: Vec::new(),
            notes: Vec::new(),
            selected: 0,
            preview: String::new(),
            preview_for: None,
            searching: false,
            status: String::new(),
        }
    }

    fn search(&mut self, backend: &mut dyn Backend) {
        self.searching = false;
        match backend.search(&self.input, self.mode) {
            Ok(o) => {
                self.status = format!("{} hits", o.rows.len());
                self.rows = o.rows;
                self.notes = o.notes;
            }
            Err(e) => {
                self.rows.clear();
                self.notes = vec![e];
                self.status = "search failed".into();
            }
        }
        self.searched = Some((self.input.clone(), self.mode));
        self.selected = 0;
        self.preview_for = None;
        self.preview.clear();
    }

    fn key(&mut self, k: KeyEvent) -> Act {
        let ctrl = k.modifiers.contains(KeyModifiers::CONTROL);
        match k.code {
            KeyCode::Esc => return Act::Quit,
            KeyCode::Char('c') if ctrl => return Act::Quit,
            KeyCode::Tab => {
                self.mode = (self.mode + 1) % self.modes.len().max(1);
                self.searching = true;
            }
            KeyCode::Down | KeyCode::Char('n') if ctrl || k.code == KeyCode::Down => {
                self.selected = (self.selected + 1).min(self.rows.len().saturating_sub(1));
            }
            KeyCode::Up | KeyCode::Char('p') if ctrl || k.code == KeyCode::Up => {
                self.selected = self.selected.saturating_sub(1);
            }
            KeyCode::PageDown => {
                self.selected = (self.selected + 10).min(self.rows.len().saturating_sub(1));
            }
            KeyCode::PageUp => self.selected = self.selected.saturating_sub(10),
            KeyCode::Enter => {
                if self.searched.as_ref() == Some(&(self.input.clone(), self.mode))
                    && !self.rows.is_empty()
                {
                    return Act::Open;
                }
                self.searching = true;
            }
            KeyCode::Backspace => {
                self.input.pop();
            }
            KeyCode::Char('u') if ctrl => self.input.clear(),
            KeyCode::Char(c) if !ctrl => self.input.push(c),
            _ => {}
        }
        Act::None
    }

    fn draw(&self, frame: &mut ratatui::Frame) {
        let [top, body, bottom] = Layout::vertical([
            Constraint::Length(3),
            Constraint::Min(3),
            Constraint::Length(1),
        ])
        .areas(frame.area());
        let mode = self.modes.get(self.mode).map_or("", String::as_str);
        let cursor = if self.searching { "  searching..." } else { "" };
        frame.render_widget(
            Paragraph::new(Line::from(vec![
                Span::raw(self.input.clone()),
                Span::styled("_", Style::new().add_modifier(Modifier::SLOW_BLINK)),
                Span::styled(cursor, Style::new().add_modifier(Modifier::DIM)),
            ]))
            .block(
                Block::default()
                    .borders(Borders::ALL)
                    .title(format!(" search by {mode} (Tab) ")),
            ),
            top,
        );
        let [list, preview] = if body.width >= 110 {
            Layout::horizontal([Constraint::Percentage(55), Constraint::Percentage(45)]).areas(body)
        } else {
            Layout::vertical([Constraint::Percentage(60), Constraint::Percentage(40)]).areas(body)
        };
        self.draw_list(frame, list);
        frame.render_widget(
            Paragraph::new(self.preview.clone())
                .wrap(Wrap { trim: false })
                .block(
                    Block::default()
                        .borders(Borders::ALL)
                        .title(" around the hit (Enter) "),
                ),
            preview,
        );
        let note = self
            .notes
            .first()
            .map_or(String::new(), |n| format!("  {n}"));
        frame.render_widget(
            Paragraph::new(format!(
                "{}{note}  | Enter search/open  Tab mode  Esc quit  filters: series: kind: since: until:",
                self.status
            ))
            .style(Style::new().add_modifier(Modifier::REVERSED)),
            bottom,
        );
    }

    fn draw_list(&self, frame: &mut ratatui::Frame, area: Rect) {
        let inner = area.height.saturating_sub(2) as usize;
        let first = self.selected.saturating_sub(inner.saturating_sub(1));
        let width = area.width.saturating_sub(2) as usize;
        let lines: Vec<Line> = self
            .rows
            .iter()
            .enumerate()
            .skip(first)
            .take(inner)
            .map(|(i, r)| {
                let who = if r.who.is_empty() {
                    String::new()
                } else {
                    format!(" {}", r.who)
                };
                let head = format!("{:<8} {} {}{who}  ", r.kind, short(&r.session), r.when);
                let room = width.saturating_sub(head.chars().count());
                let text: String = r.text.split_whitespace().collect::<Vec<_>>().join(" ");
                let text: String = text.chars().take(room).collect();
                let style = if i == self.selected {
                    Style::new().add_modifier(Modifier::REVERSED)
                } else {
                    Style::new()
                };
                Line::styled(format!("{head}{text}"), style)
            })
            .collect();
        frame.render_widget(
            Paragraph::new(lines).block(
                Block::default()
                    .borders(Borders::ALL)
                    .title(format!(" {} ", self.rows.len())),
            ),
            area,
        );
    }
}

/// `2026-11-19_ep042` as `11-19_ep042`.
fn short(session: &str) -> String {
    session.get(5..).unwrap_or(session).to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Fake;
    impl Backend for Fake {
        fn modes(&self) -> Vec<String> {
            vec!["all".into(), "words".into()]
        }
        fn search(&mut self, query: &str, _mode: usize) -> Result<Outcome, String> {
            Ok(Outcome {
                rows: (0..3)
                    .map(|i| Row {
                        kind: "chat".into(),
                        session: "2026-11-19_ep001".into(),
                        when: format!("0:0{i}:00"),
                        who: String::new(),
                        text: format!("{query} {i}"),
                        how: String::new(),
                    })
                    .collect(),
                notes: vec![],
            })
        }
        fn open(&mut self, index: usize, _: usize) -> Result<String, String> {
            Ok(format!("hit {index}"))
        }
    }

    fn press(b: &mut Browser, c: KeyCode) -> Act {
        b.key(KeyEvent::new(c, KeyModifiers::NONE))
    }

    #[test]
    fn typing_searching_picking_and_opening() {
        let mut b = Browser::new(Fake.modes(), "");
        for c in "hi".chars() {
            press(&mut b, KeyCode::Char(c));
        }
        assert_eq!(b.input, "hi");
        assert!(matches!(press(&mut b, KeyCode::Enter), Act::None));
        assert!(b.searching);
        b.search(&mut Fake);
        assert_eq!(b.rows.len(), 3);
        press(&mut b, KeyCode::Down);
        press(&mut b, KeyCode::Down);
        press(&mut b, KeyCode::Down);
        assert_eq!(b.selected, 2, "stops at the last hit");
        assert!(matches!(press(&mut b, KeyCode::Enter), Act::Open));
        press(&mut b, KeyCode::Tab);
        assert_eq!(
            (b.mode, b.searching),
            (1, true),
            "a new mode searches again"
        );
        press(&mut b, KeyCode::Char('x'));
        assert!(
            matches!(press(&mut b, KeyCode::Enter), Act::None),
            "a changed search searches"
        );
        assert!(matches!(press(&mut b, KeyCode::Esc), Act::Quit));
    }
}
