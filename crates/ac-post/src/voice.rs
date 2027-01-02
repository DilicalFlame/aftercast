//! Stage `voice` (optional, `post.voice`): how each sentence sounds. emotion2vec+ (in
//! `<home>/tools/voice`, on the GPU) scores the sentence's audio; loudness and pitch are
//! measured. Everything is then read against the speaker's own usual voice in this
//! recording, since a calm voice reads as "sad" to the model on its own: `shift` names an
//! emotion only where it rises well above that speaker's usual, and `intensity` says calm,
//! normal or raised. Written into `words.json` as each segment's `voice`.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::fs;

use serde::{Deserialize, Serialize};

use crate::ctx::{read_json, write_json};
use crate::transcribe::Words;
use crate::{Ctx, Result, tool};

/// The model's labels that name an emotion ("other" and "unknown" do not).
const LABELS: [&str; 7] = [
    "angry",
    "disgusted",
    "fearful",
    "happy",
    "neutral",
    "sad",
    "surprised",
];
/// A label's score this many spreads above its recording average is a shift.
const SHIFT_Z: f64 = 2.0;
/// ...if the model gives it at least this much.
const SHIFT_MIN_P: f64 = 0.3;
/// Loudness and pitch this many spreads off the recording's median: raised or calm.
const INTENSITY_Z: f64 = 1.0;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Voice {
    /// The model's top emotion for the sentence alone.
    pub emotion: String,
    pub p: f64,
    /// The emotion this sentence leans to well beyond the speaker's usual in the recording;
    /// none: it sounds as they usually do.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shift: Option<String>,
    /// `calm`, `normal` or `raised`: loudness and pitch against the recording's median.
    pub intensity: String,
    /// Loudness of the voiced part, dBFS.
    pub loud_db: f64,
    /// Median pitch, Hz.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pitch_hz: Option<f64>,
    /// Words per second.
    pub pace_wps: f64,
}

#[derive(Debug, Deserialize)]
struct Answer {
    /// 1-based segment number.
    s: usize,
    scores: BTreeMap<String, f64>,
    loud_db: f64,
    pitch_hz: Option<f64>,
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
        .map(|(i, s)| serde_json::json!({ "s": i + 1, "start": s.start, "end": s.end }))
        .collect();
    ctx.set_message(format!("{} sentences", sentences.len()));
    let answers = if sentences.is_empty() {
        Vec::new()
    } else {
        measure(ctx, &sentences)?
    };
    apply(&mut words, &answers);
    write_json(&path, &words)
}

fn measure(ctx: &mut Ctx, sentences: &[serde_json::Value]) -> Result<Vec<Answer>> {
    let python = ctx.home.voice_python();
    if !python.exists() {
        return Err(format!(
            "{} is missing (run aftercast setup with post.voice = true)",
            python.display()
        ));
    }
    let script = tool::write_helpers(&ctx.home)?.join("voice.py");
    let tasks = ctx.derived("voice.tasks.json");
    let out = ctx.derived("voice.out.json");
    write_json(&tasks, &serde_json::json!({ "sentences": sentences }))?;
    let model = ctx.config.post.voice_model.clone();
    let args: Vec<OsString> = vec![
        script.into(),
        "--model".into(),
        model.clone().into(),
        "--models".into(),
        ctx.home.models_dir().into(),
        "--audio".into(),
        ctx.speech().into(),
        "--tasks".into(),
        tasks.clone().into(),
        "--out".into(),
        out.clone().into(),
    ];
    ctx.note_tool("voice", model);
    tool::run_lines(ctx, &python.to_string_lossy(), args, |line| {
        if let Some(f) = line
            .strip_prefix("progress ")
            .and_then(|f| f.trim().parse().ok())
        {
            ctx.set_progress(f);
        }
    })?;
    let answers: Answers = read_json(&out)?;
    let _ = fs::remove_file(&tasks);
    let _ = fs::remove_file(&out);
    Ok(answers.answers)
}

fn mean_sd(xs: &[f64]) -> (f64, f64) {
    let n = xs.len().max(1) as f64;
    let mean = xs.iter().sum::<f64>() / n;
    let var = xs.iter().map(|x| (x - mean).powi(2)).sum::<f64>() / n;
    (mean, var.sqrt())
}

/// Median and robust spread (1.4826 x median absolute deviation, the standard deviation for
/// normal data), so a few shouted or whispered lines do not move the "usual".
fn median_spread(xs: &[f64]) -> (f64, f64) {
    let median = |v: &mut Vec<f64>| {
        v.sort_by(f64::total_cmp);
        v.get(v.len() / 2).copied().unwrap_or(0.0)
    };
    let m = median(&mut xs.to_vec());
    let mad = median(&mut xs.iter().map(|x| (x - m).abs()).collect());
    (m, 1.4826 * mad)
}

