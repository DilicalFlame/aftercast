//! `aftercast browse`: the library in one screen. Three tabs:
//!
//! - **Search** (F1): a search box over a list of hits and a preview of the passages around
//!   the selected one. Filters like `series:rdd kind:chat since:2w` work inside it.
//! - **Sessions** (F2): every session with its status, length and how far the after-stream
//!   steps got; read its description, transcript or digest, run the steps, delete it.
//! - **Series** (F3): the series with their episodes; switch, make or prune one.
//!
//! The data and the doing are the caller's (a [`Backend`]).

use std::cell::RefCell;
use std::io::{self, BufRead, Write};
use std::time::{Duration, Instant};

use ratatui::DefaultTerminal;
use ratatui::crossterm::event::{
    self, DisableMouseCapture, EnableMouseCapture, Event, KeyCode, KeyEvent, KeyEventKind,
    KeyModifiers, MouseButton, MouseEvent, MouseEventKind,
};
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Clear, Padding, Paragraph, Wrap};

use crate::pager;
use crate::theme::{
    ACCENT, ACCENT_DIM, BORDER, FAINT, INFO, MUTED, OK, RAISED, SELECTED, TEXT, UserColors, WARN,
    hint, mix, pulse,
};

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
    let _ = ratatui::crossterm::execute!(io::stdout(), EnableMouseCapture);
    let result = run(&mut terminal, backend, initial);
    let _ = ratatui::crossterm::execute!(io::stdout(), DisableMouseCapture);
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
        if !event::poll(Duration::from_millis(100))? {
            continue;
        }
        let act = match event::read()? {
            Event::Key(k) if k.kind != KeyEventKind::Release => b.key(k),
            Event::Mouse(m) => b.mouse(m),
            _ => continue,
        };
        match act {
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
                let _ = ratatui::crossterm::execute!(io::stdout(), DisableMouseCapture);
                ratatui::restore();
                run_external(&backend.cli(&args));
                *terminal = ratatui::init();
                let _ = ratatui::crossterm::execute!(io::stdout(), EnableMouseCapture);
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
    started: Instant,
    colors: RefCell<UserColors>,
    /// Where the tabs and the list rows were drawn, for the mouse.
    tab_rects: RefCell<Vec<(Rect, Tab)>>,
    list_rect: RefCell<(Rect, usize)>,
    clicked: Option<Instant>,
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
            started: Instant::now(),
            colors: RefCell::default(),
            tab_rects: RefCell::default(),
            list_rect: RefCell::default(),
            clicked: None,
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
        self.status.clear();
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
        let t = self.started.elapsed();
        let [head, tabs, body, bottom] = Layout::vertical([
            Constraint::Length(4),
            Constraint::Length(1),
            Constraint::Min(3),
            Constraint::Length(1),
        ])
        .areas(frame.area());
        self.draw_header(frame, head);
        self.draw_tabs(frame, tabs);
        match self.tab {
            Tab::Search => self.draw_search(frame, body, t),
            Tab::Sessions => self.draw_sessions(frame, body, t),
            Tab::Series => self.draw_series(frame, body, t),
        }
        // The line at the bottom: what just happened, and the way out.
        let say = if !self.status.is_empty() {
            Span::styled(
                format!(" {} ", self.status),
                Style::new().fg(Color::Black).bg(OK).bold(),
            )
        } else if let Some(n) = self.notes.first().filter(|_| self.tab == Tab::Search) {
            Span::styled(
                format!(" {n} "),
                Style::new().fg(Color::Black).bg(WARN).bold(),
            )
        } else if self.searching {
            Span::styled(
                format!(" {} searching ", spinner(t)),
                Style::new().fg(ACCENT).bold(),
            )
        } else {
            Span::raw("")
        };
        let mut spans = vec![say, Span::raw("  ")];
        spans.extend(hint("F1 F2 F3", "tabs"));
        spans.extend(hint("click", "pick"));
        spans.extend(hint("Esc", "quit"));
        frame.render_widget(Paragraph::new(Line::from(spans)), bottom);
        if let Some(m) = &self.modal {
            self.draw_modal(frame, m);
        }
    }

    /// The play button, what this is, and the library in numbers.
    fn draw_header(&self, frame: &mut ratatui::Frame, area: Rect) {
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
        let episodes: usize = self.series.iter().map(|s| s.episodes).sum();
        let current = self.series.iter().find(|s| s.current);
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
                    Span::styled(format!("{episodes}"), Style::new().fg(TEXT).bold()),
                    Span::styled(" episodes in ", Style::new().fg(MUTED)),
                    Span::styled(
                        format!("{}", self.series.len()),
                        Style::new().fg(TEXT).bold(),
                    ),
                    Span::styled(" series", Style::new().fg(MUTED)),
                ]),
                Line::from(match current {
                    Some(s) => vec![
                        Span::styled("▶ ", Style::new().fg(breathe)),
                        Span::styled("next stream: ", Style::new().fg(MUTED)),
                        Span::styled(s.name.clone(), Style::new().fg(INFO).bold()),
                        Span::styled(format!("  #{}", s.next), Style::new().fg(ACCENT).bold()),
                    ],
                    None => vec![],
                }),
                Line::raw(""),
            ]),
            who,
        );
    }

    /// Tabs as chips, like Home's; each remembers where it is for the mouse.
    fn draw_tabs(&self, frame: &mut ratatui::Frame, area: Rect) {
        let marks = [
            self.rows.len().to_string(),
            self.sessions.len().to_string(),
            self.series.len().to_string(),
        ];
        let mut spans = Vec::new();
        let mut x = area.x;
        let mut hits = Vec::new();
        for (i, (name, tab)) in [
            ("Search", Tab::Search),
            ("Sessions", Tab::Sessions),
            ("Series", Tab::Series),
        ]
        .into_iter()
        .enumerate()
        {
            let on = self.tab == tab;
            let style = if on {
                Style::new().fg(Color::Black).bg(ACCENT).bold()
            } else {
                Style::new().fg(MUTED).bg(RAISED)
            };
            let text = format!(" F{} {name} {} ", i + 1, marks[i]);
            let w = text.chars().count() as u16;
            hits.push((
                Rect {
                    x,
                    y: area.y,
                    width: w,
                    height: 1,
                },
                tab,
            ));
            x += w + 1;
            spans.push(Span::styled(text, style));
            spans.push(Span::raw(" "));
        }
        *self.tab_rects.borrow_mut() = hits;
        frame.render_widget(Paragraph::new(Line::from(spans)), area);
    }

    fn split(body: Rect) -> [Rect; 2] {
        if body.width >= 110 {
            Layout::horizontal([Constraint::Percentage(58), Constraint::Percentage(42)]).areas(body)
        } else {
            Layout::vertical([Constraint::Percentage(60), Constraint::Percentage(40)]).areas(body)
        }
    }

    /// A card like Home's: rounded, lit (and breathing) when it has the focus.
    fn card(&self, title: Vec<Span<'static>>, focus: bool, t: Duration) -> Block<'static> {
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

    fn draw_search(&self, frame: &mut ratatui::Frame, body: Rect, t: Duration) {
        let [input, rest] =
            Layout::vertical([Constraint::Length(3), Constraint::Min(1)]).areas(body);
        let mode = self.modes.get(self.mode).map_or("", String::as_str);
        let mut chips = vec![Span::styled(" search ", Style::new().fg(TEXT).bold())];
        for (i, m) in self.modes.iter().enumerate() {
            let on = i == self.mode;
            chips.push(Span::styled(
                format!(" {m} "),
                if on {
                    Style::new().fg(Color::Black).bg(INFO).bold()
                } else {
                    Style::new().fg(FAINT)
                },
            ));
        }
        chips.push(Span::styled(" Tab ", Style::new().fg(MUTED)));
        let caret = if (t.as_millis() / 500).is_multiple_of(2) {
            "▏"
        } else {
            " "
        };
        let mut line = vec![Span::styled("❯ ", Style::new().fg(ACCENT).bold())];
        line.extend(filter_spans(&self.input));
        line.push(Span::styled(caret, Style::new().fg(ACCENT)));
        if self.searching {
            line.push(Span::styled(
                format!("   {} looking by {mode}", spinner(t)),
                Style::new().fg(WARN),
            ));
        }
        frame.render_widget(
            Paragraph::new(Line::from(line)).block(self.card(chips, true, t)),
            input,
        );
        let [list, preview] = Self::split(rest);
        let words = query_words(&self.input);
        let mut colors = self.colors.borrow_mut();
        let lines: Vec<Line> = self
            .rows
            .iter()
            .map(|r| {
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
            })
            .collect();
        drop(colors);
        let title = vec![
            Span::styled(" Hits ", Style::new().fg(TEXT).bold()),
            Span::styled(format!("{} ", self.rows.len()), Style::new().fg(MUTED)),
        ];
        self.list(frame, list, lines, self.selected, title, true, t);
        let block = self
            .card(
                vec![Span::styled(
                    " Around the hit ",
                    Style::new().fg(MUTED).bold(),
                )],
                false,
                t,
            )
            .title_bottom(Line::from(hint("Enter", "read it")[..].to_vec()));
        frame.render_widget(
            Paragraph::new(style_preview(&self.preview))
                .wrap(Wrap { trim: false })
                .block(block),
            preview,
        );
    }

    fn draw_sessions(&self, frame: &mut ratatui::Frame, body: Rect, t: Duration) {
        let [list, detail] = Self::split(body);
        let mut colors = self.colors.borrow_mut();
        let lines: Vec<Line> = self
            .sessions
            .iter()
            .map(|s| {
                let mut spans = vec![
                    Span::styled(
                        format!("{} ", short(&s.name)),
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
            })
            .collect();
        drop(colors);
        let mut title = vec![
            Span::styled(" Sessions ", Style::new().fg(TEXT).bold()),
            Span::styled(format!("{} ", self.sessions.len()), Style::new().fg(MUTED)),
        ];
        if let Some(f) = &self.series_filter {
            title.push(Span::styled(
                format!(" series {f} "),
                Style::new().fg(Color::Black).bg(INFO).bold(),
            ));
        }
        if self.show_rehearse {
            title.push(Span::styled(
                " + rehearse ",
                Style::new().fg(Color::Black).bg(WARN).bold(),
            ));
        }
        self.list(frame, list, lines, self.session_sel, title, true, t);
        let mut keys: Vec<Span> = Vec::new();
        for (k, l) in [
            ("Enter", "read"),
            ("p", "post"),
            ("d", "delete"),
            ("s", "series"),
        ] {
            keys.extend(hint(k, l));
        }
        let block = self
            .card(
                vec![Span::styled(" Session ", Style::new().fg(MUTED).bold())],
                false,
                t,
            )
            .title_bottom(Line::from(keys));
        frame.render_widget(
            Paragraph::new(style_preview(&self.preview))
                .wrap(Wrap { trim: false })
                .block(block),
            detail,
        );
    }

    fn draw_series(&self, frame: &mut ratatui::Frame, body: Rect, t: Duration) {
        let longest = self
            .series
            .iter()
            .map(|s| s.episodes)
            .max()
            .unwrap_or(1)
            .max(1);
        let mut colors = self.colors.borrow_mut();
        let lines: Vec<Line> = self
            .series
            .iter()
            .map(|s| {
                let width = 20;
                let full = (s.episodes * width / longest).min(width);
                let color = colors.get(&s.slug);
                Line::from(vec![
                    Span::styled(
                        if s.current { "★ " } else { "  " },
                        Style::new().fg(ACCENT).bold(),
                    ),
                    Span::styled(format!("{:<18}", s.slug), Style::new().fg(color).bold()),
                    Span::styled("█".repeat(full), Style::new().fg(color)),
                    Span::styled("░".repeat(width - full), Style::new().fg(FAINT)),
                    Span::styled(format!(" {:>3} ep ", s.episodes), Style::new().fg(TEXT)),
                    Span::styled(format!("{:>9}  ", s.length), Style::new().fg(MUTED)),
                    Span::styled(format!("next #{:<3} ", s.next), Style::new().fg(INFO)),
                    Span::styled(s.name.clone(), Style::new().fg(MUTED)),
                ])
            })
            .collect();
        drop(colors);
        let title = vec![
            Span::styled(" Series ", Style::new().fg(TEXT).bold()),
            Span::styled("★ gets the next stream ", Style::new().fg(MUTED)),
        ];
        self.list(frame, body, lines, self.series_sel, title, true, t);
    }

    /// A card holding a list: the selected row lit, the hints under it, a mark when there
    /// is more below. Records where the rows are for the mouse.
    #[allow(clippy::too_many_arguments)]
    fn list(
        &self,
        frame: &mut ratatui::Frame,
        area: Rect,
        lines: Vec<Line<'static>>,
        selected: usize,
        title: Vec<Span<'static>>,
        focus: bool,
        t: Duration,
    ) {
        let mut block = self.card(title, focus, t);
        if self.tab == Tab::Series {
            let mut keys: Vec<Span> = Vec::new();
            for (k, l) in [
                ("Enter", "use"),
                ("n", "new"),
                ("P", "prune"),
                ("X", "prune + forget"),
            ] {
                keys.extend(hint(k, l));
            }
            block = block.title_bottom(Line::from(keys));
        }
        let inner = block.inner(area);
        let height = usize::from(inner.height);
        let first = selected.saturating_sub(height.saturating_sub(1));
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
                if i == selected {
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
        frame.render_widget(Paragraph::new(shown), inner);
    }

    fn draw_modal(&self, frame: &mut ratatui::Frame, m: &Modal) {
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
            Modal::Name { label, input } => (
                " New ",
                vec![
                    Line::styled(format!("{label}:"), Style::new().fg(MUTED)),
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
            .map(|l| l.width().div_ceil(usize::from(w.max(3) - 4)).max(1))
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

    /// A click: tabs switch, a row is picked, a second click on it opens it.
    fn mouse(&mut self, m: MouseEvent) -> Act {
        if self.modal.is_some() {
            return Act::None;
        }
        let at = Rect {
            x: m.column,
            y: m.row,
            width: 1,
            height: 1,
        };
        match m.kind {
            MouseEventKind::ScrollDown => self.moved(3),
            MouseEventKind::ScrollUp => self.moved(-3),
            MouseEventKind::Down(MouseButton::Left) => {
                let hit = self
                    .tab_rects
                    .borrow()
                    .iter()
                    .find(|(r, _)| r.intersects(at))
                    .map(|(_, t)| *t);
                if let Some(tab) = hit {
                    return self.tab_to(tab);
                }
                let (rect, first) = *self.list_rect.borrow();
                if rect.intersects(at) {
                    let row = first + usize::from(m.row - rect.y);
                    if row < self.len() {
                        let again = *self.sel() == row
                            && self
                                .clicked
                                .is_some_and(|c| c.elapsed() < Duration::from_millis(500));
                        *self.sel() = row;
                        self.clicked = Some(Instant::now());
                        if again {
                            return self.key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
                        }
                    }
                }
                Act::None
            }
            _ => Act::None,
        }
    }
}

/// A braille spinner frame.
fn spinner(t: Duration) -> &'static str {
    crate::theme::spinner(t)
}

/// A colored chip for what a passage is.
fn kind_chip(kind: &str) -> Span<'static> {
    let color = match kind {
        "spoken" => INFO,
        "chat" => OK,
        "question" => WARN,
        "typed" => Color::Rgb(0xC3, 0x9B, 0xFF),
        "shell" => ACCENT,
        "screen" => Color::Rgb(0x5E, 0xE0, 0xD0),
        "commit" => Color::Rgb(0xFF, 0x9E, 0x5E),
        "chapter" => Color::Rgb(0xF0, 0xE0, 0x6A),
        "session" => TEXT,
        _ => MUTED,
    };
    Span::styled(
        format!(" {kind:<8}"),
        Style::new().fg(Color::Black).bg(color).bold(),
    )
}

fn status_chip(status: &str) -> Span<'static> {
    let color = match status {
        "posted" => OK,
        "finalized" => INFO,
        "live" => ACCENT,
        "ended" => WARN,
        _ => MUTED,
    };
    Span::styled(
        format!(" {status:<9}"),
        Style::new().fg(Color::Black).bg(color).bold(),
    )
}

/// `post clips render` as ticks: done ones lit, the rest dim; FAILED in red.
fn step_chips(steps: &str) -> Vec<Span<'static>> {
    let mut out = Vec::new();
    for s in ["post", "clips", "render"] {
        let done = steps.split_whitespace().any(|x| x == s);
        out.push(Span::styled(
            format!("{}{s} ", if done { "✔" } else { "·" }),
            Style::new().fg(if done { OK } else { FAINT }),
        ));
    }
    if steps.contains("FAILED") {
        out.push(Span::styled("✖FAILED ", Style::new().fg(ACCENT).bold()));
    }
    out
}

/// The search line with its filters (`kind:chat`) lit.
fn filter_spans(input: &str) -> Vec<Span<'static>> {
    let mut out = Vec::new();
    for (i, tok) in input.split(' ').enumerate() {
        if i > 0 {
            out.push(Span::raw(" "));
        }
        let filter = tok.split_once(':').is_some_and(|(k, v)| {
            matches!(k, "series" | "kind" | "in" | "since" | "until") && !v.is_empty()
        });
        out.push(if filter {
            Span::styled(tok.to_owned(), Style::new().fg(Color::Black).bg(INFO))
        } else {
            Span::styled(tok.to_owned(), Style::new().fg(TEXT))
        });
    }
    out
}

/// The words of a search (no filters), lowercase.
fn query_words(input: &str) -> Vec<String> {
    input
        .split_whitespace()
        .filter(|w| {
            w.split_once(':')
                .is_none_or(|(k, _)| !matches!(k, "series" | "kind" | "in" | "since" | "until"))
        })
        .map(str::to_lowercase)
        .collect()
}

/// `text` with every word of the search lit.
fn highlight(text: &str, words: &[String]) -> Vec<Span<'static>> {
    let lower = text.to_ascii_lowercase();
    let mut spans = Vec::new();
    let mut at = 0;
    while at < text.len() {
        let next = words
            .iter()
            .filter(|w| !w.is_empty())
            .filter_map(|w| lower[at..].find(w.as_str()).map(|i| (at + i, w.len())))
            .min();
        let Some((start, len)) = next else { break };
        let end = start + len;
        if !text.is_char_boundary(start) || !text.is_char_boundary(end) {
            break;
        }
        if start > at {
            spans.push(Span::styled(
                text[at..start].to_owned(),
                Style::new().fg(TEXT),
            ));
        }
        spans.push(Span::styled(
            text[start..end].to_owned(),
            Style::new()
                .fg(WARN)
                .add_modifier(Modifier::BOLD | Modifier::UNDERLINED),
        ));
        at = end;
    }
    spans.push(Span::styled(text[at..].to_owned(), Style::new().fg(TEXT)));
    spans
}

/// A preview with its structure shown: the hit marked, `label   value` lines dimmed.
fn style_preview(text: &str) -> Vec<Line<'static>> {
    text.lines()
        .map(|l| {
            if let Some(rest) = l.strip_prefix('>') {
                Line::from(vec![
                    Span::styled("▌", Style::new().fg(ACCENT)),
                    Span::styled(rest.to_owned(), Style::new().fg(WARN).bold()),
                ])
            } else if let Some((label, value)) = l.split_once("   ").filter(|(a, _)| {
                !a.is_empty() && a.len() <= 9 && a.chars().all(|c| c.is_ascii_lowercase())
            }) {
                Line::from(vec![
                    Span::styled(format!("{label:<9}"), Style::new().fg(MUTED)),
                    Span::styled(value.trim_start().to_owned(), Style::new().fg(TEXT)),
                ])
            } else if l.starts_with("    ") {
                Line::styled(l.to_owned(), Style::new().fg(TEXT))
            } else {
                Line::styled(l.to_owned(), Style::new().fg(MUTED))
            }
        })
        .collect()
}

