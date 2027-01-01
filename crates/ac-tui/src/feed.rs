//! Rows of text: a list that follows its end, lines cut and wrapped to a width.

use super::*;

/// Scroll state of a feed that grows at the bottom (chat, event log), kept by entry id
/// so new entries arriving while you read back do not move the cursor or the view.
#[derive(Debug, Default)]
pub(super) struct Feed {
    /// The entry under the cursor; `None` follows the newest.
    pub(super) cursor: Option<String>,
    /// The last entry on screen while reading back.
    pub(super) last: Option<String>,
}

impl Feed {
    pub(super) fn position(id: &Option<String>, ids: &[&str]) -> Option<usize> {
        let id = id.as_deref()?;
        ids.iter().position(|i| *i == id)
    }

    /// Moves the cursor; reaching the newest entry follows the feed again.
    pub(super) fn step(&mut self, delta: isize, ids: &[&str]) {
        let Some(newest) = ids.len().checked_sub(1) else {
            return;
        };
        let current = Self::position(&self.cursor, ids).unwrap_or(newest);
        let next = current.saturating_add_signed(delta).min(newest);
        self.cursor = (next < newest).then(|| ids[next].to_owned());
    }

    /// Rows to draw and how many entries are newer than the cursor. The view only moves
    /// when the cursor would leave it, like an editor: `j/k` move the highlight, and the
    /// lines scroll once it reaches an edge. The cursor line opens in full when focused.
    pub(super) fn layout(
        &mut self,
        ids: &[&str],
        make: impl Fn(usize) -> (Line<'static>, usize),
        focused: bool,
        wrap_all: bool,
        (width, height): (usize, usize),
    ) -> (Vec<Line<'static>>, usize) {
        let len = ids.len();
        if len == 0 || height == 0 {
            return (Vec::new(), 0);
        }
        // A cursor whose entry left the buffer falls back to the oldest one kept.
        let cursor = match &self.cursor {
            None => len - 1,
            Some(_) => Self::position(&self.cursor, ids).unwrap_or(0),
        };
        let open = focused.then_some(cursor);
        let rows_of = |i: usize| {
            if wrap_all || open == Some(i) {
                let (line, indent) = make(i);
                wrap(line, width, indent).len()
            } else {
                1
            }
        };
        let mut end = match &self.cursor {
            None => len,
            Some(_) => Self::position(&self.last, ids).map_or(len, |p| p + 1),
        };
        end = end.clamp(cursor + 1, len);
        // Scroll up just enough to keep the cursor's rows on screen.
        while end > cursor + 1 && (cursor..end).map(rows_of).sum::<usize>() > height {
            end -= 1;
        }
        self.last = self.cursor.as_ref().map(|_| ids[end - 1].to_owned());
        let start = end.saturating_sub(height);
        let entries = (start..end).map(make).collect();
        let rows = feed_rows(entries, open.map(|o| o - start), wrap_all, width, height);
        (rows, len - 1 - cursor)
    }
}

/// Content width and height inside a pane's border.
pub(super) fn inner(area: Rect) -> (usize, usize) {
    (
        area.width.saturating_sub(2) as usize,
        area.height.saturating_sub(2) as usize,
    )
}

/// `↓ 5 newer` in a pane title while it is scrolled back.
pub(super) fn scrolled_hint(scroll: usize) -> Vec<Span<'static>> {
    if scroll == 0 {
        return Vec::new();
    }
    vec![Span::styled(
        format!("↓ {scroll} newer · G jumps back "),
        Style::new().fg(WARN),
    )]
}

