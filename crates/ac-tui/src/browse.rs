//! `aftercast browse`: the library in one screen. Three tabs:
//!
//! - **Search** (F1): a search box over a list of hits and a preview of the passages around
//!   the selected one. Filters like `series:rdd kind:chat since:2w` work inside it.
//! - **Sessions** (F2): every session with its status, length and how far the after-stream
//!   steps got; read its description, transcript or digest, run the steps, delete it.
//! - **Series** (F3): the series with their episodes; switch, make or prune one.
//!
//! The data and the doing are the caller's (a [`Backend`]).

use std::io::{self, BufRead, Write};
use std::time::Duration;

use ratatui::DefaultTerminal;
use ratatui::crossterm::event::{self, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Clear, Paragraph, Wrap};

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

/// One session in the Sessions tab.
#[derive(Debug, Clone, PartialEq)]
pub struct SessionRow {
    pub name: String,
    pub date: String,
    pub series: String,
    pub status: String,
    pub length: String,
    /// How far the after-stream steps got: `post clips render`.
    pub steps: String,
    pub title: String,
    pub rehearse: bool,
    /// The session folder.
    pub path: String,
}

/// One series in the Series tab.
#[derive(Debug, Clone, PartialEq)]
pub struct SeriesRow {
    pub slug: String,
    pub name: String,
    pub episodes: usize,
    pub length: String,
    pub next: u32,
    pub current: bool,
}

/// Something that changes things; the backend does it after the user confirmed.
#[derive(Debug, Clone, PartialEq)]
pub enum Action {
    DeleteSession(String),
    UseSeries(String),
    NewSeries(String),
    PruneSeries { slug: String, drop: bool },
}

/// What the browser shows and does.
pub trait Backend {
    /// The ways to search (the Tab key cycles through them).
    fn modes(&self) -> Vec<String>;
    /// Hits for `query` in mode number `mode`.
    fn search(&mut self, query: &str, mode: usize) -> Result<Outcome, String>;
    /// The text around hit number `index` of the last search (`around`: passages each side).
    fn open(&mut self, index: usize, around: usize) -> Result<String, String>;
    /// Sessions, newest first; `series` limits them to one slug.
    fn sessions(&mut self, series: Option<&str>, rehearse: bool) -> Vec<SessionRow>;
    /// Everything about one session, as text for the side pane.
    fn session_detail(&mut self, name: &str) -> String;
    /// A page of a session to read: `description`, `transcript` or `digest`.
    fn session_page(&mut self, name: &str, what: &str) -> Result<String, String>;
    fn series(&mut self) -> Vec<SeriesRow>;
    /// The warning to show before `action`: what it will do, in plain words.
    fn warn(&mut self, action: &Action) -> String;
    /// Does `action`; the reply is shown at the bottom.
    fn act(&mut self, action: &Action) -> Result<String, String>;
    /// The arguments of an `aftercast` run of `args` (home and config included), for the
    /// steps that run in the terminal: `post`, `render`, `library embed`.
    fn cli(&self, args: &[String]) -> Vec<String>;
}

/// Runs the browser until Esc. `initial` is searched at once.
pub fn browse(backend: &mut dyn Backend, initial: &str) -> io::Result<()> {
    let mut terminal = ratatui::init();
    let result = run(&mut terminal, backend, initial);
    ratatui::restore();
    result
}

