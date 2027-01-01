//! Small things drawn in more than one place: blocks, gauges, a line of chat, the end summary.

use super::*;

/// OBS shows the starting scene (the Starting Soon banner is up).
pub(super) fn on_starting(view: &View) -> bool {
    view.state.scene.as_deref() == Some(view.config.obs.scenes.starting.as_str())
}

/// The inbox: supporters (Super Chats, stickers, memberships), then questions.
pub(super) fn queue(state: &SessionState) -> Vec<&ac_core::session_state::Question> {
    use ac_core::session_state::QuestionState;
    let mut list: Vec<_> = state
        .questions
        .iter()
        .filter(|q| matches!(q.state, QuestionState::Open | QuestionState::Shown))
        .collect();
    // Supporters are pinned above the questions, each group in arrival order.
    list.sort_by_key(|q| q.support.is_none());
    list
}

pub(super) fn chat_line(m: &ChatMessage, color: Color, fresh: bool) -> Line<'static> {
    // A colored bar marks lines that just arrived.
    let mut spans = vec![Span::styled(
        if fresh { "▎" } else { " " },
        Style::new().fg(color),
    )];
    let (badge, badge_color) = if m.is_owner {
        ("★ ", ACCENT)
    } else if m.is_moderator {
        ("⚑ ", INFO)
    } else if m.is_member {
        ("✦ ", OK)
    } else {
        ("", MUTED)
    };
    if !badge.is_empty() {
        spans.push(Span::styled(badge, Style::new().fg(badge_color)));
    }
    let name = if m.is_owner { ACCENT } else { color };
    spans.push(Span::styled(
        m.author_name.clone(),
        Style::new().fg(name).bold(),
    ));
    spans.push(Span::styled(": ", Style::new().fg(FAINT)));
    if let Some(amount) = &m.amount {
        spans.push(Span::styled(
            format!(" {amount} "),
            Style::new().fg(Color::Black).bg(WARN).bold(),
        ));
        spans.push(Span::raw(" "));
    }
    let text_style = match m.kind {
        ChatKind::Text if m.text.starts_with('!') => Style::new().fg(INFO),
        ChatKind::Text | ChatKind::Superchat | ChatKind::Supersticker => Style::new().fg(TEXT),
        _ => Style::new().fg(MUTED).italic(),
    };
    spans.push(Span::styled(m.text.clone(), text_style));
    Line::from(spans)
}

pub(super) fn sorted_checkpoints(state: &SessionState) -> Vec<&ac_core::session_state::Checkpoint> {
    let mut list: Vec<_> = state.checkpoints.iter().collect();
    list.sort_by_key(|c| c.pressed_at);
    list
}

/// A rounded pane frame titled with its number chip (press the number to focus it).
pub(super) fn pane_block(
    pane: Pane,
    label: &str,
    extra: Vec<Span<'static>>,
    focused: bool,
) -> Block<'static> {
    let (number, name, border) = if focused {
        (
            // Sky blue, not the accent: the status bar above has red chips of its own, and
            // two reds on neighbouring rows run together.
            Style::new().fg(Color::Black).bg(INFO).bold(),
            Style::new().fg(TEXT).bold(),
            ACCENT,
        )
    } else {
        (
            Style::new().fg(MUTED).bg(RAISED),
            Style::new().fg(MUTED),
            crate::theme::BORDER,
        )
    };
    let mut title = vec![
        Span::styled(format!(" {} ", pane.number()), number),
        Span::styled(format!(" {label} "), name),
    ];
    title.extend(extra);
    Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(Style::new().fg(border))
        .title(Line::from(title))
}

pub(super) fn modal_block(title: String) -> Block<'static> {
    Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(Style::new().fg(ACCENT))
        .title(Span::styled(title, Style::new().fg(TEXT).bold()))
        .padding(Padding::horizontal(1))
}

pub(super) fn selected_style(focused: bool) -> Style {
    if focused {
        Style::new().bg(SELECTED).fg(TEXT).bold()
    } else {
        Style::new().bg(RAISED)
    }
}

