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

mod draw;
mod rows;

use rows::*;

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

use aftercast::browse::*;

use crate::pager;
use crate::theme::{
    ACCENT, ACCENT_DIM, BORDER, FAINT, INFO, MUTED, OK, SELECTED, TEXT, UserColors, WARN, hint,
    mix, pulse,
};

/// The colour a list goes by.
fn color(scope: Scope) -> Color {
    match scope {
        Scope::Everything => ACCENT,
        Scope::Sessions => INFO,
        Scope::Series => OK,
        Scope::Actions => WARN,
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

// ---------------------------------------------------------------------------------------
// Drawing

impl Browser {}

// ---------------------------------------------------------------------------------------

#[cfg(test)]
mod tests;