/// Sets each measured segment's `voice`, read against the recording's own usual.
fn apply(words: &mut Words, answers: &[Answer]) {
    for s in &mut words.segments {
        s.voice = None;
    }
    let score = |a: &Answer, l: &str| a.scores.get(l).copied().unwrap_or(0.0);
    let usual: BTreeMap<&str, (f64, f64)> = LABELS
        .iter()
        .map(|&l| {
            let xs: Vec<f64> = answers.iter().map(|a| score(a, l)).collect();
            (l, mean_sd(&xs))
        })
        .collect();
    let loud = median_spread(&answers.iter().map(|a| a.loud_db).collect::<Vec<_>>());
    // Pitch in semitones, so a step up means the same for low and high voices.
    let semis = |hz: f64| 12.0 * hz.log2();
    let pitch = median_spread(
        &answers
            .iter()
            .filter_map(|a| a.pitch_hz.map(semis))
            .collect::<Vec<_>>(),
    );
    let z = |x: f64, (m, sd): (f64, f64)| if sd > 1e-9 { (x - m) / sd } else { 0.0 };
    for a in answers {
        let Some(seg) = a.s.checked_sub(1).and_then(|i| words.segments.get_mut(i)) else {
            continue;
        };
        let (emotion, p) = LABELS
            .iter()
            .map(|&l| (l, score(a, l)))
            .max_by(|x, y| x.1.total_cmp(&y.1))
            .expect("labels");
        let shift = LABELS
            .iter()
            .filter(|&&l| l != "neutral")
            .map(|&l| (l, score(a, l), z(score(a, l), usual[l])))
            .filter(|&(_, p, z)| p >= SHIFT_MIN_P && z >= SHIFT_Z)
            .max_by(|x, y| x.2.total_cmp(&y.2))
            .map(|(l, _, _)| l.to_owned());
        let mut zs = vec![z(a.loud_db, loud)];
        zs.extend(a.pitch_hz.map(|hz| z(semis(hz), pitch)));
        let level = zs.iter().sum::<f64>() / zs.len() as f64;
        let intensity = if level >= INTENSITY_Z {
            "raised"
        } else if level <= -INTENSITY_Z {
            "calm"
        } else {
            "normal"
        };
        let pace = seg.words.len() as f64 / (seg.end - seg.start).max(0.1);
        seg.voice = Some(Voice {
            emotion: emotion.to_owned(),
            p: (p * 100.0).round() / 100.0,
            shift,
            intensity: intensity.to_owned(),
            loud_db: a.loud_db,
            pitch_hz: a.pitch_hz,
            pace_wps: (pace * 10.0).round() / 10.0,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::transcribe::Segment;

    fn answer(s: usize, sad: f64, happy: f64, loud_db: f64, pitch_hz: f64) -> Answer {
        let scores = [
            ("sad", sad),
            ("happy", happy),
            ("neutral", 1.0 - sad - happy),
        ]
        .map(|(l, p)| (l.to_owned(), p))
        .into();
        Answer {
            s,
            scores,
            loud_db,
            pitch_hz: Some(pitch_hz),
        }
    }

    #[test]
    fn reads_each_sentence_against_the_speakers_usual() {
        let seg = Segment {
            start: 0.0,
            end: 2.0,
            text: "x".into(),
            words: Vec::new(),
            emotion: None,
            voice: None,
            ..Default::default()
        };
        let mut w = Words {
            language: "hi".into(),
            model: "test".into(),
            segments: vec![seg; 10],
            ..Default::default()
        };
        // A calm speaker the model hears as "sad" all along; sentence 9 is happy and loud,
        // sentence 10 quiet and low.
        let mut answers: Vec<Answer> = (1..=8)
            .map(|s| {
                answer(
                    s,
                    0.8 + s as f64 * 0.01,
                    0.05,
                    -30.0 + (s % 3) as f64,
                    140.0,
                )
            })
            .collect();
        answers.push(answer(9, 0.2, 0.7, -20.0, 190.0));
        answers.push(answer(10, 0.85, 0.05, -40.0, 110.0));
        apply(&mut w, &answers);
        let v = |i: usize| w.segments[i].voice.clone().unwrap();
        assert_eq!((v(0).emotion.as_str(), v(0).shift), ("sad", None));
        assert_eq!(v(0).intensity, "normal");
        assert_eq!(v(8).emotion, "happy");
        assert_eq!(v(8).shift.as_deref(), Some("happy"));
        assert_eq!(v(8).intensity, "raised");
        assert_eq!((v(9).shift, v(9).intensity.as_str()), (None, "calm"));
    }
}
