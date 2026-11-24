//! `aftercast browse`: the library behind one prompt, like a command palette.
//!
//! What you type decides what is listed:
//!
//! - plain words search everything: session names, and every passage of every session;
//! - a first character picks another list: `@` sessions, `#` series, `>` actions (for the
//!   item you had selected);
//! - `filter:value` words narrow any list, anywhere in the line (`series:`, `kind:`,
//!   `since:`, `until:`, `in:`, `by:`, `status:`, `steps:`, `rehearse:`, `sort:`).
//!
//! Completion shows what exists while you type; an empty prompt shows the lists and the
//! filters. Enter opens the selected item, Ctrl-O lists what can be done with it, Ctrl-S
//! searches by meaning too (it starts a model, so it is asked for), F1 is the whole guide.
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
    ACCENT, ACCENT_DIM, BORDER, FAINT, INFO, MUTED, OK, SELECTED, TEXT, UserColors, WARN, hint,
    mix, pulse,
};

// ---------------------------------------------------------------------------------------
// What the caller provides

/// One hit inside a session: what was said, typed, chatted...
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    /// `spoken`, `chat`, `shell`...
    pub kind: String,
    pub session: String,
    /// Where in the recording (`0:12:30`).
    pub when: String,
    pub who: String,
    pub text: String,
    /// `words`, `meaning`, `words+meaning`, or empty.
    pub how: String,
}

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

/// What choosing an action does.
#[derive(Debug, Clone, PartialEq)]
pub enum Run {
    /// Read a page of the item it is for in the pager (`description`, `transcript`,
    /// `digest`, or `hit`).
    Page(String),
    /// Do it now.
    Do(Action),
    /// Show what it does and ask first.
    Ask(Action),
    /// Run `aftercast <args>` in the terminal.
    External(Vec<String>),
    /// Open a folder.
    Folder(String),
    /// Ask for a name, then make a series.
    NewSeries,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CommandRow {
    pub title: String,
    pub detail: String,
    pub run: Run,
}

/// A row of a list.
#[derive(Debug, Clone, PartialEq)]
pub enum Item {
    Hit(Row),
    Session(SessionRow),
    Series(SeriesRow),
    Command(CommandRow),
    /// A line of the menu shown while the prompt is empty (never from a backend).
    Menu(MenuRow),
}

#[derive(Debug, Clone, PartialEq)]
pub struct MenuRow {
    /// What it puts in the prompt.
    pub insert: String,
    pub scope: Scope,
}

/// Which list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scope {
    Everything,
    Sessions,
    Series,
    Actions,
}

impl Scope {
    const ALL: [Scope; 4] = [
        Scope::Everything,
        Scope::Sessions,
        Scope::Series,
        Scope::Actions,
    ];

    pub fn sigil(self) -> &'static str {
        match self {
            Self::Everything => "",
            Self::Sessions => "@",
            Self::Series => "#",
            Self::Actions => ">",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Everything => "everything",
            Self::Sessions => "sessions",
            Self::Series => "series",
            Self::Actions => "actions",
        }
    }

    fn describe(self) -> &'static str {
        match self {
            Self::Everything => "session names, and every word said, chatted, typed or shown",
            Self::Sessions => "the sessions, newest first, with their status and steps",
            Self::Series => "the series, and which one the next stream goes to",
            Self::Actions => "what can be done with the selected item (read, post, delete...)",
        }
    }

    fn color(self) -> Color {
        match self {
            Self::Everything => ACCENT,
            Self::Sessions => INFO,
            Self::Series => OK,
            Self::Actions => WARN,
        }
    }
}

/// What the prompt says, parsed.
#[derive(Debug, Clone, PartialEq)]
pub struct Query {
    pub scope: Scope,
    pub text: String,
    pub filters: Vec<(String, String)>,
}

impl Query {
    /// The query a prompt line means.
    pub fn parse(input: &str) -> Self {
        parse(input)
    }

    pub fn filter(&self, key: &str) -> Option<&str> {
        self.filters
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.as_str())
    }
}

/// A completion offered by the backend (series names, sessions...).
#[derive(Debug, Clone, PartialEq)]
pub struct Suggestion {
    pub value: String,
    pub detail: String,
}

#[derive(Debug, Default)]
pub struct Outcome {
    pub items: Vec<Item>,
    pub notes: Vec<String>,
}

#[derive(Debug, Default, Clone)]
pub struct Totals {
    pub episodes: usize,
    pub series: usize,
    /// The series the next stream goes to, and its next number.
    pub next: Option<(String, u32)>,
}

/// What the browser shows and does.
pub trait Backend {
    /// The list for `q`. `deep` also searches by meaning (slow). `target` is the item the
    /// actions list is for.
    fn search(&mut self, q: &Query, deep: bool, target: Option<&Item>) -> Result<Outcome, String>;
    /// The side pane for an item.
    fn preview(&mut self, item: &Item) -> String;
    /// A page to read in the pager: `description`, `transcript`, `digest` or `hit`.
    fn page(&mut self, item: &Item, what: &str) -> Result<String, String>;
    /// Values a filter can take, for completion (`series`, `in`).
    fn values(&mut self, key: &str, prefix: &str) -> Vec<Suggestion>;
    fn totals(&mut self) -> Totals;
    /// The warning to show before `action`.
    fn warn(&mut self, action: &Action) -> String;
    fn act(&mut self, action: &Action) -> Result<String, String>;
    /// The arguments of an `aftercast` run of `args` (home and config included).
    fn cli(&self, args: &[String]) -> Vec<String>;
}

