//! Words of a row: chips, marks where the search met, lines cut to a width.

use super::*;

/// The side pane for a menu line: what the list is and which filters work in it.
pub(super) fn menu_preview(scope: Scope) -> String {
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

/// What an item is called (for "actions for ...").
pub(super) fn item_name(item: &Item) -> String {
    match item {
        Item::Hit(h) => format!("the {} hit in {}", h.kind, short(&h.session)),
        Item::Session(s) => short(&s.name),
        Item::Series(s) => s.slug.clone(),
        Item::Command(c) => c.title.clone(),
        Item::Menu(m) => m.scope.name().to_owned(),
    }
}

/// A colored chip for what a passage is.
pub(super) fn kind_chip(kind: &str) -> Span<'static> {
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

pub(super) fn status_chip(status: &str) -> Span<'static> {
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
pub(super) fn step_chips(steps: &str) -> Vec<Span<'static>> {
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
pub(super) fn filter_spans(input: &str) -> Vec<Span<'static>> {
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
pub(super) fn query_words(text: &str) -> Vec<String> {
    text.split_whitespace().map(str::to_lowercase).collect()
}

/// `text` with every word of the search lit.
pub(super) fn highlight(text: &str, words: &[String]) -> Vec<Span<'static>> {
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
pub(super) fn style_preview(text: &str) -> Vec<Line<'static>> {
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
pub(super) fn truncate_line(line: Line<'static>, width: usize) -> Line<'static> {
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

pub(super) fn flat(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// `2026-11-19_ep042` as `11-19_ep042`.
pub(super) fn short(session: &str) -> String {
    session.get(5..).unwrap_or(session).to_owned()
}
