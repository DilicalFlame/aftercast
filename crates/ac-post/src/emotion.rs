//! Stage `emotion` (optional, `post.emotion`): the model from `correct` (local, or one
//! Groq hosts) reads the
//! transcript sentence by sentence, with the sentences around each, and names the emotion
//! each one expresses (one of [`EMOTIONS`]). Written into `words.json` as each segment's
//! `emotion`; nothing else changes.

use serde::Deserialize;

use crate::ctx::{read_json, write_json};
use crate::transcribe::{self, Words};
use crate::{Ctx, Result};

/// What a sentence can be labelled with (the model's grammar allows only these).
pub const EMOTIONS: [&str; 12] = [
    "neutral",
    "joy",
    "excitement",
    "amusement",
    "curiosity",
    "surprise",
    "confusion",
    "frustration",
    "anger",
    "sadness",
    "fear",
    "disgust",
];

#[derive(Deserialize)]
struct Answer {
    /// 1-based segment number.
    s: usize,
    emotion: String,
}

#[derive(Deserialize)]
struct Answers {
    answers: Vec<Answer>,
}

pub fn run(ctx: &mut Ctx) -> Result<()> {
    let path = ctx.derived("words.json");
    let mut words: Words =
        read_json(&path).map_err(|e| format!("{e} (run the transcribe stage first)"))?;
    let sentences: Vec<_> = words
        .segments
        .iter()
        .enumerate()
        .map(|(i, s)| serde_json::json!({ "s": i + 1, "text": s.text.trim() }))
        .collect();
    ctx.set_message(format!("{} sentences", sentences.len()));
    let answers = if sentences.is_empty() {
        Vec::new()
    } else {
        ask(ctx, &sentences)?
    };
    apply(&mut words, &answers);
    write_json(&path, &words)
}

/// Sets each answered segment's emotion; answers out of range or off the list are dropped.
fn apply(words: &mut Words, answers: &[Answer]) {
    for s in &mut words.segments {
        s.emotion = None;
    }
    for a in answers {
        if let Some(seg) = a.s.checked_sub(1).and_then(|i| words.segments.get_mut(i))
            && EMOTIONS.contains(&a.emotion.as_str())
        {
            seg.emotion = Some(a.emotion.clone());
        }
    }
}

fn ask(ctx: &mut Ctx, sentences: &[serde_json::Value]) -> Result<Vec<Answer>> {
    let tasks = serde_json::json!({
        "context": transcribe::context(ctx),
        "emotions": EMOTIONS,
        "sentences": sentences,
    });
    let answers: Answers = serde_json::from_value(crate::correct::ask_model(
        ctx, "emotion", "emotion", &tasks,
    )?)
    .map_err(|e| format!("the model's answer: {e}"))?;
    Ok(answers.answers)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::transcribe::Segment;

    #[test]
    fn labels_only_listed_emotions_in_range() {
        let seg = |text: &str| Segment {
            start: 0.0,
            end: 1.0,
            text: text.into(),
            words: Vec::new(),
            emotion: Some("stale".into()),
            voice: None,
            ..Default::default()
        };
        let mut w = Words {
            language: "en".into(),
            model: "test".into(),
            segments: vec![seg("it works!"), seg("why is this broken"), seg("ok")],
            ..Default::default()
        };
        let a = |s: usize, e: &str| Answer {
            s,
            emotion: e.into(),
        };
        apply(
            &mut w,
            &[
                a(1, "joy"),
                a(2, "smug"),
                a(3, "neutral"),
                a(0, "joy"),
                a(9, "joy"),
            ],
        );
        let got: Vec<_> = w.segments.iter().map(|s| s.emotion.as_deref()).collect();
        assert_eq!(got, [Some("joy"), None, Some("neutral")]);
    }
}