// ---------------------------------------------------------------------------------------
// Filters

enum Values {
    Fixed(&'static [(&'static str, &'static str)]),
    /// Asked of the backend.
    Asked,
}

struct FilterDef {
    key: &'static str,
    scopes: &'static [Scope],
    help: &'static str,
    example: &'static str,
    values: Values,
}

const DAYS: &[(&str, &str)] = &[
    ("today", ""),
    ("yesterday", ""),
    ("7d", "the last 7 days"),
    ("2w", "the last 2 weeks"),
    ("1m", "the last 30 days"),
];

const KINDS: &[(&str, &str)] = &[
    ("spoken", "what you said"),
    ("chat", "chat messages"),
    ("question", "questions viewers queued"),
    ("typed", "text you typed"),
    ("shell", "shell commands"),
    ("screen", "text read from the screen"),
    ("commit", "git commits"),
    ("chapter", "your checkpoints"),
    ("note", "your notes"),
    ("quest", "quest changes"),
];

const FILTERS: &[FilterDef] = &[
    FilterDef {
        key: "series",
        scopes: &[Scope::Everything, Scope::Sessions],
        help: "only this series",
        example: "series:rdd",
        values: Values::Asked,
    },
    FilterDef {
        key: "kind",
        scopes: &[Scope::Everything],
        help: "only these kinds of passage (comma separated)",
        example: "kind:chat,question",
        values: Values::Fixed(KINDS),
    },
    FilterDef {
        key: "since",
        scopes: &[Scope::Everything, Scope::Sessions],
        help: "from this day on",
        example: "since:2w",
        values: Values::Fixed(DAYS),
    },
    FilterDef {
        key: "until",
        scopes: &[Scope::Everything, Scope::Sessions],
        help: "up to this day",
        example: "until:2026-11-20",
        values: Values::Fixed(DAYS),
    },
    FilterDef {
        key: "in",
        scopes: &[Scope::Everything],
        help: "only inside one session",
        example: "in:2026-11-19_ep001",
        values: Values::Asked,
    },
    FilterDef {
        key: "by",
        scopes: &[Scope::Everything],
        help: "how to search (Ctrl-S adds meaning)",
        example: "by:meaning",
        values: Values::Fixed(&[
            ("words", "names and exact words (instant)"),
            ("meaning", "by meaning (starts a model)"),
            ("all", "words and meaning merged"),
        ]),
    },
    FilterDef {
        key: "status",
        scopes: &[Scope::Sessions],
        help: "sessions in this state",
        example: "status:posted",
        values: Values::Fixed(&[
            ("created", "made, never started"),
            ("live", "streaming now"),
            ("ended", "stream over"),
            ("finalized", "description pushed, over"),
            ("posted", "post-processed"),
        ]),
    },
    FilterDef {
        key: "steps",
        scopes: &[Scope::Sessions],
        help: "how far the after-stream steps got",
        example: "steps:none",
        values: Values::Fixed(&[
            ("none", "nothing run yet"),
            ("post", "post has run"),
            ("clips", "clips were suggested"),
            ("render", "something was rendered"),
            ("failed", "a stage failed"),
        ]),
    },
    FilterDef {
        key: "rehearse",
        scopes: &[Scope::Everything, Scope::Sessions],
        help: "include rehearse sessions",
        example: "rehearse:yes",
        values: Values::Fixed(&[("yes", "show them")]),
    },
    FilterDef {
        key: "sort",
        scopes: &[Scope::Sessions],
        help: "order of the list",
        example: "sort:length",
        values: Values::Fixed(&[
            ("date", "newest first"),
            ("length", "longest first"),
            ("name", "by folder name"),
        ]),
    },
];

fn filter_def(key: &str) -> Option<&'static FilterDef> {
    FILTERS.iter().find(|f| f.key == key)
}

/// Splits the prompt into its list, filters and words.
pub fn parse(input: &str) -> Query {
    let (scope, rest) = match input.chars().next() {
        Some('@') => (Scope::Sessions, &input[1..]),
        Some('#') => (Scope::Series, &input[1..]),
        Some('>') => (Scope::Actions, &input[1..]),
        _ => (Scope::Everything, input),
    };
    let mut words = Vec::new();
    let mut filters = Vec::new();
    for tok in rest.split_whitespace() {
        match tok.split_once(':') {
            Some((k, v)) if filter_def(k).is_some() && !v.is_empty() => {
                filters.push((k.to_owned(), v.to_owned()));
            }
            _ => words.push(tok),
        }
    }
    Query {
        scope,
        text: words.join(" "),
        filters,
    }
}

