use super::*;
use ac_template::chapters::{Chapter, ChapterKind};

#[test]
fn near_duplicates_normalise_equal() {
    assert_eq!(normalise("Why Rust?"), normalise("why rust"));
    assert_ne!(normalise("why rust"), normalise("why go"));
}

#[test]
fn chapters_reply_fits_latest_first() {
    let ch = |n: usize| Chapter {
        ts: format!("{n}:00"),
        title: "x".repeat(40),
        vod_t: n as f64 * 60.0,
        kind: ChapterKind::Checkpoint,
    };
    assert_eq!(chapters_reply(&[]), "No chapters yet");
    assert!(chapters_reply(&[ch(0), ch(1)]).starts_with("0:00"));
    let long = chapters_reply(&(0..10).map(ch).collect::<Vec<_>>());
    assert!(long.starts_with("9:00"), "{long}");
    assert!(long.chars().count() <= CHAPTERS_REPLY);
}
