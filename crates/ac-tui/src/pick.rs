//! A one-question picker for the terminal, drawn in place under the prompt (no full screen):
//! type to search, Up and Down to move, Tab to complete, Enter to choose, Esc to cancel.

use std::io;

use ratatui::backend::CrosstermBackend;
use ratatui::crossterm::event::{self, Event, KeyCode, KeyEventKind, KeyModifiers};
use ratatui::crossterm::terminal::{disable_raw_mode, enable_raw_mode};
use ratatui::layout::Position;
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;
use ratatui::{Frame, Terminal, TerminalOptions, Viewport};

use crate::theme::{ACCENT, MUTED, TEXT};

/// Rows of choices shown at once.
const ROWS: usize = 8;

/// Asks `prompt` with `items` as (name, detail) pairs, the first one selected. Returns the
/// chosen item's index, or `None` on Esc or Ctrl+C.
pub fn pick(prompt: &str, items: &[(String, String)]) -> io::Result<Option<usize>> {
    let rows = items.len().clamp(1, ROWS);
    let mut term = Terminal::with_options(
        CrosstermBackend::new(io::stdout()),
        TerminalOptions {
            viewport: Viewport::Inline(rows as u16 + 1),
        },
    )?;
    enable_raw_mode()?;
    let result = run(&mut term, prompt, items, rows);
    // Leave only the answer on screen, with the cursor on the line under it.
    let answer = match result {
        Ok(Some(i)) => items[i].0.clone(),
        _ => String::new(),
    };
    let mut top = 0;
    let _ = term.draw(|f| {
        top = f.area().y;
        let line = Line::from(vec![
            Span::styled(format!("{prompt} "), Style::new().fg(MUTED)),
            Span::styled(answer, Style::new().fg(TEXT).add_modifier(Modifier::BOLD)),
        ]);
        f.render_widget(Paragraph::new(line), f.area());
    });
    let _ = term.set_cursor_position(Position::new(0, top + 1));
    let _ = term.show_cursor();
    disable_raw_mode()?;
    result
}

fn run(
    term: &mut Terminal<CrosstermBackend<io::Stdout>>,
    prompt: &str,
    items: &[(String, String)],
    rows: usize,
) -> io::Result<Option<usize>> {
    let mut query = String::new();
    let mut sel = 0;
    loop {
        let shown = filter(&query, items);
        sel = sel.min(shown.len().saturating_sub(1));
        term.draw(|f| draw(f, prompt, &query, items, &shown, sel, rows))?;
        let Event::Key(k) = event::read()? else {
            continue;
        };
        if k.kind == KeyEventKind::Release {
            continue;
        }
        match k.code {
            KeyCode::Esc => return Ok(None),
            KeyCode::Char('c') if k.modifiers.contains(KeyModifiers::CONTROL) => return Ok(None),
            KeyCode::Enter => {
                if let Some(&i) = shown.get(sel) {
                    return Ok(Some(i));
                }
            }
            KeyCode::Up => sel = sel.saturating_sub(1),
            KeyCode::Down => sel += 1,
            KeyCode::Tab => {
                if let Some(&i) = shown.get(sel) {
                    query = items[i].0.clone();
                    sel = 0;
                }
            }
            KeyCode::Backspace => {
                query.pop();
                sel = 0;
            }
            KeyCode::Char(c) => {
                query.push(c);
                sel = 0;
            }
            _ => {}
        }
    }
}

fn draw(
    f: &mut Frame,
    prompt: &str,
    query: &str,
    items: &[(String, String)],
    shown: &[usize],
    sel: usize,
    rows: usize,
) {
    let area = f.area();
    let hint = if query.is_empty() {
        "  type to search, Tab completes, Enter picks, Esc cancels"
    } else {
        ""
    };
    let mut lines = vec![Line::from(vec![
        Span::styled(format!("{prompt} "), Style::new().fg(ACCENT)),
        Span::styled(query.to_owned(), Style::new().fg(TEXT)),
        Span::styled(hint, Style::new().fg(MUTED)),
    ])];
    let first = sel.saturating_sub(rows - 1);
    for (row, &i) in shown.iter().enumerate().skip(first).take(rows) {
        let (name, detail) = &items[i];
        let on = row == sel;
        let style = if on {
            Style::new().fg(ACCENT).add_modifier(Modifier::BOLD)
        } else {
            Style::new().fg(TEXT)
        };
        lines.push(Line::from(vec![
            Span::styled(if on { "> " } else { "  " }, style),
            Span::styled(name.clone(), style),
            Span::styled(format!("  {detail}"), Style::new().fg(MUTED)),
        ]));
    }
    if shown.is_empty() {
        lines.push(Line::styled("  no match", Style::new().fg(MUTED)));
    }
    f.render_widget(Paragraph::new(lines), area);
    let x = prompt.chars().count() + 1 + query.chars().count();
    f.set_cursor_position(Position::new(area.x + x as u16, area.y));
}

/// The items matching `query`, best first: a word starting with it, then containing it,
/// then its letters in order. Case does not matter; ties keep the items' order.
fn filter(query: &str, items: &[(String, String)]) -> Vec<usize> {
    let q = query.trim().to_lowercase();
    let mut ranked: Vec<(u8, usize)> = items
        .iter()
        .enumerate()
        .filter_map(|(i, (name, detail))| {
            let hay = format!("{name} {detail}").to_lowercase();
            let rank = if q.is_empty()
                || hay
                    .split(|c: char| !c.is_alphanumeric())
                    .any(|w| w.starts_with(&q))
            {
                0
            } else if hay.contains(&q) {
                1
            } else {
                let mut letters = hay.chars();
                if !q.chars().all(|c| letters.any(|h| h == c)) {
                    return None;
                }
                2
            };
            Some((rank, i))
        })
        .collect();
    ranked.sort_by_key(|&(rank, _)| rank);
    ranked.into_iter().map(|(_, i)| i).collect()
}

#[cfg(test)]
mod tests {
    use super::filter;

    #[test]
    fn filter_ranks_word_starts_then_substrings_then_letters() {
        let items: Vec<(String, String)> = [
            ("Main", "idd, next #4"),
            ("Rust Deep Dives", "rdd, next #12"),
            ("Trusty Tools", "tt, next #2"),
        ]
        .map(|(a, b)| (a.to_owned(), b.to_owned()))
        .to_vec();
        assert_eq!(filter("", &items), [0, 1, 2]);
        assert_eq!(filter("RDD", &items), [1]);
        assert_eq!(filter("rust", &items), [1, 2]);
        assert_eq!(filter("ust", &items), [1, 2]);
        assert_eq!(filter("rdv", &items), [1]);
        assert!(filter("zzz", &items).is_empty());
    }
}