/// The whole guide: every list and filter, for F1.
fn guide() -> String {
    let mut t =
        String::from("browse: one prompt for everything\n\nLISTS (the first character)\n\n");
    for s in Scope::ALL {
        let sigil = if s.sigil().is_empty() {
            "(none)"
        } else {
            s.sigil()
        };
        t.push_str(&format!("  {sigil:<7} {:<11} {}\n", s.name(), s.describe()));
    }
    t.push_str("\nFILTERS (anywhere in the line; Tab completes them)\n\n");
    for f in FILTERS {
        let scopes: Vec<&str> = f.scopes.iter().map(|s| s.name()).collect();
        t.push_str(&format!(
            "  {:<9} {}\n            e.g. {}   (in {})\n",
            format!("{}:", f.key),
            f.help,
            f.example,
            scopes.join(", ")
        ));
        if let Values::Fixed(v) = &f.values {
            let all: Vec<&str> = v.iter().map(|(a, _)| *a).collect();
            t.push_str(&format!("            values: {}\n", all.join(" ")));
        }
    }
    t.push_str(
        "\nKEYS\n\n  Enter       open the selected item (read it, use it, run it)\n  Ctrl-O      what can be done with it (post, render, delete...), same as typing >\n  Ctrl-S      search by meaning as well (starts a model; takes a few seconds)\n  Tab         complete the filter or value being typed\n  Up Down     pick (in the completions while they show), PageUp PageDown jump\n  Ctrl-U      clear the prompt\n  Esc         close completions, then clear the prompt, then quit\n  F1          this guide\n  mouse       click to pick, click twice to open, wheel to scroll\n\nEXAMPLES\n\n  why rust over go                  names and words, everywhere\n  borrow kind:chat since:2w         chat about it in the last two weeks\n  @ status:posted steps:none        sessions to run post on\n  # rdd                             find a series\n  > delete                          actions for the selected item\n",
    );
    t
}

// ---------------------------------------------------------------------------------------
// Running

/// Runs the browser until Esc. `initial` is the first prompt.
pub fn browse(backend: &mut dyn Backend, initial: &str) -> io::Result<()> {
    let mut terminal = ratatui::init();
    let _ = ratatui::crossterm::execute!(io::stdout(), EnableMouseCapture);
    let result = run(&mut terminal, backend, initial);
    let _ = ratatui::crossterm::execute!(io::stdout(), DisableMouseCapture);
    ratatui::restore();
    result
}

