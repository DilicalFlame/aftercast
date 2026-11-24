//! A small `less`: shows text full screen, scrolls, searches. Used by
//! `aftercast template preview`.
//!
//! Keys: j k Down Up Enter (line), Space f PgDn / b PgUp (page), d u (half page), g Home /
//! G End (top / bottom), `/` search forward, `?` search backward, n N (next / previous
//! match), h (help), q Esc (quit). Lowercase searches ignore case; a capital makes it exact.

use std::io;
use std::time::Duration;

use ratatui::DefaultTerminal;
use ratatui::crossterm::event::{self, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use ratatui::layout::{Constraint, Layout};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;
use unicode_width::UnicodeWidthChar;

/// Shows `text` until the user quits. `title` is shown in the status line.
pub fn run(title: &str, text: &str) -> io::Result<()> {
    let mut terminal = ratatui::init();
    let result = show(&mut terminal, title, text);
    ratatui::restore();
    result
}

/// The pager inside a terminal that is already set up.
pub fn show(terminal: &mut DefaultTerminal, title: &str, text: &str) -> io::Result<()> {
    let mut pager = Pager::new(text);
    loop {
        let size = terminal.size()?;
        pager.resize(size.width, size.height.saturating_sub(1));
        terminal.draw(|frame| pager.draw(frame, title))?;
        if !event::poll(Duration::from_millis(250))? {
            continue;
        }
        match event::read()? {
            Event::Key(k) if k.kind != KeyEventKind::Release => {
                if pager.key(k) {
                    return Ok(());
                }
            }
            _ => {}
        }
    }
}

/// What the keys changed; pure so that it can be tested.
pub struct Pager {
    source: Vec<String>,
    /// The text wrapped to the width: `(source line, row text)`.
    rows: Vec<(usize, String)>,
    width: u16,
    height: u16,
    top: usize,
    /// The row of the last match (the top row clamps at the end, a match may be below it).
    cur: usize,
    /// The last search: text, and whether it went forward.
    query: Option<(String, bool)>,
    /// Typing a search: its direction and the text so far.
    prompt: Option<(bool, String)>,
    help: bool,
    notice: String,
}

impl Pager {
    pub fn new(text: &str) -> Self {
        let mut p = Self {
            source: text.lines().map(|l| l.replace('\t', "    ")).collect(),
            rows: Vec::new(),
            width: 0,
            height: 1,
            top: 0,
            cur: 0,
            query: None,
            prompt: None,
            help: false,
            notice: String::new(),
        };
        p.resize(80, 24);
        p
    }

    /// Wraps again for a new size, keeping the same source line at the top.
    pub fn resize(&mut self, width: u16, height: u16) {
        self.height = height.max(1);
        if width == self.width && !self.rows.is_empty() {
            return;
        }
        let at = self.rows.get(self.top).map_or(0, |r| r.0);
        self.width = width.max(1);
        self.rows = self
            .source
            .iter()
            .enumerate()
            .flat_map(|(i, l)| {
                wrap(l, usize::from(self.width))
                    .into_iter()
                    .map(move |r| (i, r))
            })
            .collect();
        self.top = self.rows.iter().position(|r| r.0 >= at).unwrap_or(0);
        self.clamp();
    }

    fn max_top(&self) -> usize {
        self.rows.len().saturating_sub(usize::from(self.height))
    }

    fn clamp(&mut self) {
        self.top = self.top.min(self.max_top());
    }

    fn scroll(&mut self, by: isize) {
        self.top = self.top.saturating_add_signed(by);
        self.clamp();
    }

    fn matches(&self, row: &str, query: &str) -> bool {
        if query.chars().any(char::is_uppercase) {
            row.contains(query)
        } else {
            row.to_lowercase().contains(query)
        }
    }

    /// Moves to the next row matching the last search, in its direction (`reverse` flips it).
    fn search_next(&mut self, reverse: bool) {
        let Some((q, forward)) = self.query.clone() else {
            self.notice = "no search yet: / or ?".into();
            return;
        };
        let forward = forward != reverse;
        let n = self.rows.len();
        let found = (1..=n).find_map(|d| {
            let i = if forward {
                (self.cur + d) % n
            } else {
                (self.cur + n - d % n) % n
            };
            self.matches(&self.rows[i].1, &q).then_some((i, d))
        });
        match found {
            Some((i, d)) => {
                let wrapped = if forward {
                    self.cur + d >= n
                } else {
                    d > self.cur
                };
                self.cur = i;
                self.top = i;
                self.clamp();
                self.notice = if wrapped {
                    "search wrapped".into()
                } else {
                    String::new()
                };
            }
            None => self.notice = format!("not found: {q}"),
        }
    }

    /// Handles a key; true means quit.
    pub fn key(&mut self, k: KeyEvent) -> bool {
        if let Some((forward, text)) = &mut self.prompt {
            match k.code {
                KeyCode::Enter => {
                    let (forward, text) = (*forward, text.clone());
                    self.prompt = None;
                    if !text.is_empty() {
                        self.query = Some((text, forward));
                    }
                    // A match on screen counts: start just above (below) the top row.
                    let orig = self.top;
                    self.cur = if forward {
                        orig.saturating_sub(1)
                    } else {
                        orig + 1
                    };
                    self.search_next(false);
                    if self.notice.starts_with("not found") {
                        self.top = orig;
                        self.cur = orig;
                    }
                }
                KeyCode::Esc => self.prompt = None,
                KeyCode::Backspace => {
                    if text.pop().is_none() {
                        self.prompt = None;
                    }
                }
                KeyCode::Char(c) => text.push(c),
                _ => {}
            }
            return false;
        }
        if self.help {
            self.help = false;
            return false;
        }
        self.notice.clear();
        let page = (self.height as isize).saturating_sub(1).max(1);
        let half = ((self.height as isize) / 2).max(1);
        let ctrl = k.modifiers.contains(KeyModifiers::CONTROL);
        match k.code {
            KeyCode::Char('q') | KeyCode::Esc => return true,
            KeyCode::Char('c') if ctrl => return true,
            KeyCode::Char('j') | KeyCode::Down | KeyCode::Enter => self.scroll(1),
            KeyCode::Char('k') | KeyCode::Up => self.scroll(-1),
            KeyCode::Char(' ' | 'f') | KeyCode::PageDown => self.scroll(page),
            KeyCode::Char('b') | KeyCode::PageUp => self.scroll(-page),
            KeyCode::Char('d') => self.scroll(half),
            KeyCode::Char('u') => self.scroll(-half),
            KeyCode::Char('g') | KeyCode::Home => self.top = 0,
            KeyCode::Char('G') | KeyCode::End => self.top = self.max_top(),
            KeyCode::Char('/') => self.prompt = Some((true, String::new())),
            KeyCode::Char('?') => self.prompt = Some((false, String::new())),
            KeyCode::Char('n') => self.search_next(false),
            KeyCode::Char('N') => self.search_next(true),
            KeyCode::Char('h') => self.help = true,
            _ => {}
        }
        if !matches!(k.code, KeyCode::Char('n' | 'N')) {
            self.cur = self.top;
        }
        false
    }

    fn draw(&self, frame: &mut ratatui::Frame, title: &str) {
        let [body, bar] =
            Layout::vertical([Constraint::Min(1), Constraint::Length(1)]).areas(frame.area());
        if self.help {
            let help = [
                "j k Enter Down Up    one line",
                "Space f PgDn / b PgUp  one page",
                "d / u                half a page",
                "g Home / G End       top / bottom",
                "/ text   ? text      search forward / backward (Enter to run)",
                "n / N                next / previous match",
                "q Esc                quit",
                "",
                "press any key",
            ];
            frame.render_widget(Paragraph::new(help.join("\n")), body);
        } else {
            let query = self.query.as_ref().map(|(q, _)| q.as_str());
            let lines: Vec<Line> = self
                .rows
                .iter()
                .skip(self.top)
                .take(usize::from(body.height))
                .map(|(_, row)| highlight(row, query))
                .collect();
            frame.render_widget(Paragraph::new(lines), body);
        }
        let last = (self.top + usize::from(self.height)).min(self.rows.len());
        let percent = if self.rows.is_empty() {
            100
        } else {
            last * 100 / self.rows.len()
        };
        let status = match &self.prompt {
            Some((forward, text)) => format!("{}{text}", if *forward { "/" } else { "?" }),
            None => format!(
                "{title}  lines {}-{last}/{}  {percent}%  {}  (h help, q quit)",
                (self.top + 1).min(last.max(1)),
                self.rows.len(),
                self.notice
            ),
        };
        frame.render_widget(
            Paragraph::new(status).style(Style::new().add_modifier(Modifier::REVERSED)),
            bar,
        );
    }
}

/// The row with every match of `query` marked.
fn highlight<'a>(row: &'a str, query: Option<&str>) -> Line<'a> {
    let Some(q) = query.filter(|q| !q.is_empty()) else {
        return Line::raw(row);
    };
    let exact = q.chars().any(char::is_uppercase);
    let hay: String = if exact {
        row.to_owned()
    } else {
        row.to_lowercase()
    };
    // Lowercasing can change byte lengths for a few letters; then show the row plain.
    if hay.len() != row.len() {
        return Line::raw(row);
    }
    let mut spans = Vec::new();
    let mut at = 0;
    while let Some(i) = hay[at..].find(q) {
        let (a, b) = (at + i, at + i + q.len());
        if a > at {
            spans.push(Span::raw(&row[at..a]));
        }
        spans.push(Span::styled(
            &row[a..b],
            Style::new().add_modifier(Modifier::REVERSED | Modifier::BOLD),
        ));
        at = b;
    }
    spans.push(Span::raw(&row[at..]));
    Line::from(spans)
}