fn run(terminal: &mut DefaultTerminal, backend: &mut dyn Backend, initial: &str) -> io::Result<()> {
    let mut b = Browser::new(backend.modes(), initial);
    b.searching = true; // an empty search lists the newest sessions
    b.refresh(backend);
    loop {
        if b.searching {
            terminal.draw(|f| b.draw(f))?;
            b.search(backend);
        }
        b.update_preview(backend);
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
            Act::None => {}
            Act::Quit => return Ok(()),
            Act::Page(title, what) => {
                let text = match &what {
                    Page::Hit => backend.open(b.selected, 40),
                    Page::Session(name, what) => backend.session_page(name, what),
                };
                match text {
                    Ok(text) => pager::show(terminal, &title, &text)?,
                    Err(e) => b.status = e,
                }
            }
            Act::Warn(action) => {
                let text = backend.warn(&action);
                b.modal = Some(Modal::Confirm {
                    need: match &action {
                        Action::PruneSeries { slug, .. } => Some(slug.clone()),
                        _ => None,
                    },
                    typed: String::new(),
                    text,
                    action,
                });
            }
            Act::Do(action) => {
                b.status = match backend.act(&action) {
                    Ok(m) | Err(m) => m,
                };
                b.refresh(backend);
            }
            Act::External(args) => {
                ratatui::restore();
                run_external(&backend.cli(&args));
                *terminal = ratatui::init();
                b.refresh(backend);
            }
            Act::OpenFolder(path) => open_folder(&path),
            Act::Refresh => b.refresh(backend),
        }
    }
}

/// Runs `aftercast <args>` in the plain terminal and waits for Enter.
fn run_external(args: &[String]) {
    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    println!("\n$ aftercast {}\n", args.join(" "));
    let _ = std::process::Command::new(exe).args(args).status();
    print!("\npress Enter to go back ");
    let _ = io::stdout().flush();
    let mut line = String::new();
    let _ = io::stdin().lock().read_line(&mut line);
}

fn open_folder(path: &str) {
    let tool = if cfg!(windows) {
        "explorer"
    } else if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    };
    let _ = std::process::Command::new(tool).arg(path).spawn();
}

enum Page {
    Hit,
    Session(String, &'static str),
}

enum Act {
    None,
    Quit,
    Page(String, Page),
    Warn(Action),
    Do(Action),
    External(Vec<String>),
    OpenFolder(String),
    /// A filter changed: load the lists again.
    Refresh,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tab {
    Search,
    Sessions,
    Series,
}

enum Modal {
    /// Asks before `action`; `need` is a word to type, else `y` does it.
    Confirm {
        text: String,
        action: Action,
        need: Option<String>,
        typed: String,
    },
    /// Asks for a name.
    Name { label: &'static str, input: String },
}

struct Browser {
    tab: Tab,
    modes: Vec<String>,
    mode: usize,
    input: String,
    /// The text of the search the rows come from.
    searched: Option<(String, usize)>,
    rows: Vec<Row>,
    notes: Vec<String>,
    selected: usize,
    preview: String,
    preview_for: Option<(Tab, usize)>,
    searching: bool,
    status: String,
    sessions: Vec<SessionRow>,
    session_sel: usize,
    /// Sessions of this series only (`s` cycles).
    series_filter: Option<String>,
    show_rehearse: bool,
    series: Vec<SeriesRow>,
    series_sel: usize,
    modal: Option<Modal>,
}

impl Browser {
    fn new(modes: Vec<String>, initial: &str) -> Self {
        Self {
            tab: Tab::Search,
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
            sessions: Vec::new(),
            session_sel: 0,
            series_filter: None,
            show_rehearse: false,
            series: Vec::new(),
            series_sel: 0,
            modal: None,
        }
    }

