//! Sounds written down for those who cannot hear them: `[applause]`. They are found, offered,
//! and only what the owner takes becomes a line.

use ac_post::sounds::{self, Sound};

use super::*;

const FILE: &str = "derived/sounds.json";
/// A caption of a sound is read for so long, however long it goes on.
const SHOWN_S: f64 = 3.0;

/// A sound and how it is written in English and in Hindi.
const WORDS: [(&str, &str, &str); 12] = [
    ("laughter", "laughter", "हँसी"),
    ("applause", "applause", "तालियाँ"),
    ("cheering", "cheering", "जयकार"),
    ("music", "music", "संगीत"),
    ("door", "door", "दरवाज़ा"),
    ("doorbell", "doorbell", "दरवाज़े की घंटी"),
    ("knock", "knocking", "दस्तक"),
    ("rain", "rain", "बारिश"),
    ("thunder", "thunder", "बादलों की गरज"),
    ("siren", "siren", "सायरन"),
    ("dog", "dog barking", "कुत्ते का भौंकना"),
    ("phone", "phone ringing", "फ़ोन की घंटी"),
];

#[derive(Debug, Default, Serialize, Deserialize)]
struct Found {
    sounds: Vec<Sound>,
    /// Where those begin that the owner does not want.
    #[serde(default)]
    left: Vec<f64>,
}

/// A sound that is offered, and what would be written.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Offered {
    pub kind: String,
    pub start: f64,
    pub end: f64,
    pub text: String,
}

/// The language sounds are written in.
pub fn sound_language(ctx: &Ctx, all: &Chunks) -> String {
    match ctx.config.post.sound_words.as_str() {
        "" => all.language.clone(),
        set => set.to_owned(),
    }
}

fn written(kind: &str, language: &str) -> String {
    let word = WORDS.iter().find(|w| w.0 == kind);
    let word = word.map_or(kind, |w| if language == "hi" { w.2 } else { w.1 });
    format!("[{word}]")
}

/// Listens for sounds. Those left out before stay so.
pub fn find_sounds(ctx: &mut Ctx) -> Result<Vec<Offered>> {
    source(ctx)?;
    let all = chunks(ctx, false)?;
    let speech: Vec<[f64; 2]> = (all.chunks.iter())
        .filter(|c| c.is_said() && c.heard.is_none())
        .map(|c| [c.start, c.end])
        .collect();
    let sounds = sounds::hear(ctx, &speech)?;
    let path = ctx.dir.join(FILE);
    let left = read_json::<Found>(&path).unwrap_or_default().left;
    write_json(&path, &Found { sounds, left })?;
    Ok(offered(ctx, &all).unwrap_or_default())
}

/// The sounds found that are neither written down nor left out; none: nobody listened yet.
pub fn offered(ctx: &Ctx, all: &Chunks) -> Option<Vec<Offered>> {
    let found: Found = read_json(&ctx.dir.join(FILE)).ok()?;
    let language = sound_language(ctx, all);
    let done = |s: &Sound| {
        let text = |c: &Chunk| {
            WORDS
                .iter()
                .any(|w| w.0 == s.kind && (is(c, w.1) || is(c, w.2)))
        };
        let mut lines = all.chunks.iter().filter(|c| c.is_sound());
        found.left.iter().any(|t| (t - s.start).abs() < 0.5)
            || lines.any(|c| text(c) && c.start < s.end + 0.5 && c.start > s.start - 8.0)
    };
    let of = |s: &Sound| Offered {
        kind: s.kind.clone(),
        start: s.start,
        end: s.end,
        text: written(&s.kind, &language),
    };
    Some(found.sounds.iter().filter(|s| !done(s)).map(of).collect())
}

fn is(c: &Chunk, word: &str) -> bool {
    c.text.trim_matches(['[', ']']) == word
}

/// Writes sounds down as lines, by where they begin.
pub fn write_sounds(ctx: &mut Ctx, at: &[f64]) -> Result<usize> {
    let mut all: Chunks = read_json(&ctx.derived(CHUNKS))?;
    let wanted = |s: &Offered| at.iter().any(|t| (t - s.start).abs() < 0.01);
    let take: Vec<Offered> = offered(ctx, &all).unwrap_or_default();
    let take: Vec<Offered> = take.into_iter().filter(wanted).collect();
    if take.is_empty() {
        return Err("there is no such sound".into());
    }
    for s in &take {
        add(&mut all.chunks, s);
    }
    save_lines(ctx, &all)?;
    Ok(take.len())
}

/// A sound as a line of its own; one that begins while somebody speaks stands at the start
/// of what is said, and is read with it.
fn add(all: &mut Vec<Chunk>, s: &Offered) {
    let speech = all
        .iter()
        .find(|c| c.is_said() && c.start <= s.start && s.start < c.end);
    let (start, end) = match speech {
        Some(c) => (c.start, c.start + 0.05),
        None => {
            let next = all.iter().filter(|c| c.is_said() && c.start > s.start);
            let next = next.map(|c| c.start).fold(f64::MAX, f64::min);
            let long = (s.end - s.start).clamp(1.0, SHOWN_S);
            (s.start, next.min(s.start + long))
        }
    };
    let i = all.partition_point(|c| c.start < start);
    all.insert(
        i,
        Chunk {
            start: crate::round_ms(start),
            end: crate::round_ms(end),
            text: s.text.clone(),
            p: 1.0,
            kind: Some(LineKind::Sound),
            ..Chunk::default()
        },
    );
}

/// Sounds that are not to be written down: not offered again.
pub fn leave_sounds(ctx: &Ctx, at: &[f64]) -> Result<()> {
    let path = ctx.dir.join(FILE);
    let mut found: Found = read_json(&path)?;
    found.left.extend_from_slice(at);
    write_json(&path, &found)
}

#[test]
fn a_song_under_speech_is_written_once_at_the_start_of_what_is_said() {
    let said = |start: f64, end: f64| Chunk {
        start,
        end,
        text: "a".into(),
        ..Chunk::default()
    };
    let sound = |start: f64, end: f64| Offered {
        kind: "music".into(),
        start,
        end,
        text: "[music]".into(),
    };
    let mut all = vec![said(1.0, 4.0), said(9.0, 12.0)];
    add(&mut all, &sound(2.0, 30.0));
    add(&mut all, &sound(7.5, 30.0));
    let got: Vec<(f64, f64, bool)> = all.iter().map(|c| (c.start, c.end, c.is_sound())).collect();
    assert_eq!(
        got,
        [
            (1.0, 1.05, true),
            (1.0, 4.0, false),
            (7.5, 9.0, true),
            (9.0, 12.0, false)
        ]
    );
    assert_eq!(written("rain", "hi"), "[बारिश]");
    assert_eq!(
        gaps(&all, &[], 12.0),
        [[0.0, 1.0], [4.0, 9.0], [12.0, 12.0]]
    );
}
