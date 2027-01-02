use super::*;

#[test]
fn a_rewritten_line_keeps_the_times_of_the_words_that_stay() {
    let w = |w: &str, s: f64, e: f64| ChunkWord {
        w: w.into(),
        s,
        e,
        p: 0.5,
    };
    let chunk = Chunk {
        start: 10.0,
        end: 14.0,
        text: "so we rite a pauser today".into(),
        p: 0.9,
        no_speech: 0.0,
        db: 0.0,
        words: vec![
            w("so", 10.0, 10.2),
            w("we", 10.3, 10.5),
            w("rite", 10.6, 11.0),
            w("a", 11.1, 11.2),
            w("pauser", 11.3, 12.0),
            w("today", 13.0, 13.5),
        ],
        heard: None,
        ..Default::default()
    };
    // Two words written over others; "parser in Rust" shares the time of the one it replaces.
    let got = retime(
        &chunk,
        &"So we write a parser in Rust today."
            .split(' ')
            .collect::<Vec<_>>(),
    );
    let at = |i: usize| (got[i].w.as_str(), got[i].s, got[i].e);
    assert_eq!(at(0), ("So", 10.0, 10.2));
    assert_eq!(at(2), ("write", 10.6, 11.0));
    assert_eq!(at(4), ("parser", 11.3, 11.65));
    assert_eq!(at(5), ("in", 11.65, 11.767));
    assert_eq!(at(6), ("Rust", 11.767, 12.0));
    assert_eq!(at(7), ("today.", 13.0, 13.5));
    assert_eq!((got[2].p, got[0].p), (1.0, 0.5));
    // A missed word written in between two that touch: the three share the time.
    let got = retime(
        &chunk,
        &"so we rite a pauser just today"
            .split(' ')
            .collect::<Vec<_>>(),
    );
    let at = |i: usize| (got[i].w.as_str(), got[i].s, got[i].e);
    assert_eq!(at(3), ("a", 11.1, 11.2));
    assert_eq!(at(5), ("just", 12.0, 13.0)); // there was room: it takes it
    let got = retime(
        &chunk,
        &"so we rite a new pauser today"
            .split(' ')
            .collect::<Vec<_>>(),
    );
    let at = |i: usize| (got[i].w.as_str(), got[i].s, got[i].e);
    assert_eq!(at(3), ("a", 11.1, 11.19));
    assert_eq!(at(4), ("new", 11.19, 11.46));
    assert_eq!(at(5), ("pauser", 11.46, 12.0));
    // A line without words (older files) gets them across its length.
    let bare = Chunk {
        words: Vec::new(),
        ..chunk
    };
    let got = retime(&bare, &["ab", "cd"]);
    assert_eq!((got[0].s, got[0].e, got[1].e), (10.0, 12.0, 14.0));
}

use serde_json::json;

/// Chunks 1 s long, 1 s apart; a text ending in `?` is unsure, one starting with `~`
/// is noise, one starting with `!` scores as no speech but is loud (a short real word).
fn chunks(texts: &[&str]) -> Vec<Chunk> {
    texts
        .iter()
        .enumerate()
        .map(|(i, t)| Chunk {
            start: 2.0 * i as f64 + 1.0,
            end: 2.0 * i as f64 + 2.0,
            text: t.trim_start_matches(['~', '!']).into(),
            p: if t.ends_with('?') { 0.2 } else { 0.9 },
            no_speech: if t.starts_with(['~', '!']) { 0.9 } else { 0.1 },
            db: if t.starts_with('~') { -20.0 } else { 0.0 },
            words: Vec::new(),
            heard: None,
            ..Default::default()
        })
        .collect()
}