/// Cuts `line` into rows of at most `width` columns (an empty line is one empty row).
pub fn wrap(line: &str, width: usize) -> Vec<String> {
    let mut rows = vec![String::new()];
    let mut used = 0;
    for c in line.chars() {
        let w = c.width().unwrap_or(0);
        if used + w > width && used > 0 {
            rows.push(String::new());
            used = 0;
        }
        rows.last_mut().expect("has a row").push(c);
        used += w;
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(c: KeyCode) -> KeyEvent {
        KeyEvent::new(c, KeyModifiers::NONE)
    }

    fn type_search(p: &mut Pager, forward: bool, text: &str) {
        p.key(key(KeyCode::Char(if forward { '/' } else { '?' })));
        for c in text.chars() {
            p.key(key(KeyCode::Char(c)));
        }
        p.key(key(KeyCode::Enter));
    }

    #[test]
    fn wraps_scrolls_and_searches() {
        assert_eq!(wrap("abcdef", 4), ["abcd", "ef"]);
        assert_eq!(wrap("", 4), [""]);

        let text: String = (0..100).map(|i| format!("line {i}\n")).collect();
        let mut p = Pager::new(&text);
        p.resize(40, 10);
        assert_eq!(p.top, 0);
        p.key(key(KeyCode::Char('j')));
        assert_eq!(p.top, 1);
        p.key(key(KeyCode::Char(' ')));
        assert_eq!(p.top, 10);
        p.key(key(KeyCode::Char('G')));
        assert_eq!(p.top, 90);
        p.key(key(KeyCode::Char('j')));
        assert_eq!(p.top, 90, "never past the end");
        p.key(key(KeyCode::Char('g')));
        assert_eq!(p.top, 0);

        type_search(&mut p, true, "line 42");
        assert_eq!(p.top, 42);
        type_search(&mut p, true, "LINE 7");
        assert_eq!(p.notice, "not found: LINE 7", "a capital makes it exact");
        type_search(&mut p, true, "line 5");
        assert_eq!(p.top, 50);
        p.key(key(KeyCode::Char('n')));
        assert_eq!(p.top, 51);
        p.key(key(KeyCode::Char('N')));
        assert_eq!(p.top, 50);
        type_search(&mut p, false, "line 3");
        assert_eq!(p.top, 39);
        assert!(p.key(key(KeyCode::Char('q'))));
    }
}