pub(super) fn readme_line(view: &View) -> Line<'static> {
    let mut parts = vec![Span::styled(" README ", Style::new().fg(MUTED))];
    match (&view.render_error, &view.description) {
        (Some(error), _) => parts.push(Span::styled(
            format!("✖ {error}"),
            Style::new().fg(ACCENT).bold(),
        )),
        (None, Some(d)) => {
            let chars = d.chars();
            let (bar, color) = gauge(chars, DESCRIPTION_LIMIT, 10);
            parts.push(Span::styled(bar, Style::new().fg(color)));
            parts.push(Span::styled(
                format!(
                    " {} / {} chars",
                    thousands(chars as i64),
                    thousands(DESCRIPTION_LIMIT as i64)
                ),
                Style::new().fg(TEXT),
            ));
        }
        (None, None) => parts.push(Span::styled("not rendered", Style::new().fg(FAINT))),
    }
    let published = if ac_template::chapters::block(&view.chapters).is_empty() {
        0
    } else {
        view.chapters.len()
    };
    let sep = || Span::styled(" · ", Style::new().fg(FAINT));
    parts.push(sep());
    parts.push(Span::styled(
        format!("{published} chapters"),
        Style::new().fg(MUTED),
    ));
    if let Some((t, trigger)) = view.state.last_push {
        let at = t.datetime().with_timezone(&Local).format("%H:%M");
        parts.push(sep());
        parts.push(Span::styled(
            format!("last push {at} ({trigger:?})").to_lowercase(),
            Style::new().fg(MUTED),
        ));
    }
    Line::from(parts)
}

/// `▰▰▰▱▱` filled to `used / limit`: green, amber past 80 %, red past the limit.
pub(super) fn gauge(used: usize, limit: usize, cells: usize) -> (String, Color) {
    let filled = (used * cells).div_ceil(limit.max(1)).min(cells);
    let bar = "▰".repeat(filled) + &"▱".repeat(cells - filled);
    let color = match used * 100 / limit.max(1) {
        0..=80 => OK,
        81..=100 => WARN,
        _ => ACCENT,
    };
    (bar, color)
}

/// `▁▃▅█` style bars scaled to the largest value.
pub(super) fn sparkline(values: &[u32]) -> String {
    const BARS: [char; 8] = ['▁', '▂', '▃', '▄', '▅', '▆', '▇', '█'];
    let max = values.iter().copied().max().unwrap_or(0).max(1);
    values
        .iter()
        .map(|v| BARS[(*v as usize * (BARS.len() - 1)).div_ceil(max as usize)])
        .collect()
}

/// One-line event description; `true` marks routine events shown dimmed.
pub(super) fn summary(e: &Event) -> (String, bool) {
    match &e.kind {
        EventKind::Checkpoint { title, .. } => (format!("checkpoint {title:?}"), false),
        EventKind::CheckpointEdit { title, .. } => (format!("chapter renamed to {title:?}"), false),
        EventKind::CheckpointDelete { .. } => ("chapter deleted".into(), false),
        EventKind::Mark { label: Some(l), .. } => (format!("mark {l:?}"), false),
        EventKind::Mark { label: None, .. } => ("mark".into(), false),
        EventKind::Note { .. } => ("note".into(), false),
        EventKind::Retake { from, to, .. } => {
            (format!("retake, {:.0} s cut", to.secs_since(*from)), false)
        }
        EventKind::QuestSet { title, .. } => (format!("quest {title:?}"), false),
        EventKind::DescRendered {
            ok: true,
            chars,
            chapters,
            ..
        } => (
            format!("desc rendered ({chars} chars, {chapters} chapters)"),
            true,
        ),
        EventKind::DescRendered { error, .. } => (
            format!("render error: {}", error.as_deref().unwrap_or("?")),
            false,
        ),
        EventKind::DescPushed { chars, trigger } => {
            (format!("desc pushed ({chars} chars, {trigger:?})"), false)
        }
        EventKind::DescPushFailed { error, .. } => (
            format!("push failed: {}", error.as_deref().unwrap_or("?")),
            false,
        ),
        EventKind::QuotaSpent { method, units, .. } => (format!("quota -{units} {method}"), true),
        EventKind::StreamStatus { status, .. } => {
            (format!("stream {status:?}").to_lowercase(), false)
        }
        EventKind::StreamEnded { .. } => ("stream ended".into(), false),
        EventKind::ObsScene { to, .. } => (format!("scene {to:?}"), true),
        EventKind::ObsStream { state } => (format!("OBS stream {state:?}").to_lowercase(), false),
        EventKind::ObsRecord {
            state,
            path: Some(p),
        } => (format!("recording {state:?} {p}").to_lowercase(), false),
        EventKind::ObsRecord { state, .. } => {
            (format!("recording {state:?}").to_lowercase(), false)
        }
        EventKind::BrbStart { .. } => ("BRB on".into(), false),
        EventKind::BrbEnd {} => ("BRB off".into(), false),
        EventKind::PrivacyStart { .. } => ("privacy on".into(), false),
        EventKind::PrivacyEnd {} => ("privacy off".into(), false),
        EventKind::ServiceState { service, state } => {
            (format!("{service} {state:?}").to_lowercase(), true)
        }
        EventKind::BotCmd {
            cmd, args, author, ..
        } => (
            format!("{author}: !{cmd} {args}").trim_end().to_owned(),
            true,
        ),
        EventKind::BotReply { mode, text, .. } => {
            (format!("bot ({mode:?}): {text}").to_lowercase(), true)
        }
        EventKind::QuestionAdd {
            author,
            support: Some(s),
            ..
        } => match s.kind {
            ChatKind::Membership => (format!("membership: {author}"), false),
            _ => (format!("Super Chat {} from {author}", s.label), false),
        },
        EventKind::QuestionAdd { author, .. } => (format!("question from {author}"), false),
        EventKind::QuestionShow { .. } => ("question on stream".into(), false),
        EventKind::QuestionAnswered { .. } => ("question answered".into(), false),
        EventKind::QuestionDismiss { .. } => ("question dismissed".into(), true),
        EventKind::QuestionReopen { .. } => ("back in the Inbox".into(), false),
        EventKind::LatencyMeasured { latency_s, samples } => (
            format!("latency {latency_s:.1} s ({samples} samples)"),
            false,
        ),
        EventKind::TitlePushed { title } => (format!("title set to {title:?}"), false),
        EventKind::CaptureState { keys, reason } => (
            match reason {
                Some(r) => format!("keys {keys:?}: {r}"),
                None => format!("keys {keys:?}"),
            }
            .to_lowercase(),
            false,
        ),
        EventKind::CaptureSecretDropped { source } => (
            format!("secret dropped from {source:?} capture").to_lowercase(),
            false,
        ),
        EventKind::ShellCmd { cmd, .. } => (format!("$ {cmd}"), true),
        EventKind::ServiceError { service, error, .. } => (
            format!("{service} error: {}", error.as_deref().unwrap_or("?")),
            false,
        ),
        _ => {
            let json = serde_json::to_value(e).unwrap_or_default();
            (json["type"].as_str().unwrap_or("event").to_owned(), true)
        }
    }
}