fn run(terminal: &mut DefaultTerminal, backend: &mut dyn Backend, initial: &str) -> io::Result<()> {
    let mut b = Browser::new(initial);
    b.totals = backend.totals();
    b.refresh(backend, false);
    loop {
        if b.deep {
            b.deep = false;
            b.searching = true;
            terminal.draw(|f| b.draw(f))?;
            b.refresh(backend, true);
            b.searching = false;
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
        if b.dirty {
            b.dirty = false;
            b.refresh(backend, false);
        }
        match act {
            Act::None => {}
            Act::Quit => return Ok(()),
            Act::Help => pager::show(terminal, "browse guide", &guide())?,
            Act::Page { title, item, what } => match backend.page(&item, &what) {
                Ok(text) => pager::show(terminal, &title, &text)?,
                Err(e) => b.status = e,
            },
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
                b.totals = backend.totals();
                b.refresh(backend, false);
            }
            Act::External(args) => {
                let _ = ratatui::crossterm::execute!(io::stdout(), DisableMouseCapture);
                ratatui::restore();
                run_external(&backend.cli(&args));
                *terminal = ratatui::init();
                let _ = ratatui::crossterm::execute!(io::stdout(), EnableMouseCapture);
                b.totals = backend.totals();
                b.refresh(backend, false);
            }
            Act::Folder(path) => open_folder(&path),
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

enum Act {
    None,
    Quit,
    Help,
    Page {
        title: String,
        item: Box<Item>,
        what: String,
    },
    Warn(Action),
    Do(Action),
    External(Vec<String>),
    Folder(String),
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
    Name { input: String },
}

/// A completion for the word being typed.
#[derive(Debug, Clone, PartialEq)]
struct Sugg {
    /// What replaces the word.
    token: String,
    label: String,
    detail: String,
}

struct Browser {
    input: String,
    items: Vec<Item>,
    notes: Vec<String>,
    selected: usize,
    preview: String,
    /// Which item the preview is of: the list's generation and the row.
    preview_for: Option<(u64, usize)>,
    generation: u64,
    status: String,
    modal: Option<Modal>,
    /// The completions for the word being typed, and the one picked in them.
    popup: Vec<Sugg>,
    popup_sel: Option<usize>,
    /// Esc closed the completions; they stay closed until the next character.
    popup_off: bool,
    /// What the actions list is for: the item that was selected before `>`.
    target: Option<Item>,
    last_selected: Option<Item>,
    dirty: bool,
    /// Ctrl-S: search by meaning on the next round.
    deep: bool,
    searching: bool,
    totals: Totals,
    started: Instant,
    colors: RefCell<UserColors>,
    list_rect: RefCell<(Rect, usize)>,
    clicked: Option<Instant>,
}

impl Browser {
    fn new(initial: &str) -> Self {
        Self {
            input: initial.to_owned(),
            items: Vec::new(),
            notes: Vec::new(),
            selected: 0,
            preview: String::new(),
            preview_for: None,
            generation: 0,
            status: String::new(),
            modal: None,
            popup: Vec::new(),
            popup_sel: None,
            popup_off: false,
            target: None,
            last_selected: None,
            dirty: false,
            deep: false,
            searching: false,
            totals: Totals::default(),
            started: Instant::now(),
            colors: RefCell::default(),
            list_rect: RefCell::default(),
            clicked: None,
        }
    }

    fn query(&self) -> Query {
        parse(&self.input)
    }

    /// The selected item, unless it is a menu line.
    fn selected_item(&self) -> Option<Item> {
        self.items
            .get(self.selected)
            .filter(|i| !matches!(i, Item::Menu(_)))
            .cloned()
    }

    /// Lists again for the prompt as it is now, and works out the completions.
    fn refresh(&mut self, backend: &mut dyn Backend, deep: bool) {
        let q = self.query();
        if q.scope != Scope::Actions {
            // Remember what is selected: `>` lists the actions for it.
            if let Some(i) = self.selected_item() {
                self.last_selected = Some(i);
            }
            self.target = None;
        } else if self.target.is_none() {
            self.target = self.last_selected.clone();
        }
        let before = self.items.get(self.selected).cloned();
        let target = self.target.clone().filter(|_| q.scope == Scope::Actions);
        match backend.search(&q, deep, target.as_ref()) {
            Ok(o) => {
                self.items = o.items;
                self.notes = o.notes;
            }
            Err(e) => {
                self.items.clear();
                self.notes = vec![e];
            }
        }
        if self.input.is_empty() {
            let mut menu: Vec<Item> = Scope::ALL
                .iter()
                .map(|s| {
                    Item::Menu(MenuRow {
                        insert: s.sigil().to_owned(),
                        scope: *s,
                    })
                })
                .collect();
            menu.append(&mut self.items);
            self.items = menu;
        }
        self.generation += 1;
        self.preview_for = None;
        // Keep the selection on the same thing when the list only got narrower.
        self.selected = before
            .and_then(|b| self.items.iter().position(|i| *i == b))
            .unwrap_or(0)
            .min(self.items.len().saturating_sub(1));
        self.popup = self.completions(&q, backend);
        self.popup_sel = None;
        if self.popup.is_empty() {
            self.popup_off = false;
        }
    }

    /// The word being typed: what follows the last space (empty after one).
    fn active_token(&self) -> &str {
        let body = self
            .input
            .strip_prefix(['@', '#', '>'])
            .unwrap_or(&self.input);
        if body.ends_with(char::is_whitespace) {
            return "";
        }
        body.rsplit(char::is_whitespace).next().unwrap_or("")
    }

    fn completions(&self, q: &Query, backend: &mut dyn Backend) -> Vec<Sugg> {
        let tok = self.active_token().to_owned();
        if tok.is_empty() || q.scope == Scope::Actions {
            return Vec::new();
        }
        if let Some((key, val)) = tok.split_once(':') {
            let Some(def) = filter_def(key).filter(|d| d.scopes.contains(&q.scope)) else {
                return Vec::new();
            };
            // A comma list completes its last piece.
            let (done, seg) = val.rsplit_once(',').map_or(("", val), |(a, b)| (a, b));
            let lead = if done.is_empty() {
                String::new()
            } else {
                format!("{done},")
            };
            let seg_lc = seg.to_lowercase();
            let pairs: Vec<(String, String)> = match &def.values {
                Values::Fixed(v) => v
                    .iter()
                    .map(|(a, b)| ((*a).to_owned(), (*b).to_owned()))
                    .collect(),
                Values::Asked => backend
                    .values(key, seg)
                    .into_iter()
                    .map(|s| (s.value, s.detail))
                    .collect(),
            };
            return pairs
                .into_iter()
                .filter(|(v, _)| v.to_lowercase().starts_with(&seg_lc) && *v != seg)
                .take(10)
                .map(|(v, d)| Sugg {
                    token: format!("{key}:{lead}{v}"),
                    label: v,
                    detail: d,
                })
                .collect();
        }
        let tl = tok.to_lowercase();
        FILTERS
            .iter()
            .filter(|f| f.scopes.contains(&q.scope) && f.key.starts_with(&tl))
            .map(|f| Sugg {
                token: format!("{}:", f.key),
                label: format!("{}:", f.key),
                detail: format!("{}  e.g. {}", f.help, f.example),
            })
            .collect()
    }

    /// Puts the completion in place of the word being typed.
    fn accept(&mut self, s: &Sugg) {
        let keep = self.input.len() - self.active_token().len();
        self.input.truncate(keep);
        self.input.push_str(&s.token);
        if !s.token.ends_with(':') {
            self.input.push(' ');
        }
        self.popup_off = false;
        self.dirty = true;
    }

    fn update_preview(&mut self, backend: &mut dyn Backend) {
        if self.preview_for == Some((self.generation, self.selected)) {
            return;
        }
        self.preview_for = Some((self.generation, self.selected));
        self.preview = match self.items.get(self.selected) {
            None => String::new(),
            Some(Item::Menu(m)) => menu_preview(m.scope),
            Some(item) => backend.preview(item),
        };
    }

    fn go(&mut self, by: isize) {
        let last = self.items.len().saturating_sub(1);
        self.selected = self.selected.saturating_add_signed(by).min(last);
    }

    fn key(&mut self, k: KeyEvent) -> Act {
        if self.modal.is_some() {
            return self.modal_key(k);
        }
        let ctrl = k.modifiers.contains(KeyModifiers::CONTROL);
        let popup_on = !self.popup.is_empty() && !self.popup_off;
        self.status.clear();
        match k.code {
            KeyCode::F(1) => return Act::Help,
            KeyCode::Char('c') if ctrl => return Act::Quit,
            KeyCode::Esc => {
                if popup_on {
                    self.popup_off = true;
                    self.popup_sel = None;
                } else if !self.input.is_empty() {
                    self.input.clear();
                    self.dirty = true;
                } else {
                    return Act::Quit;
                }
            }
            KeyCode::Down if popup_on => {
                let n = self.popup.len();
                self.popup_sel = Some(self.popup_sel.map_or(0, |i| (i + 1) % n));
            }
            KeyCode::Up if popup_on => {
                let n = self.popup.len();
                self.popup_sel = Some(self.popup_sel.map_or(n - 1, |i| (i + n - 1) % n));
            }
            KeyCode::Tab if popup_on => {
                let s = self.popup[self.popup_sel.unwrap_or(0)].clone();
                self.accept(&s);
            }
            KeyCode::Down => self.go(1),
            KeyCode::Up => self.go(-1),
            KeyCode::Char('n') if ctrl => self.go(1),
            KeyCode::Char('p') if ctrl => self.go(-1),
            KeyCode::PageDown => self.go(10),
            KeyCode::PageUp => self.go(-10),
            KeyCode::Enter => {
                if popup_on && let Some(i) = self.popup_sel {
                    let s = self.popup[i].clone();
                    self.accept(&s);
                } else {
                    return self.open();
                }
            }
            KeyCode::Char('o') if ctrl => {
                // The actions of what is selected.
                if let Some(i) = self.selected_item() {
                    self.last_selected = Some(i);
                }
                self.target = None;
                self.input = ">".into();
                self.dirty = true;
            }
            KeyCode::Char('s') if ctrl => {
                if !self.query().text.is_empty() {
                    self.deep = true;
                }
            }
            KeyCode::Char('u') if ctrl => {
                self.input.clear();
                self.dirty = true;
            }
            KeyCode::Char('w') if ctrl => {
                let t = self.input.trim_end().len();
                let cut = self.input[..t]
                    .rfind(char::is_whitespace)
                    .map_or(0, |i| i + 1);
                self.input.truncate(cut);
                self.dirty = true;
            }
            KeyCode::Backspace => {
                self.input.pop();
                self.popup_off = false;
                self.dirty = true;
            }
            KeyCode::Char(c) if !ctrl => {
                self.input.push(c);
                self.popup_off = false;
                self.dirty = true;
            }
            _ => {}
        }
        Act::None
    }

    /// Enter on the selected item.
    fn open(&mut self) -> Act {
        let Some(item) = self.items.get(self.selected).cloned() else {
            return Act::None;
        };
        match &item {
            Item::Menu(m) => {
                self.input = m.insert.clone();
                self.dirty = true;
                Act::None
            }
            Item::Hit(h) => Act::Page {
                title: format!("{} around the hit", h.session),
                item: Box::new(item),
                what: "hit".into(),
            },
            Item::Session(s) => Act::Page {
                title: format!("{}: description", s.name),
                item: Box::new(item),
                what: "description".into(),
            },
            Item::Series(s) => Act::Do(Action::UseSeries(s.slug.clone())),
            Item::Command(c) => match c.run.clone() {
                Run::Page(what) => match self.target.clone() {
                    Some(target) => Act::Page {
                        title: format!("{}: {what}", c.title),
                        item: Box::new(target),
                        what,
                    },
                    None => Act::None,
                },
                Run::Do(a) => Act::Do(a),
                Run::Ask(a) => Act::Warn(a),
                Run::External(args) => Act::External(args),
                Run::Folder(p) => Act::Folder(p),
                Run::NewSeries => {
                    self.modal = Some(Modal::Name {
                        input: String::new(),
                    });
                    Act::None
                }
            },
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
            Modal::Name { input } => match k.code {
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

    /// A click picks a row, a second click opens it; the wheel moves.
    fn mouse(&mut self, m: MouseEvent) -> Act {
        if self.modal.is_some() {
            return Act::None;
        }
        match m.kind {
            MouseEventKind::ScrollDown => self.go(3),
            MouseEventKind::ScrollUp => self.go(-3),
            MouseEventKind::Down(MouseButton::Left) => {
                let (rect, first) = *self.list_rect.borrow();
                let at = Rect {
                    x: m.column,
                    y: m.row,
                    width: 1,
                    height: 1,
                };
                if rect.intersects(at) {
                    let row = first + usize::from(m.row - rect.y);
                    if row < self.items.len() {
                        let again = self.selected == row
                            && self
                                .clicked
                                .is_some_and(|c| c.elapsed() < Duration::from_millis(500));
                        self.selected = row;
                        self.clicked = Some(Instant::now());
                        if again {
                            return self.open();
                        }
                    }
                }
            }
            _ => {}
        }
        Act::None
    }
}

/// The side pane for a menu line: what the list is and which filters work in it.
fn menu_preview(scope: Scope) -> String {
    let mut t = format!("{}\n\n", scope.describe());
    let how = if scope.sigil().is_empty() {
        "type words".to_owned()
    } else {
        format!("start with {}", scope.sigil())
    };
    t.push_str(&format!("to list this: {how}\n\n"));
    let filters: Vec<&FilterDef> = FILTERS
        .iter()
        .filter(|f| f.scopes.contains(&scope))
        .collect();
    if filters.is_empty() {
        t.push_str("no filters; type words to narrow it\n");
    } else {
        t.push_str("filters that work here:\n");
        for f in filters {
            t.push_str(&format!("{:<9} {}\n", format!("{}:", f.key), f.help));
            t.push_str(&format!("{:<9} e.g. {}\n", "", f.example));
        }
    }
    t.push_str("\nF1 shows everything; Enter puts this in the prompt");
    t
}

// ---------------------------------------------------------------------------------------
// Drawing

impl Browser {
    fn draw(&self, frame: &mut ratatui::Frame) {
        let t = self.started.elapsed();
        // A margin like Home's (two columns, one row), the footer below it.
        let area = frame.area();
        let page = Rect {
            x: area.x + 2,
            y: area.y + 1,
            width: area.width.saturating_sub(4),
            height: area.height.saturating_sub(2),
        };
        let [head, _, input, body, bottom] = Layout::vertical([
            Constraint::Length(4),
            Constraint::Length(1),
            Constraint::Length(3),
            Constraint::Min(3),
            Constraint::Length(1),
        ])
        .areas(page);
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

    fn preview_title(&self) -> &'static str {
        match self.items.get(self.selected) {
            Some(Item::Hit(_)) => "Around the hit",
            Some(Item::Session(_)) => "Session",
            Some(Item::Series(_)) => "Series",
            Some(Item::Command(_)) => "What it does",
            Some(Item::Menu(_)) => "This list",
            None => "",
        }
    }

    fn split(body: Rect) -> [Rect; 2] {
        if body.width >= 110 {
            Layout::horizontal([Constraint::Percentage(58), Constraint::Percentage(42)]).areas(body)
        } else {
            Layout::vertical([Constraint::Percentage(60), Constraint::Percentage(40)]).areas(body)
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

    /// The prompt: the list it is for, its filters as chips, the caret.
    fn draw_input(&self, frame: &mut ratatui::Frame, area: Rect, t: Duration) {
        let q = self.query();
        let mut title = vec![Span::styled(
            format!(" {} ", q.scope.name()),
            Style::new().fg(Color::Black).bg(q.scope.color()).bold(),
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
            Style::new().fg(q.scope.color()).bold(),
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

    fn draw_list(&self, frame: &mut ratatui::Frame, area: Rect, t: Duration) {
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
                            Style::new().fg(Color::Black).bg(m.scope.color()).bold(),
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
    fn draw_popup(&self, frame: &mut ratatui::Frame, list: Rect) {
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

    fn draw_footer(&self, frame: &mut ratatui::Frame, area: Rect, t: Duration) {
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

/// What an item is called (for "actions for ...").
fn item_name(item: &Item) -> String {
    match item {
        Item::Hit(h) => format!("the {} hit in {}", h.kind, short(&h.session)),
        Item::Session(s) => short(&s.name),
        Item::Series(s) => s.slug.clone(),
        Item::Command(c) => c.title.clone(),
        Item::Menu(m) => m.scope.name().to_owned(),
    }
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

/// The prompt with its filters lit.
fn filter_spans(input: &str) -> Vec<Span<'static>> {
    let mut out = Vec::new();
    for (i, tok) in input.split(' ').enumerate() {
        if i > 0 {
            out.push(Span::raw(" "));
        }
        let filter = tok
            .split_once(':')
            .is_some_and(|(k, v)| filter_def(k).is_some() && !v.is_empty());
        out.push(if filter {
            Span::styled(tok.to_owned(), Style::new().fg(Color::Black).bg(INFO))
        } else {
            Span::styled(tok.to_owned(), Style::new().fg(TEXT))
        });
    }
    out
}

/// The words of a search, lowercase.
fn query_words(text: &str) -> Vec<String> {
    text.split_whitespace().map(str::to_lowercase).collect()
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
                !a.is_empty()
                    && a.len() <= 9
                    && a.chars().all(|c| c.is_ascii_lowercase() || c == ':')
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

// ---------------------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    struct Fake {
        asked: Vec<String>,
    }

    fn session(i: u32) -> SessionRow {
        SessionRow {
            name: format!("2026-11-19_ep00{i}"),
            date: "2026-11-19".into(),
            series: "idd".into(),
            status: "posted".into(),
            length: "1:00:00".into(),
            steps: "post".into(),
            title: "t".into(),
            rehearse: false,
            path: "p".into(),
        }
    }

    fn command(title: &str, run: Run) -> Item {
        Item::Command(CommandRow {
            title: title.into(),
            detail: String::new(),
            run,
        })
    }

    impl Backend for Fake {
        fn search(
            &mut self,
            q: &Query,
            deep: bool,
            target: Option<&Item>,
        ) -> Result<Outcome, String> {
            self.asked.push(format!(
                "{:?}|{}|{:?}|{}|{}",
                q.scope,
                q.text,
                q.filters,
                deep,
                target.is_some()
            ));
            let items = match q.scope {
                Scope::Everything | Scope::Sessions if q.text.is_empty() => {
                    vec![Item::Session(session(1)), Item::Session(session(2))]
                }
                Scope::Everything => (0..3)
                    .map(|i| {
                        Item::Hit(Row {
                            kind: "chat".into(),
                            session: "2026-11-19_ep001".into(),
                            when: format!("0:0{i}:00"),
                            who: String::new(),
                            text: format!("{} {i}", q.text),
                            how: String::new(),
                        })
                    })
                    .collect(),
                Scope::Sessions => vec![Item::Session(session(1))],
                Scope::Series => vec![Item::Series(SeriesRow {
                    slug: "idd".into(),
                    name: "IDD".into(),
                    episodes: 2,
                    length: "2:00:00".into(),
                    next: 3,
                    current: true,
                })],
                Scope::Actions => vec![
                    command("Read the description", Run::Page("description".into())),
                    command("Run post", Run::External(vec!["post".into(), "x".into()])),
                    command("Delete", Run::Ask(Action::DeleteSession("x".into()))),
                ],
            };
            Ok(Outcome {
                items,
                notes: vec![],
            })
        }
        fn preview(&mut self, item: &Item) -> String {
            format!("preview of {}", item_name(item))
        }
        fn page(&mut self, _: &Item, what: &str) -> Result<String, String> {
            Ok(what.to_owned())
        }
        fn values(&mut self, key: &str, prefix: &str) -> Vec<Suggestion> {
            if key == "series" {
                ["idd", "rdd"]
                    .iter()
                    .filter(|s| s.starts_with(prefix))
                    .map(|s| Suggestion {
                        value: (*s).into(),
                        detail: "3 episodes".into(),
                    })
                    .collect()
            } else {
                vec![]
            }
        }
        fn totals(&mut self) -> Totals {
            Totals {
                episodes: 2,
                series: 1,
                next: Some(("IDD".into(), 3)),
            }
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

    fn browser() -> (Browser, Fake) {
        let mut f = Fake { asked: vec![] };
        let mut b = Browser::new("");
        b.refresh(&mut f, false);
        (b, f)
    }

    fn press(b: &mut Browser, f: &mut Fake, code: KeyCode) -> Act {
        key(b, f, code, KeyModifiers::NONE)
    }

    fn key(b: &mut Browser, f: &mut Fake, code: KeyCode, mods: KeyModifiers) -> Act {
        let act = b.key(KeyEvent::new(code, mods));
        if b.dirty {
            b.dirty = false;
            b.refresh(f, false);
        }
        act
    }

    fn type_text(b: &mut Browser, f: &mut Fake, text: &str) {
        for c in text.chars() {
            press(b, f, KeyCode::Char(c));
        }
    }

    #[test]
    fn the_prompt_is_parsed_into_list_filters_and_words() {
        let q = parse("kind:chat,question since:2w borrow checker");
        assert_eq!(
            (q.scope, q.text.as_str()),
            (Scope::Everything, "borrow checker")
        );
        assert_eq!(q.filter("kind"), Some("chat,question"));
        assert_eq!(q.filter("since"), Some("2w"));
        let q = parse("@ status:posted steps:none ep");
        assert_eq!(
            (q.scope, q.text.as_str(), q.filters.len()),
            (Scope::Sessions, "ep", 2)
        );
        assert_eq!(parse("#rdd").scope, Scope::Series);
        assert_eq!(parse("> del").scope, Scope::Actions);
        // Not a filter: an unknown key, or no value yet.
        assert_eq!(
            parse("http://x.com nope:1 kind:").text,
            "http://x.com nope:1 kind:"
        );
    }

    #[test]
    fn an_empty_prompt_shows_the_lists_and_the_newest_sessions() {
        let (mut b, mut f) = browser();
        assert!(matches!(b.items[0], Item::Menu(_)));
        assert_eq!(
            b.items
                .iter()
                .filter(|i| matches!(i, Item::Menu(_)))
                .count(),
            4
        );
        assert!(matches!(b.items[4], Item::Session(_)));
        b.update_preview(&mut f);
        assert!(b.preview.contains("filters that work here"));
        // Picking "@ sessions" puts the sigil in the prompt.
        press(&mut b, &mut f, KeyCode::Down);
        press(&mut b, &mut f, KeyCode::Enter);
        assert_eq!(b.input, "@");
        assert_eq!(b.query().scope, Scope::Sessions);
    }

    #[test]
    fn completion_offers_filters_then_values_and_tab_takes_them() {
        let (mut b, mut f) = browser();
        type_text(&mut b, &mut f, "ser");
        assert_eq!(
            b.popup.iter().map(|s| s.token.as_str()).collect::<Vec<_>>(),
            ["series:"]
        );
        press(&mut b, &mut f, KeyCode::Tab);
        assert_eq!(b.input, "series:");
        // Values come from the backend.
        assert_eq!(b.popup.len(), 2);
        type_text(&mut b, &mut f, "r");
        assert_eq!(b.popup.len(), 1);
        press(&mut b, &mut f, KeyCode::Tab);
        assert_eq!(b.input, "series:rdd ");
        assert!(b.popup.is_empty());
        // Kinds are a comma list: the last piece completes.
        type_text(&mut b, &mut f, "kind:chat,sp");
        assert_eq!(b.popup[0].token, "kind:chat,spoken");
        press(&mut b, &mut f, KeyCode::Down);
        press(&mut b, &mut f, KeyCode::Enter);
        assert_eq!(b.input, "series:rdd kind:chat,spoken ");
        // Filters that do not belong to the list are not offered: status is for sessions.
        let (mut b, mut f) = browser();
        type_text(&mut b, &mut f, "stat");
        assert!(b.popup.is_empty());
        let (mut b, mut f) = browser();
        type_text(&mut b, &mut f, "@stat");
        assert_eq!(b.popup[0].token, "status:");
    }

    #[test]
    fn esc_closes_completions_then_clears_then_quits() {
        let (mut b, mut f) = browser();
        type_text(&mut b, &mut f, "ser");
        assert!(matches!(press(&mut b, &mut f, KeyCode::Esc), Act::None));
        assert!(b.popup_off && !b.input.is_empty());
        assert!(matches!(press(&mut b, &mut f, KeyCode::Esc), Act::None));
        assert!(b.input.is_empty());
        assert!(matches!(press(&mut b, &mut f, KeyCode::Esc), Act::Quit));
    }

    #[test]
    fn enter_opens_hits_and_sessions_and_uses_a_series() {
        let (mut b, mut f) = browser();
        type_text(&mut b, &mut f, "hello");
        assert!(matches!(b.items[0], Item::Hit(_)));
        assert!(
            matches!(press(&mut b, &mut f, KeyCode::Enter), Act::Page { ref what, .. } if what == "hit")
        );
        let (mut b, mut f) = browser();
        type_text(&mut b, &mut f, "@");
        assert!(
            matches!(press(&mut b, &mut f, KeyCode::Enter), Act::Page { ref what, .. } if what == "description")
        );
        let (mut b, mut f) = browser();
        type_text(&mut b, &mut f, "#");
        assert!(matches!(
            press(&mut b, &mut f, KeyCode::Enter),
            Act::Do(Action::UseSeries(_))
        ));
    }

    #[test]
    fn ctrl_o_lists_the_actions_for_the_selected_item() {
        let (mut b, mut f) = browser();
        type_text(&mut b, &mut f, "hello");
        assert!(matches!(
            key(&mut b, &mut f, KeyCode::Char('o'), KeyModifiers::CONTROL),
            Act::None
        ));
        assert_eq!(b.query().scope, Scope::Actions);
        assert!(
            f.asked.last().unwrap().ends_with("|true"),
            "the actions are asked for the target"
        );
        assert!(
            matches!(press(&mut b, &mut f, KeyCode::Enter), Act::Page { ref what, .. } if what == "description")
        );
        press(&mut b, &mut f, KeyCode::Down);
        assert!(
            matches!(press(&mut b, &mut f, KeyCode::Enter), Act::External(ref a) if a[0] == "post")
        );
        press(&mut b, &mut f, KeyCode::Down);
        let Act::Warn(a) = press(&mut b, &mut f, KeyCode::Enter) else {
            panic!("delete asks first")
        };
        assert_eq!(a, Action::DeleteSession("x".into()));
        b.modal = Some(Modal::Confirm {
            text: String::new(),
            action: a,
            need: None,
            typed: String::new(),
        });
        assert!(matches!(
            press(&mut b, &mut f, KeyCode::Char('y')),
            Act::Do(Action::DeleteSession(_))
        ));
    }

    #[test]
    fn typing_a_sigil_makes_the_selected_item_the_target() {
        let (mut b, mut f) = browser();
        type_text(&mut b, &mut f, "@");
        type_text(&mut b, &mut f, "x");
        let mut f2 = Fake { asked: vec![] };
        b.input = ">".into();
        b.refresh(&mut f2, false);
        assert!(matches!(b.target, Some(Item::Session(_))));
    }

    #[test]
    fn pruning_a_series_needs_its_name_typed() {
        let (mut b, mut f) = browser();
        b.modal = Some(Modal::Confirm {
            text: String::new(),
            action: Action::PruneSeries {
                slug: "idd".into(),
                drop: false,
            },
            need: Some("idd".into()),
            typed: String::new(),
        });
        for c in "id".chars() {
            press(&mut b, &mut f, KeyCode::Char(c));
        }
        assert!(
            matches!(press(&mut b, &mut f, KeyCode::Enter), Act::None),
            "not yet"
        );
        press(&mut b, &mut f, KeyCode::Char('d'));
        assert!(matches!(
            press(&mut b, &mut f, KeyCode::Enter),
            Act::Do(Action::PruneSeries { drop: false, .. })
        ));
    }

    /// Draws on a fake screen and reads it back as text.
    fn screen(b: &Browser) -> String {
        use ratatui::Terminal;
        use ratatui::backend::TestBackend;
        let mut terminal = Terminal::new(TestBackend::new(130, 30)).unwrap();
        terminal.draw(|f| b.draw(f)).unwrap();
        let buf = terminal.backend().buffer().clone();
        (0..buf.area.height)
            .map(|y| {
                (0..buf.area.width)
                    .map(|x| buf[(x, y)].symbol())
                    .collect::<String>()
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    #[test]
    fn the_screens_draw() {
        let (mut b, mut f) = browser();
        b.totals = f.totals();
        b.update_preview(&mut f);
        let home = screen(&b);
        assert!(
            home.contains("everything")
                && home.contains("@")
                && home.contains("filters that work here")
        );
        type_text(&mut b, &mut f, "kind:chat hello se");
        b.update_preview(&mut f);
        let typing = screen(&b);
        assert!(
            typing.contains("chat") && typing.contains("complete") && typing.contains("series:")
        );
        let (mut b2, mut f2) = browser();
        type_text(&mut b2, &mut f2, "@");
        b2.update_preview(&mut f2);
        assert!(screen(&b2).contains("posted"));
        if std::env::var_os("BROWSE_DUMP").is_some() {
            println!("{home}\n{typing}\n{}", screen(&b2));
        }
    }
}