#[test]
fn kept_is_the_rest_of_removed() {
    let op = |id, ranges: &[[f64; 2]], restore| Op {
        id,
        why: "a".into(),
        ranges: ranges.to_vec(),
        restore,
        mute: false,
    };
    let mut cuts = Cuts {
        schema_version: 1,
        ops: vec![
            op(1, &[[2.0, 3.0], [8.0, 12.0]], false),
            op(2, &[[2.5, 4.0]], false),
        ],
        ..Cuts::default()
    };
    let r = removed(&cuts);
    assert_eq!(r, [[2.0, 4.0], [8.0, 12.0]]);
    assert_eq!(kept(10.0, &r), [[0.0, 2.0], [4.0, 8.0]]);
    // A restore puts back what earlier edits cut; a later cut takes it again.
    cuts.ops.push(op(3, &[[3.0, 9.0]], true));
    assert_eq!(removed(&cuts), [[2.0, 3.0], [9.0, 12.0]]);
    cuts.ops.push(op(4, &[[5.0, 6.0]], false));
    assert_eq!(removed(&cuts), [[2.0, 3.0], [5.0, 6.0], [9.0, 12.0]]);
    // A silenced stretch stays in.
    cuts.ops.push(Op {
        mute: true,
        ..op(5, &[[0.5, 1.0], [0.8, 1.5]], false)
    });
    assert_eq!(removed(&cuts).len(), 3);
    assert_eq!(muted(&cuts), [[0.5, 1.5]]);
}

#[test]
fn ranges_from_times_and_chunks() {
    let c = chunks(&["a", "b", "c"]);
    assert_eq!(
        parse_range("7:18.5-7:20", &c, 900.0).unwrap(),
        [438.5, 440.0]
    );
    // C2 runs from just before it to just before C3; the last runs to the end.
    assert_eq!(parse_range("C2", &c, 900.0).unwrap(), [2.9, 4.9]);
    assert_eq!(parse_range("C1-C3", &c, 7.0).unwrap(), [0.9, 7.0]);
    assert!(parse_range("C4", &c, 900.0).is_err());
    assert!(parse_range("C3-C2", &c, 900.0).is_err());
    assert!(parse_range("5-4", &c, 900.0).is_err());
    assert_eq!(clock(438.25), "7:18.3");
    assert_eq!(clock(3725.0), "1:02:05.0");
}

#[test]
fn a_redo_keeps_the_last_take() {
    // The owner's welcome, said four ways; then a stumble and its redo.
    let c = chunks(&[
        "प्रणाम मैं प्रकृति",
        "स्वागत है आपका Saturday Diaries",
        "Episode 8 सागत है आपका",
        "सागत है आपका सैटर्डे डाइरीज के एपिसोड आठ में",
        "उम्मीद है आप सब बहतर होंगे",
        "या फिर...",
        "और",
        "या फिर",
        "उन जीत या हारो को ऐसे पकड़ लेते हैं",
    ]);
    let r = retakes(&c, &[]);
    let got: Vec<(usize, usize, usize)> = r.iter().map(|r| (r.first, r.last, r.keep)).collect();
    assert_eq!(got, [(2, 3, 4), (6, 7, 8)]);
    // Once cut, they are no longer candidates.
    let cut: Vec<[f64; 2]> = r
        .iter()
        .map(|r| chunk_span(&c, r.first, r.last, 100.0))
        .collect();
    assert!(retakes(&c, &cut).is_empty());
    assert_eq!(
        text(&c, &cut, 1, 5),
        "C1 0:01.0 प्रणाम मैं प्रकृति\nC4 0:07.0 सागत है आपका सैटर्डे डाइरीज के एपिसोड आठ में\nC5 0:09.0 उम्मीद है आप सब बहतर होंगे\n"
    );
}

#[test]
fn a_word_or_two_before_the_same_start_is_a_false_start() {
    let c = chunks(&[
        "बहुत...",
        "बहुत बड़ी न सही",
        "लेकिन",
        "लेकिन फिर",
        "इस बार",
        "इस बात का एक और पक्ष है",
        "तो",
        "और यह अलग बात है",
    ]);
    let got: Vec<(usize, usize, usize)> = retakes(&c, &[])
        .iter()
        .map(|r| (r.first, r.last, r.keep))
        .collect();
    assert_eq!(got, [(1, 1, 2), (3, 3, 4), (5, 5, 6)]);
}