/// Icon and color for an event log line.
pub(super) fn event_icon(e: &Event) -> (&'static str, Color) {
    match &e.kind {
        EventKind::Checkpoint { .. }
        | EventKind::CheckpointEdit { .. }
        | EventKind::CheckpointDelete { .. } => ("◆", ACCENT),
        EventKind::Mark { .. } => ("★", WARN),
        EventKind::Note { .. } => ("✎", MUTED),
        EventKind::Retake { .. } => ("✂", ACCENT),
        EventKind::QuestSet { .. } => ("⚑", INFO),
        EventKind::DescRendered { ok: true, .. } => ("↻", FAINT),
        EventKind::DescPushed { .. } | EventKind::TitlePushed { .. } => ("⇡", OK),
        EventKind::DescRendered { .. }
        | EventKind::DescPushFailed { .. }
        | EventKind::ServiceError { .. } => ("✖", ACCENT),
        EventKind::StreamStatus { .. }
        | EventKind::StreamEnded { .. }
        | EventKind::ObsStream { .. }
        | EventKind::ObsRecord { .. } => ("●", INFO),
        EventKind::BrbStart { .. }
        | EventKind::BrbEnd {}
        | EventKind::PrivacyStart { .. }
        | EventKind::PrivacyEnd {} => ("◐", WARN),
        EventKind::QuestionAdd {
            support: Some(_), ..
        } => ("◈", WARN),
        EventKind::QuestionAdd { .. }
        | EventKind::QuestionShow { .. }
        | EventKind::QuestionAnswered { .. }
        | EventKind::QuestionDismiss { .. } => ("?", INFO),
        EventKind::QuestionReopen { .. } => ("↺", INFO),
        EventKind::LatencyMeasured { .. } => ("◷", INFO),
        EventKind::CaptureSecretDropped { .. } => ("⚿", WARN),
        EventKind::BotCmd { .. } | EventKind::BotReply { .. } => ("›", MUTED),
        EventKind::ShellCmd { .. } => ("$", FAINT),
        _ => ("·", FAINT),
    }
}

pub(super) fn centered(area: Rect, width: u16, height: u16) -> Rect {
    let [row] = Layout::vertical([Constraint::Length(height.min(area.height))])
        .flex(Flex::Center)
        .areas(area);
    let [cell] = Layout::horizontal([Constraint::Length(width.min(area.width))])
        .flex(Flex::Center)
        .areas(row);
    cell
}

/// `9310` as `9,310`.
pub(super) fn thousands(n: i64) -> String {
    let digits = n.unsigned_abs().to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    if n < 0 { format!("-{out}") } else { out }
}
