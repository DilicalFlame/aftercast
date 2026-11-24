//! Everything besides speech that can be searched, with its time in the master recording:
//! chat, viewer questions, typed text, shell commands, screen text, commits, chapters,
//! notes and quests. Written to `derived/passages.jsonl` for the library (`aftercast find`).
//! Nothing inside a redacted range is kept, and secret patterns are blanked.

use std::fs;

use ac_core::event::EventKind;
use serde::Serialize;

use crate::ctx::{inside, read_json};
use crate::frames::Frames;
use crate::segments::{Kind, Segments};
use crate::{Ctx, Result, sources};

/// Typed characters this far apart (seconds) are different pieces of text.
const TYPING_GAP_S: f64 = 3.0;
/// Shortest typed text worth keeping, in characters.
const TYPED_MIN: usize = 6;
/// Screen text kept per frame.
const SCREEN_MAX: usize = 1200;

#[derive(Debug, Serialize)]
struct Passage {
    kind: &'static str,
    start: f64,
    end: f64,
    who: String,
    text: String,
}

pub fn run(ctx: &Ctx) -> Result<()> {
    let redacted: Vec<(f64, f64)> = read_json::<Segments>(&ctx.derived("segments.json"))
        .map(|s| {
            s.segments
                .iter()
                .filter(|s| s.kind == Kind::Redacted)
                .map(|s| (s.start, s.end))
                .collect()
        })
        .unwrap_or_default();
    let patterns = &ctx.config.capture.secret_patterns;
    let mut out: Vec<Passage> = Vec::new();
    let mut add = |kind: &'static str, start: f64, end: f64, who: &str, text: &str| {
        let text = ac_capture::shell::redact(text.trim(), patterns);
        if !text.is_empty() && !inside(&redacted, start) {
            out.push(Passage {
                kind,
                start,
                end: end.max(start),
                who: who.to_owned(),
                text: text.into_owned(),
            });
        }
    };

    for m in sources::chat(ctx) {
        if let Some(t) = ctx.rec(m.t_received) {
            add("chat", t, t, &m.author_name, &m.text);
        }
    }
    for e in &ctx.events {
        let Some(t) = ctx.rec(e.t) else { continue };
        match &e.kind {
            EventKind::QuestionAdd { author, text, .. } => add("question", t, t, author, text),
            EventKind::Checkpoint {
                title, pressed_at, ..
            } => add("chapter", ctx.rec(*pressed_at).unwrap_or(t), t, "", title),
            EventKind::Note { text, pressed_at } => {
                add("note", ctx.rec(*pressed_at).unwrap_or(t), t, "", text)
            }
            EventKind::QuestSet { title, .. } => add("quest", t, t, "", title),
            _ => {}
        }
    }
    for l in sources::shell(ctx) {
        if let Some(t) = ctx.rec(l.t) {
            add("shell", t, t, &l.cwd, &l.cmd);
        }
    }
    for c in sources::commits(ctx) {
        if let Some(t) = ctx.rec(c.t) {
            add("commit", t, t, &c.repo, &c.subject);
        }
    }
    // Typed text: runs of characters in one app, split at pauses and Enter.
    let mut run: Option<(f64, f64, String, String)> = None; // start, last, app, text
    let mut flush = |run: &mut Option<(f64, f64, String, String)>| {
        if let Some((start, last, app, text)) = run.take()
            && text.trim().chars().count() >= TYPED_MIN
        {
            add("typed", start, last, &app, &text);
        }
    };
    for k in sources::keys(ctx) {
        let Some(t) = ctx.rec(k.t) else { continue };
        let plain = k.combo().is_none();
        if k.k == "Enter" || !plain {
            flush(&mut run);
            continue;
        }
        let Some(ch) = k.ch.as_deref() else { continue };
        match &mut run {
            Some((_, last, app, text)) if t - *last <= TYPING_GAP_S && *app == k.app => {
                text.push_str(ch);
                *last = t;
            }
            _ => {
                flush(&mut run);
                run = Some((t, t, k.app.clone(), ch.to_owned()));
            }
        }
    }
    flush(&mut run);
    if let Ok(frames) = read_json::<Frames>(&ctx.derived("frames.json")) {
        for f in &frames.frames {
            if let Some(text) = f.ocr.as_deref() {
                let text: String = text.split_whitespace().collect::<Vec<_>>().join(" ");
                let text: String = text.chars().take(SCREEN_MAX).collect();
                add("screen", f.t, f.t + frames.interval_s, "", &text);
            }
        }
    }
    out.sort_by(|a, b| a.start.total_cmp(&b.start));
    let mut text = String::new();
    for p in &out {
        text.push_str(&serde_json::to_string(p).expect("passage serializes"));
        text.push('\n');
    }
    let path = ctx.derived("passages.jsonl");
    fs::write(&path, text).map_err(|e| format!("{}: {e}", path.display()))
}