#[test]
fn pauses_follow_the_cuts() {
    // Speech at 1-2, 3-4, 5-6, 7-8. With chunk 2 and 3 cut (2.9-6.9) the pause runs from
    // 2 to 7 and 0.6 s of what the cut left of it (2-2.9, 6.9-7) stays.
    let c = chunks(&["a", "b", "c", "d"]);
    let spans = |cuts: &Cuts| -> Vec<(f64, f64, f64)> {
        plan(cuts, &c, 9.0)
            .iter()
            .map(|s| (s.start, s.end, s.speed))
            .collect()
    };
    let mut cuts = Cuts {
        schema_version: 1,
        pause_max_s: Some(0.6),
        ops: vec![Op {
            id: 1,
            why: "retake".into(),
            ranges: vec![chunk_span(&c, 2, 3, 9.0)],
            restore: false,
            mute: false,
        }],
        ..Cuts::default()
    };
    assert_eq!(
        spans(&cuts),
        [
            (0.0, 0.3, 1.0),
            (0.7, 2.3, 1.0),
            (2.7, 2.9, 1.0),
            (6.9, 8.3, 1.0),
            (8.7, 9.0, 1.0)
        ]
    );
    // Played faster, the middle of a pause stays in: 0.4 s of it at 4x.
    cuts.pause_speed = Some(4.0);
    let fast = plan(&cuts, &c, 9.0);
    assert_eq!((fast[1].start, fast[1].end, fast[1].speed), (0.3, 0.7, 4.0));
    // A second of the recording in the edit: cut ones stand where the cut is.
    let two =
        [(0.0, 2.0, 1.0), (4.0, 8.0, 2.0)].map(|(start, end, speed)| Seg { start, end, speed });
    assert_eq!(
        [1.0, 3.0, 6.0, 9.0].map(|t| on_edit(&two, t)),
        [1.0, 2.0, 3.0, 4.0]
    );
    assert!((length(&fast) - (0.3 + 0.1 + 1.6 + 0.1 + 0.2 + 1.4 + 0.1 + 0.3)).abs() < 1e-9);
    // One pause with its own rule: the first stays as recorded.
    cuts.pause_speed = None;
    cuts.pause_overrides = vec![PauseRule {
        at: 0.5,
        max_s: None,
        speed: None,
    }];
    assert_eq!(spans(&cuts)[0], (0.0, 2.3, 1.0));
    // No rule, no pauses cut.
    let plain = Cuts {
        pause_max_s: None,
        pause_overrides: Vec::new(),
        ..cuts
    };
    assert_eq!(spans(&plain), [(0.0, 2.9, 1.0), (6.9, 9.0, 1.0)]);
    // A cut by times through the middle of chunk 2: both halves are speech still.
    assert_eq!(
        gaps(&c, &[[3.4, 3.6]], 9.0),
        [
            [0.0, 1.0],
            [2.0, 3.0],
            [3.4, 3.6],
            [4.0, 5.0],
            [6.0, 7.0],
            [8.0, 9.0]
        ]
    );
}

#[test]
fn cues_and_slow_chunks() {
    let mut c = chunks(&["दुबारा, दुबारा", "फिर से", "एक बात और कहनी है", "again"]);
    assert_eq!(cues(&c, &[]), [1, 2, 4]);
    assert!(slow(&c, &[]).is_empty());
    // Two seconds for two letters: something was left out.
    c[2].end = c[2].start + 2.0;
    c[2].text = "एक".into();
    assert_eq!(slow(&c, &[]), [3]);
}

#[test]
fn mumbles_are_short_and_unsure() {
    let c = chunks(&["हुआ है?", "यह एक पूरा वाक्य है?", "नहीं"]);
    assert_eq!(mumbles(&c, &[]), [1]);
    assert!(text(&c, &[], 1, 1).contains("(p.20)"));
}

#[test]
fn silences_are_shortened_and_the_rest_is_voiced() {
    let log = "[silencedetect @ 0x1] silence_start: 1.5\n[silencedetect @ 0x1] silence_end: 4.5 | silence_duration: 3\nsilence_start: 9\nsilence_end: 9.65 | x\n";
    let d = detected(log);
    assert_eq!(d, [[1.5, 4.5], [9.0, 9.65]]);
    assert_eq!(middle(d[0], &[], 0.6), [[1.8, 4.2]]);
    assert_eq!(
        voiced(&d, 0.0, 10.0),
        [[0.0, 1.5], [4.5, 9.0], [9.65, 10.0]]
    );
}