    /// Reloads the lists of the Sessions and Series tabs.
    fn refresh(&mut self, backend: &mut dyn Backend) {
        self.sessions = backend.sessions(self.series_filter.as_deref(), self.show_rehearse);
        self.series = backend.series();
        self.session_sel = self.session_sel.min(self.sessions.len().saturating_sub(1));
        self.series_sel = self.series_sel.min(self.series.len().saturating_sub(1));
        self.preview_for = None;
        if self
            .series_filter
            .as_ref()
            .is_some_and(|f| !self.series.iter().any(|s| s.slug == *f))
        {
            self.series_filter = None;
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

    fn update_preview(&mut self, backend: &mut dyn Backend) {
        let at = match self.tab {
            Tab::Search => self.selected,
            Tab::Sessions => self.session_sel,
            Tab::Series => return,
        };
        if self.preview_for == Some((self.tab, at)) {
            return;
        }
        self.preview_for = Some((self.tab, at));
        self.preview = match self.tab {
            Tab::Search if self.rows.is_empty() => String::new(),
            Tab::Search => backend.open(at, 2).unwrap_or_else(|e| e),
            Tab::Sessions => self
                .sessions
                .get(at)
                .map_or(String::new(), |s| backend.session_detail(&s.name)),
            Tab::Series => String::new(),
        };
    }

    fn len(&self) -> usize {
        match self.tab {
            Tab::Search => self.rows.len(),
            Tab::Sessions => self.sessions.len(),
            Tab::Series => self.series.len(),
        }
    }

    fn sel(&mut self) -> &mut usize {
        match self.tab {
            Tab::Search => &mut self.selected,
            Tab::Sessions => &mut self.session_sel,
            Tab::Series => &mut self.series_sel,
        }
    }

    fn go(&mut self, by: isize) {
        let last = self.len().saturating_sub(1);
        let sel = self.sel();
        *sel = sel.saturating_add_signed(by).min(last);
    }

    fn key(&mut self, k: KeyEvent) -> Act {
        if self.modal.is_some() {
            return self.modal_key(k);
        }
        let ctrl = k.modifiers.contains(KeyModifiers::CONTROL);
        // Tabs and moving work the same everywhere.
        match k.code {
            KeyCode::F(1) => return self.tab_to(Tab::Search),
            KeyCode::F(2) => return self.tab_to(Tab::Sessions),
            KeyCode::F(3) => return self.tab_to(Tab::Series),
            KeyCode::Esc => return Act::Quit,
            KeyCode::Char('c') if ctrl => return Act::Quit,
            KeyCode::Down => return self.moved(1),
            KeyCode::Up => return self.moved(-1),
            KeyCode::PageDown => return self.moved(10),
            KeyCode::PageUp => return self.moved(-10),
            KeyCode::Char('n') if ctrl => return self.moved(1),
            KeyCode::Char('p') if ctrl => return self.moved(-1),
            _ => {}
        }
        self.status.clear();
        match self.tab {
            Tab::Search => self.search_key(k),
            Tab::Sessions => self.sessions_key(k),
            Tab::Series => self.series_key(k),
        }
    }

    fn moved(&mut self, by: isize) -> Act {
        self.go(by);
        Act::None
    }

    fn tab_to(&mut self, tab: Tab) -> Act {
        self.tab = tab;
        self.preview_for = None;
        Act::None
    }

    fn search_key(&mut self, k: KeyEvent) -> Act {
        let ctrl = k.modifiers.contains(KeyModifiers::CONTROL);
        match k.code {
            KeyCode::Tab => {
                self.mode = (self.mode + 1) % self.modes.len().max(1);
                self.searching = true;
            }
            KeyCode::Enter => {
                if self.searched.as_ref() == Some(&(self.input.clone(), self.mode))
                    && !self.rows.is_empty()
                {
                    return Act::Page("around the hit".into(), Page::Hit);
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

    fn sessions_key(&mut self, k: KeyEvent) -> Act {
        let Some(s) = self.sessions.get(self.session_sel).cloned() else {
            // Nothing selected: only the filters.
            return self.session_filters(k);
        };
        let page = |what: &'static str| {
            Act::Page(
                format!("{}: {what}", s.name),
                Page::Session(s.name.clone(), what),
            )
        };
        match k.code {
            KeyCode::Enter | KeyCode::Char('v') => page("description"),
            KeyCode::Char('t') => page("transcript"),
            KeyCode::Char('i') => page("digest"),
            KeyCode::Char('p') => Act::External(vec!["post".into(), s.name]),
            KeyCode::Char('R') => Act::External(vec!["render".into(), s.name]),
            KeyCode::Char('e') => Act::External(vec![
                "library".into(),
                "embed".into(),
                "--session".into(),
                s.name,
            ]),
            KeyCode::Char('x') => Act::OpenFolder(s.path),
            KeyCode::Char('d') => Act::Warn(Action::DeleteSession(s.name)),
            _ => self.session_filters(k),
        }
    }

    fn session_filters(&mut self, k: KeyEvent) -> Act {
        match k.code {
            KeyCode::Char('s') => {
                // Every series in turn, then all.
                let slugs: Vec<&str> = self.series.iter().map(|s| s.slug.as_str()).collect();
                self.series_filter = match &self.series_filter {
                    None => slugs.first().map(|s| (*s).to_owned()),
                    Some(cur) => slugs
                        .iter()
                        .position(|s| s == cur)
                        .and_then(|i| slugs.get(i + 1))
                        .map(|s| (*s).to_owned()),
                };
                self.session_sel = 0;
                return Act::Refresh;
            }
            KeyCode::Char('r') => {
                self.show_rehearse = !self.show_rehearse;
                self.session_sel = 0;
                return Act::Refresh;
            }
            KeyCode::Left => return self.tab_to(Tab::Search),
            KeyCode::Right => return self.tab_to(Tab::Series),
            _ => {}
        }
        Act::None
    }

    fn series_key(&mut self, k: KeyEvent) -> Act {
        let cur = self.series.get(self.series_sel).cloned();
        match (k.code, cur) {
            (KeyCode::Enter | KeyCode::Char('u'), Some(s)) => Act::Do(Action::UseSeries(s.slug)),
            (KeyCode::Char('n'), _) => {
                self.modal = Some(Modal::Name {
                    label: "name of the new series",
                    input: String::new(),
                });
                Act::None
            }
            (KeyCode::Char('P'), Some(s)) => Act::Warn(Action::PruneSeries {
                slug: s.slug,
                drop: false,
            }),
            (KeyCode::Char('X'), Some(s)) => Act::Warn(Action::PruneSeries {
                slug: s.slug,
                drop: true,
            }),
            (KeyCode::Left, _) => self.tab_to(Tab::Sessions),
            (KeyCode::Right, _) => self.tab_to(Tab::Search),
            _ => Act::None,
        }
    }

    fn modal_key(&mut self, k: KeyEvent) -> Act {
        let Some(modal) = &mut self.modal else {
            return Act::None;
        };
        match modal {
            Modal::Confirm {
                action,
                need,
                typed,
                ..
            } => match k.code {
                KeyCode::Esc | KeyCode::Char('n') if need.is_none() => self.modal = None,
                KeyCode::Esc => self.modal = None,
                KeyCode::Char('y') if need.is_none() => {
                    let a = action.clone();
                    self.modal = None;
                    return Act::Do(a);
                }
                KeyCode::Enter if need.as_deref() == Some(typed.as_str()) => {
                    let a = action.clone();
                    self.modal = None;
                    return Act::Do(a);
                }
                KeyCode::Backspace if need.is_some() => {
                    typed.pop();
                }
                KeyCode::Char(c) if need.is_some() => typed.push(c),
                _ if need.is_none() => self.modal = None,
                _ => {}
            },
            Modal::Name { input, .. } => match k.code {
                KeyCode::Esc => self.modal = None,
                KeyCode::Enter if !input.trim().is_empty() => {
                    let name = input.trim().to_owned();
                    self.modal = None;
                    return Act::Do(Action::NewSeries(name));
                }
                KeyCode::Backspace => {
                    input.pop();
                }
                KeyCode::Char(c) => input.push(c),
                _ => {}
            },
        }
        Act::None
    }

    fn draw(&self, frame: &mut ratatui::Frame) {
        let [tabs, body, bottom] = Layout::vertical([
            Constraint::Length(1),
            Constraint::Min(3),
            Constraint::Length(1),
        ])
        .areas(frame.area());
        let tab = |label: &str, key: &str, on: bool| {
            let style = if on {
                Style::new().add_modifier(Modifier::REVERSED | Modifier::BOLD)
            } else {
                Style::new()
            };
            Span::styled(format!(" {key} {label} "), style)
        };
        frame.render_widget(
            Paragraph::new(Line::from(vec![
                tab("Search", "F1", self.tab == Tab::Search),
                tab("Sessions", "F2", self.tab == Tab::Sessions),
                tab("Series", "F3", self.tab == Tab::Series),
            ])),
            tabs,
        );
        let hint = match self.tab {
            Tab::Search => {
                "Enter search/open  Tab mode  Esc quit  filters: series: kind: since: until:"
            }
            Tab::Sessions => {
                "Enter description  t transcript  i digest  p post  R render  e embed  d delete  x folder  s series  r rehearse"
            }
            Tab::Series => "Enter use  n new  P prune episodes  X prune and forget  Esc quit",
        };
        match self.tab {
            Tab::Search => self.draw_search(frame, body),
            Tab::Sessions => self.draw_sessions(frame, body),
            Tab::Series => self.draw_series(frame, body),
        }
        let note = self.notes.first().filter(|_| self.tab == Tab::Search);
        let say = if self.status.is_empty() {
            note.cloned().unwrap_or_default()
        } else {
            self.status.clone()
        };
        frame.render_widget(
            Paragraph::new(format!("{say}  | {hint}"))
                .style(Style::new().add_modifier(Modifier::REVERSED)),
            bottom,
        );
        if let Some(m) = &self.modal {
            self.draw_modal(frame, m);
        }
    }

    fn split(body: Rect) -> [Rect; 2] {
        if body.width >= 110 {
            Layout::horizontal([Constraint::Percentage(55), Constraint::Percentage(45)]).areas(body)
        } else {
            Layout::vertical([Constraint::Percentage(60), Constraint::Percentage(40)]).areas(body)
        }
    }

    fn draw_search(&self, frame: &mut ratatui::Frame, body: Rect) {
        let [input, rest] =
            Layout::vertical([Constraint::Length(3), Constraint::Min(1)]).areas(body);
        let mode = self.modes.get(self.mode).map_or("", String::as_str);
        let working = if self.searching { "  searching..." } else { "" };
        frame.render_widget(
            Paragraph::new(Line::from(vec![
                Span::raw(self.input.clone()),
                Span::styled("_", Style::new().add_modifier(Modifier::SLOW_BLINK)),
                Span::styled(working, Style::new().add_modifier(Modifier::DIM)),
            ]))
            .block(
                Block::default()
                    .borders(Borders::ALL)
                    .title(format!(" search by {mode} (Tab) ")),
            ),
            input,
        );
        let [list, preview] = Self::split(rest);
        let lines: Vec<String> = self
            .rows
            .iter()
            .map(|r| {
                let who = if r.who.is_empty() {
                    String::new()
                } else {
                    format!(" {}", r.who)
                };
                format!(
                    "{:<8} {} {}{who}  {}",
                    r.kind,
                    short(&r.session),
                    r.when,
                    flat(&r.text)
                )
            })
            .collect();
        draw_list(
            frame,
            list,
            &lines,
            self.selected,
            &format!(" {} ", self.rows.len()),
        );
        draw_text(frame, preview, " around the hit (Enter) ", &self.preview);
    }

    fn draw_sessions(&self, frame: &mut ratatui::Frame, body: Rect) {
        let [list, detail] = Self::split(body);
        let lines: Vec<String> = self
            .sessions
            .iter()
            .map(|s| {
                format!(
                    "{} {:<14} {:<9} {:>8}  {:<18} {}",
                    short(&s.name),
                    s.series,
                    s.status,
                    s.length,
                    s.steps,
                    s.title
                )
            })
            .collect();
        let title = format!(
            " {} sessions{}{} ",
            self.sessions.len(),
            self.series_filter
                .as_ref()
                .map_or(String::new(), |f| format!(", series {f}")),
            if self.show_rehearse {
                ", with rehearse"
            } else {
                ""
            }
        );
        draw_list(frame, list, &lines, self.session_sel, &title);
        draw_text(frame, detail, " session ", &self.preview);
    }

    fn draw_series(&self, frame: &mut ratatui::Frame, body: Rect) {
        let lines: Vec<String> = self
            .series
            .iter()
            .map(|s| {
                format!(
                    "{} {:<18} {:>3} episodes  next #{:<3} {:>9}  {}",
                    if s.current { "*" } else { " " },
                    s.slug,
                    s.episodes,
                    s.next,
                    s.length,
                    s.name
                )
            })
            .collect();
        draw_list(
            frame,
            body,
            &lines,
            self.series_sel,
            " series (* is used for the next stream) ",
        );
    }

    fn draw_modal(&self, frame: &mut ratatui::Frame, m: &Modal) {
        let area = frame.area();
        let w = area.width.saturating_sub(8).min(90);
        let (title, text) = match m {
            Modal::Confirm {
                text, need, typed, ..
            } => (
                " Are you sure? ",
                match need {
                    Some(word) => format!(
                        "{text}\n\nType {word} and press Enter to do it (Esc cancels):\n> {typed}_"
                    ),
                    None => format!("{text}\n\ny to do it, any other key cancels."),
                },
            ),
            Modal::Name { label, input } => (
                " New ",
                format!("{label}:\n> {input}_\n\nEnter makes it, Esc cancels."),
            ),
        };
        let h = (text.lines().count() as u16 + 2 + (text.len() as u16 / w.max(1)))
            .min(area.height.saturating_sub(2));
        let rect = Rect {
            x: area.x + (area.width.saturating_sub(w)) / 2,
            y: area.y + (area.height.saturating_sub(h)) / 2,
            width: w,
            height: h,
        };
        frame.render_widget(Clear, rect);
        frame.render_widget(
            Paragraph::new(text).wrap(Wrap { trim: false }).block(
                Block::default()
                    .borders(Borders::ALL)
                    .border_style(Style::new().fg(Color::Red))
                    .title(title),
            ),
            rect,
        );
    }
}

fn draw_list(
    frame: &mut ratatui::Frame,
    area: Rect,
    lines: &[String],
    selected: usize,
    title: &str,
) {
    let inner = area.height.saturating_sub(2) as usize;
    let first = selected.saturating_sub(inner.saturating_sub(1));
    let width = area.width.saturating_sub(2) as usize;
    let shown: Vec<Line> = lines
        .iter()
        .enumerate()
        .skip(first)
        .take(inner)
        .map(|(i, l)| {
            let text: String = l.chars().take(width).collect();
            if i == selected {
                Line::styled(text, Style::new().add_modifier(Modifier::REVERSED))
            } else {
                Line::raw(text)
            }
        })
        .collect();
    frame.render_widget(
        Paragraph::new(shown).block(
            Block::default()
                .borders(Borders::ALL)
                .title(title.to_owned()),
        ),
        area,
    );
}

fn draw_text(frame: &mut ratatui::Frame, area: Rect, title: &str, text: &str) {
    frame.render_widget(
        Paragraph::new(text.to_owned())
            .wrap(Wrap { trim: false })
            .block(
                Block::default()
                    .borders(Borders::ALL)
                    .title(title.to_owned()),
            ),
        area,
    );
}

fn flat(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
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
        fn sessions(&mut self, series: Option<&str>, _: bool) -> Vec<SessionRow> {
            (1..=2)
                .map(|i| SessionRow {
                    name: format!("2026-11-19_ep00{i}"),
                    date: "2026-11-19".into(),
                    series: series.unwrap_or("idd").into(),
                    status: "posted".into(),
                    length: "1:00:00".into(),
                    steps: "post".into(),
                    title: "t".into(),
                    rehearse: false,
                    path: "p".into(),
                })
                .collect()
        }
        fn session_detail(&mut self, name: &str) -> String {
            format!("detail {name}")
        }
        fn session_page(&mut self, name: &str, what: &str) -> Result<String, String> {
            Ok(format!("{what} of {name}"))
        }
        fn series(&mut self) -> Vec<SeriesRow> {
            vec![SeriesRow {
                slug: "idd".into(),
                name: "IDD".into(),
                episodes: 2,
                length: "2:00:00".into(),
                next: 3,
                current: true,
            }]
        }
        fn warn(&mut self, _: &Action) -> String {
            "this deletes".into()
        }
        fn act(&mut self, _: &Action) -> Result<String, String> {
            Ok("done".into())
        }
        fn cli(&self, args: &[String]) -> Vec<String> {
            args.to_vec()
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
        for _ in 0..3 {
            press(&mut b, KeyCode::Down);
        }
        assert_eq!(b.selected, 2, "stops at the last hit");
        assert!(matches!(
            press(&mut b, KeyCode::Enter),
            Act::Page(_, Page::Hit)
        ));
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

    #[test]
    fn sessions_tab_reads_runs_and_deletes_after_asking() {
        let mut b = Browser::new(Fake.modes(), "");
        b.refresh(&mut Fake);
        press(&mut b, KeyCode::F(2));
        assert_eq!(b.tab, Tab::Sessions);
        b.update_preview(&mut Fake);
        assert_eq!(b.preview, "detail 2026-11-19_ep001");
        press(&mut b, KeyCode::Down);
        match press(&mut b, KeyCode::Char('p')) {
            Act::External(a) => assert_eq!(a, ["post", "2026-11-19_ep002"]),
            _ => panic!("p runs post"),
        }
        assert!(matches!(
            press(&mut b, KeyCode::Char('t')),
            Act::Page(_, Page::Session(_, "transcript"))
        ));

        // d asks first; only y does it.
        let Act::Warn(a) = press(&mut b, KeyCode::Char('d')) else {
            panic!("d warns")
        };
        assert_eq!(a, Action::DeleteSession("2026-11-19_ep002".into()));
        b.modal = Some(Modal::Confirm {
            text: String::new(),
            action: a,
            need: None,
            typed: String::new(),
        });
        assert!(matches!(press(&mut b, KeyCode::Char('x')), Act::None));
        assert!(b.modal.is_none(), "any other key cancels");
        b.modal = Some(Modal::Confirm {
            text: String::new(),
            action: Action::DeleteSession("2026-11-19_ep002".into()),
            need: None,
            typed: String::new(),
        });
        assert!(matches!(
            press(&mut b, KeyCode::Char('y')),
            Act::Do(Action::DeleteSession(_))
        ));
        assert!(b.modal.is_none());
    }

    #[test]
    fn pruning_a_series_needs_its_name_typed() {
        let mut b = Browser::new(Fake.modes(), "");
        b.refresh(&mut Fake);
        press(&mut b, KeyCode::F(3));
        let Act::Warn(a) = press(&mut b, KeyCode::Char('P')) else {
            panic!("P warns")
        };
        b.modal = Some(Modal::Confirm {
            text: String::new(),
            action: a,
            need: Some("idd".into()),
            typed: String::new(),
        });
        for c in "id".chars() {
            press(&mut b, KeyCode::Char(c));
        }
        assert!(
            matches!(press(&mut b, KeyCode::Enter), Act::None),
            "not yet"
        );
        press(&mut b, KeyCode::Char('d'));
        assert!(matches!(
            press(&mut b, KeyCode::Enter),
            Act::Do(Action::PruneSeries { drop: false, .. })
        ));
    }
}