/// `line` cut to `width` characters.
fn truncate_line(line: Line<'static>, width: usize) -> Line<'static> {
    let mut left = width;
    let mut spans = Vec::new();
    for s in line.spans {
        if left == 0 {
            break;
        }
        let n = s.content.chars().count();
        if n <= left {
            left -= n;
            spans.push(s);
        } else {
            spans.push(Span::styled(
                s.content.chars().take(left).collect::<String>(),
                s.style,
            ));
            left = 0;
        }
    }
    Line::from(spans)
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

    /// Draws each tab on a fake screen and reads it back as text.
    fn screen(b: &Browser) -> String {
        use ratatui::Terminal;
        use ratatui::backend::TestBackend;
        let mut terminal = Terminal::new(TestBackend::new(130, 28)).unwrap();
        terminal.draw(|f| b.draw(f)).unwrap();
        let buf = terminal.backend().buffer().clone();
        (0..buf.area.height)
            .map(|y| {
                (0..buf.area.width)
                    .map(|x| buf[(x, y)].symbol())
                    .collect::<String>()
            })
            .collect::<Vec<_>>()
            .join(
                "
",
            )
    }

    #[test]
    fn every_tab_draws() {
        let mut b = Browser::new(Fake.modes(), "kind:chat hello");
        b.refresh(&mut Fake);
        b.search(&mut Fake);
        b.update_preview(&mut Fake);
        let search = screen(&b);
        assert!(search.contains("Hits") && search.contains("chat") && search.contains("browse"));
        press(&mut b, KeyCode::F(2));
        b.update_preview(&mut Fake);
        let sessions = screen(&b);
        assert!(
            sessions.contains("Sessions")
                && sessions.contains("posted")
                && sessions.contains("detail")
        );
        press(&mut b, KeyCode::F(3));
        let series = screen(&b);
        assert!(series.contains("★") && series.contains("2 ep"));
        if std::env::var_os("BROWSE_DUMP").is_some() {
            println!(
                "{search}
{sessions}
{series}"
            );
        }
    }
}