#[test]
fn noise_is_not_speech() {
    // Speech at 1-2 and 7-8; the "करते हैं" between is a breath: the pause runs 2-7.
    let c = chunks(&["एक बात", "~करते हैं", "~करते हैं", "एक बात और"]);
    assert_eq!(gaps(&c, &[], 9.0), [[0.0, 1.0], [2.0, 7.0], [8.0, 9.0]]);
    // The noise between is skipped: chunk 4 redoes chunk 1.
    let r = retakes(&c, &[]);
    assert_eq!((r.len(), r[0].first, r[0].last, r[0].keep), (1, 1, 1, 4));
    assert_eq!(text(&c, &[], 1, 9).lines().count(), 2);
    // As loud as speech: a short word Whisper doubted, kept.
    let c = chunks(&["एक बात", "!यानि", "एक बात और"]);
    assert_eq!(text(&c, &[], 1, 9).lines().count(), 3);
}

#[test]
fn unsure_finds_low_p() {
    let w: Words = serde_json::from_value(json!({"language": "hi", "model": "m", "segments": [
            {"start": 0.0, "end": 1.0, "text": "a b", "words": [
                {"w": "a", "start": 0.0, "end": 0.4, "p": 0.9},
                {"w": "b", "start": 0.5, "end": 1.0, "p": 0.2}]}]}))
    .unwrap();
    let u = unsure(&w, 0.5);
    assert_eq!(u.len(), 1);
    assert_eq!(u[0].at, "S1.2");
}

#[test]
fn a_term_fix_is_written_into_its_line() {
    let mut lines = chunks(&["we use rest, daily", "and rest"]);
    for (c, at) in lines.iter_mut().zip([1.0, 3.0]) {
        c.words = (c.text.split(' ').enumerate())
            .map(|(i, w)| ChunkWord {
                w: w.into(),
                s: at + 0.2 * i as f64,
                e: at + 0.2 * i as f64 + 0.2,
                p: 0.3,
            })
            .collect();
    }
    // The model chose the term for the first "rest" only.
    let fix = ac_post::Correction {
        t: 1.4,
        from: "rest,".into(),
        to: "Rust,".into(),
        p: Some(0.3),
        line: String::new(),
    };
    let fixed = take_terms(&mut lines, &[fix]);
    assert_eq!(fixed, [(1.4, "rest".to_owned(), "Rust".to_owned())]);
    assert_eq!(lines[0].text, "we use Rust, daily");
    assert_eq!(lines[0].words[2].w, "Rust,");
    assert_eq!(lines[1].text, "and rest");
}

#[test]
fn the_lines_are_the_transcript() {
    // Lines at 1-2, 3-4, 5-6 (noise) and 7-8 s; the pipeline heard two sentences.
    let mut lines = Chunks {
        language: "hi".into(),
        model: "m".into(),
        terms: String::new(),
        chunks: chunks(&["जीवन की", "अनित्यता", "~hm", "और"]),
        ..Default::default()
    };
    lines.chunks[1].words = vec![ChunkWord {
        w: "अनित्यता".into(),
        s: 3.1,
        e: 3.9,
        p: 0.7,
    }];
    let sentence = |start, end, emotion: &str| Sentence {
        start,
        end,
        text: "as the pipeline heard it".into(),
        words: Vec::new(),
        emotion: Some(emotion.into()),
        voice: None,
        ..Default::default()
    };
    let old = Words {
        language: "hi".into(),
        model: "whisper".into(),
        segments: vec![sentence(0.5, 3.8, "calm"), sentence(3.8, 6.0, "joy")],
        ..Default::default()
    };
    let w = sentences(&lines, Some(&old));
    let read: Vec<_> = w
        .segments
        .iter()
        .map(|s| (s.start, s.text.as_str(), s.emotion.as_deref()))
        .collect();
    // Every line that is speech, as it reads, with the emotion of the sentence said then.
    assert_eq!(
        read,
        [
            (1.0, "जीवन की", Some("calm")),
            (3.0, "अनित्यता", Some("calm")),
            (7.0, "और", None)
        ]
    );
    assert_eq!(
        (w.segments[1].words[0].start, w.segments[1].words[0].p),
        (3.1, Some(0.7))
    );
    // Written from itself it is the same: nothing to write again.
    let again = sentences(&lines, Some(&w));
    assert_eq!(
        serde_json::to_value(&again).unwrap(),
        serde_json::to_value(&w).unwrap()
    );
}

