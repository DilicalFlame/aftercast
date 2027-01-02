use super::*;
use crate::seq::{Clip, Track};

fn clock() -> Clock {
    let seg = |start, end| edit::Seg {
        start,
        end,
        speed: 1.0,
    };
    Clock {
        plan: vec![seg(0.0, 10.0), seg(20.0, 50.0)],
        recorded: 50.0,
    }
}

#[test]
fn what_ffmpeg_says_becomes_faults_once() {
    let said = "[blackdetect @ 1] black_start:0 black_end:1 black_duration:1\n\
        [blackdetect @ 1] black_start:5 black_end:8 black_duration:3\n\
        lavfi.freezedetect.freeze_start: 4.9\nlavfi.freezedetect.freeze_end: 8\n\
        lavfi.freezedetect.freeze_start: 12\nlavfi.freezedetect.freeze_end: 24\n\
        lavfi.freezedetect.freeze_start: 26\n\
        [silencedetect @ 2] silence_start: 30\n\
        [silencedetect @ 2] silence_end: 42.5 | silence_duration: 12.5\n";
    let print = |key: &str, of: &dyn Fn(f64) -> f64, step: f64| {
        (0..)
            .map(|i| f64::from(i) * step)
            .take_while(|t| *t < 40.0)
            .fold(String::new(), |s, t| {
                s + &format!("frame:1    pts:1       pts_time:{t}\n{key}={}\n", of(t))
            })
    };
    // A cut, which is no flashing, and a second of it.
    let flash = |t: f64| {
        if (20.0..21.0).contains(&t) {
            19.0
        } else if t == 3.0 {
            20.0
        } else {
            0.2
        }
    };
    let loud = |t: f64| {
        if (33.0..35.0).contains(&t) {
            -8.0
        } else {
            -20.0
        }
    };
    let (flash, loud) = (print("b", &flash, 0.1), print("s", &loud, 0.1));
    let got = heard_and_seen(said, &flash, &loud, 40.0, |t| t > 30.0);
    let kinds: Vec<(&str, f64, bool)> = got.iter().map(|f| (f.0, f.1[0], f.3)).collect();
    let want = [
        ("black", 5.0, true),
        ("still", 12.0, false),
        ("silent", 30.0, true),
        ("flash", 20.0, true),
        ("loud", 32.7, false),
    ];
    assert_eq!(kinds.len(), want.len(), "{kinds:?}");
    for (k, w) in kinds.iter().zip(want) {
        assert!(
            k.0 == w.0 && (k.1 - w.1).abs() < 0.15 && k.2 == w.2,
            "{k:?} {w:?}"
        );
    }
}

#[test]
fn the_timeline_says_what_is_missing_empty_and_over_the_edge() {
    let track = |id: &str, kind| Track::new(id, kind, id);
    let clip = |id: &str, track: &str, text: &str| Clip {
        text: text.to_owned(),
        ..Clip::new(id, track, 22.0, 24.0)
    };
    let s = Sequence {
        tracks: vec![track("v1", TrackKind::Video), track("w1", TrackKind::Words)],
        clips: vec![
            Clip {
                file: Some("imports/gone.png".into()),
                ..clip("c1", "v1", "")
            },
            clip("c2", "w1", " "),
            Clip {
                place: Some([0.7, 0.9, 0.5, 0.0]),
                ..clip("c3", "v1", "A title")
            },
            Clip {
                place: Some([0.1, 0.1, 0.5, 0.0]),
                ..clip("c4", "v1", "Inside")
            },
        ],
        ..Sequence::default()
    };
    let got = of_timeline(&s, &clock(), &HashMap::new());
    let kinds: Vec<&str> = got.iter().map(|f| f.kind.as_str()).collect();
    assert_eq!(kinds, ["missing", "empty", "edge"]);
    // In the video it comes after the part that was cut out.
    assert_eq!((got[0].at, got[0].rec[0]), (12.0, 22.0));
    assert_eq!(
        got[2].fix["do"]["set"]["place"],
        json!([0.5, 0.9, 0.5, 0.0])
    );
}

#[test]
fn an_address_is_told_from_other_signs() {
    assert!(address("write to asha@example.com, please"));
    assert!(!address("@aftercast 5@9 a@b user@host"));
}