/// Rows for a feed that grows at the bottom (chat, event log). Every entry keeps to one
/// line, ending in `…` when cut, except `open`, the reading cursor: it is highlighted and
/// wrapped in full, continuation rows indented to where its text starts, so a long
/// message reads as a block under its author.
pub(super) fn feed_rows(
    entries: Vec<(Line<'static>, usize)>,
    open: Option<usize>,
    wrap_all: bool,
    width: usize,
    height: usize,
) -> Vec<Line<'static>> {
    let mut rows = VecDeque::new();
    for (i, (line, indent)) in entries.into_iter().enumerate().rev() {
        if rows.len() >= height {
            break;
        }
        if Some(i) == open {
            for mut row in wrap(line, width, indent).into_iter().rev() {
                let pad = width.saturating_sub(row.width());
                row.spans.push(Span::raw(" ".repeat(pad)));
                rows.push_front(row.style(Style::new().bg(SELECTED)));
            }
        } else if wrap_all {
            for row in wrap(line, width, indent).into_iter().rev() {
                rows.push_front(row);
            }
        } else {
            rows.push_front(truncate(line, width));
        }
    }
    let excess = rows.len().saturating_sub(height);
    rows.into_iter().skip(excess).collect()
}

/// A line as one styled cell per character.
pub(super) fn cells(line: Line<'static>) -> Vec<(char, Style)> {
    let base = line.style;
    line.spans
        .into_iter()
        .flat_map(|s| {
            let style = base.patch(s.style);
            s.content
                .chars()
                .map(move |c| (c, style))
                .collect::<Vec<_>>()
        })
        .collect()
}

pub(super) fn line_of(cells: &[(char, Style)]) -> Line<'static> {
    let mut spans: Vec<Span> = Vec::new();
    for &(c, style) in cells {
        match spans.last_mut() {
            Some(last) if last.style == style => last.content.to_mut().push(c),
            _ => spans.push(Span::styled(c.to_string(), style)),
        }
    }
    Line::from(spans)
}

pub(super) fn char_width(c: char) -> usize {
    unicode_width::UnicodeWidthChar::width(c).unwrap_or(0)
}

/// `line` cut to `width` cells, ending in `…` when anything was cut.
pub(super) fn truncate(line: Line<'static>, width: usize) -> Line<'static> {
    if line.width() <= width || width == 0 {
        return line;
    }
    let mut kept = Vec::new();
    let mut used = 0;
    for cell in cells(line) {
        let w = char_width(cell.0);
        if used + w > width - 1 {
            break;
        }
        used += w;
        kept.push(cell);
    }
    let style = kept.last().map_or(Style::new(), |c| c.1);
    kept.push(('…', style.fg(MUTED)));
    line_of(&kept)
}

/// `line` wrapped into rows of `width` cells, breaking after a space where one is in
/// reach; continuation rows start with `indent` spaces.
pub(super) fn wrap(line: Line<'static>, width: usize, indent: usize) -> Vec<Line<'static>> {
    if width == 0 {
        return vec![line];
    }
    // A hanging indent wider than half the row would leave too little room for text.
    let indent = if indent * 2 > width { 0 } else { indent };
    let mut rows = Vec::new();
    let mut row: Vec<(char, Style)> = Vec::new();
    let mut used = 0;
    let mut start = 0; // where this row's text begins (after the indent)
    for cell in cells(line) {
        let w = char_width(cell.0);
        if used + w > width && row.len() > start {
            // Break at the space that overflows, else after the last space in the row.
            let carry = match row[start..].iter().rposition(|c| c.0 == ' ') {
                Some(i) if i > 0 && cell.0 != ' ' => row.split_off(start + i + 1),
                _ => Vec::new(),
            };
            rows.push(line_of(&row));
            row = vec![(' ', Style::new()); indent];
            start = indent;
            used = indent + carry.iter().map(|c| char_width(c.0)).sum::<usize>();
            row.extend(carry);
        }
        if cell.0 == ' ' && row.len() == start && !rows.is_empty() {
            continue; // no leading space on a continuation row
        }
        used += w;
        row.push(cell);
    }
    rows.push(line_of(&row));
    rows
}

/// Gray hint text for a pane with nothing in it yet.
pub(super) fn empty_state<'a>(lines: &[&str]) -> Paragraph<'a> {
    let lines: Vec<Line> = lines
        .iter()
        .map(|l| Line::styled(format!(" {l}"), Style::new().fg(FAINT).italic()))
        .collect();
    Paragraph::new(lines).wrap(Wrap { trim: false })
}