#[test]
fn lines_follow_the_clip_they_were_heard_from() {
    let line = |start: f64, heard| Chunk {
        start,
        end: start + 1.0,
        text: "a".into(),
        p: 1.0,
        no_speech: 0.0,
        db: 0.0,
        words: Vec::new(),
        heard,
        ..Default::default()
    };
    let tag = Heard {
        clip: "v".into(),
        offset: 20.0,
        from: 0.0,
        to: 8.0,
    };
    let mut lines = vec![
        line(1.0, None),
        line(21.0, Some(tag.clone())),
        line(26.0, Some(tag)),
    ];
    let mut clip = Said {
        id: "v".into(),
        voice: true,
        start: 30.0,
        end: 34.0,
        from: 0.0,
        speed: 1.0,
    };
    // Moved ten seconds on and trimmed to four: one line goes along, one is cut off.
    assert!(follow(&mut lines, std::slice::from_ref(&clip), &[]).is_empty());
    let starts: Vec<f64> = lines.iter().map(|c| c.start).collect();
    assert_eq!(starts, [1.0, 31.0]);
    // Drawn out again, it is heard again; deleted, its lines leave.
    clip.end = 38.0;
    assert_eq!(follow(&mut lines, &[clip], &[]), [0]);
    assert!(follow(&mut lines, &[], &[]).is_empty());
    assert_eq!(lines.len(), 1);
}

#[test]
fn a_trim_to_the_playhead_cuts_no_word_in_half() {
    let mut line = chunks(&["we take the train"]).remove(0);
    (line.start, line.end) = (10.0, 14.0);
    line.words = (0..4)
        .map(|i| ChunkWord {
            w: "x".into(),
            s: 10.0 + f64::from(i),
            e: 10.8 + f64::from(i),
            p: 1.0,
        })
        .collect();
    let lines = [line];
    assert_eq!(beside(&lines, 11.1, true, true).unwrap(), [10.0, 11.0]);
    assert_eq!(beside(&lines, 11.1, true, false).unwrap(), [10.0, 11.1]);
    assert_eq!(beside(&lines, 11.6, false, true).unwrap(), [11.8, 14.0]);
    assert_eq!(beside(&lines, 12.9, false, true).unwrap(), [12.9, 14.0]); // between words
    assert!(beside(&lines, 15.0, true, true).is_err());
}

/// The voice waits 4 s in the pause between two lines, 1 s of which is shortened away.
#[test]
fn a_wait_lasts_and_everything_after_it_comes_later() {
    let c = chunks(&["a", "b", "c"]); // 1 to 2, 3 to 4, 5 to 6
    let mut cuts = Cuts {
        schema_version: 1,
        pause_max_s: Some(0.5),
        ..Cuts::default()
    };
    let without = plan(&cuts, &c, 7.0);
    cuts.waits.push(Wait { at: 2.5, len: 4.0 });
    let with = plan(&cuts, &c, 7.0);
    let wait: Vec<&Seg> = with.iter().filter(|s| s.waits()).collect();
    assert_eq!(wait.len(), 1);
    assert!((length(&with) - length(&without) - 4.0).abs() < 1e-6);
    // The word at 3 s is 4 s later, and the one before the wait where it was.
    assert!((on_edit(&with, 3.0) - on_edit(&without, 3.0) - 4.0).abs() < 1e-6);
    assert!((on_edit(&with, 1.5) - on_edit(&without, 1.5)).abs() < 1e-6);
    // Cut out with what is around it, it is gone, and back when the cut is taken back.
    cuts.ops.push(Op {
        id: 1,
        why: "a".into(),
        ranges: vec![[1.9, 3.5]],
        restore: false,
        mute: false,
    });
    assert!(plan(&cuts, &c, 7.0).iter().all(|s| !s.waits()));
}

/// Thirty sentences with their fillers marked by hand: `[um]` means nothing, `{like}` may be
/// meant. A `|` is a pause.
const SAID: [(&str, &str); 30] = [
    ("en", "[um] | today we look at the parser"),
    ("en", "it reads the file | [uh] | line by line"),
    ("en", "and then [um] | it stops"),
    ("en", "I like it"),
    ("en", "I like the way | it looks"),
    ("en", "it was | {like} | ten degrees outside"),
    ("en", "it looks like a boat"),
    ("en", "so we went home"),
    ("en", "{so} | what does this do"),
    ("en", "you know the answer"),
    ("en", "it is | {you know} | not that hard"),
    ("en", "do you know | what this is"),
    ("en", "turn right at the sign"),
    ("en", "the box on the right | is empty"),
    ("en", "{basically} | it is a list"),
    ("en", "this is basically a list"),
    ("en", "I mean what I say"),
    ("en", "the error is | {I mean} | the warning is here"),
    ("en", "we need | [erm] | two more"),
    ("en", "[uh] | [um] | where was I"),
    ("en", "it works well"),
    ("hi", "[उम] | आज हम पार्सर देखेंगे"),
    ("hi", "ये फाइल | [उम्म] | लाइन से पढ़ता है"),
    ("hi", "इसका मतलब क्या है"),
    ("hi", "ये थोड़ा | {मतलब} | मुश्किल है"),
    ("hi", "वो घर गया"),
    ("hi", "तो हम चलते हैं"),
    ("hi", "iska matlab kya hai"),
    ("hi", "ye thoda | {matlab} | mushkil hai"),
    ("hi", "[um] | phir hum chale gaye"),
];

#[test]
fn nine_of_ten_fillers_are_found_and_no_wrong_one_is_sure() {
    let none = ac_post::fillers::Fillers::default();
    let (mut want, mut got, mut wrong) = (0, 0, Vec::new());
    for (language, said) in SAID {
        let mut at = 5.0;
        let mut c = Chunk {
            start: at,
            end: at,
            text: String::new(),
            p: 0.9,
            no_speech: 0.0,
            db: 0.0,
            words: Vec::new(),
            heard: None,
            ..Default::default()
        };
        let mut marked: Vec<(f64, bool)> = Vec::new();
        let mut inside = false;
        for w in said.split(' ') {
            if w == "|" {
                at += 0.3;
                continue;
            }
            if w.starts_with(['[', '{']) {
                marked.push((at, w.starts_with('[')));
            }
            let sure = inside || w.starts_with(['[', '{']);
            inside = sure && !w.ends_with([']', '}']);
            c.words.push(ChunkWord {
                w: w.trim_matches(['[', ']', '{', '}']).into(),
                s: at,
                e: at + 0.28,
                p: 0.9,
            });
            at += 0.32;
        }
        c.end = at;
        c.text = c
            .words
            .iter()
            .map(|w| w.w.as_str())
            .collect::<Vec<_>>()
            .join(" ");
        let found = fillers(&[c], &[], &none.words(language));
        let here = |f: &Filler, m: f64| f.range[0] <= m + 0.01 && f.range[1] > m + 0.2;
        want += marked.len();
        got += marked
            .iter()
            .filter(|m| found.iter().any(|f| here(f, m.0) && f.sure == m.1))
            .count();
        for f in found
            .iter()
            .filter(|f| !marked.iter().any(|m| here(f, m.0)))
        {
            wrong.push((said, f.word.clone(), f.sure));
        }
    }
    assert!(got * 10 >= want * 9, "{got} of {want}");
    assert!(!wrong.iter().any(|w| w.2), "{wrong:?}");
    assert!(wrong.len() < 3, "{wrong:?}");
}
