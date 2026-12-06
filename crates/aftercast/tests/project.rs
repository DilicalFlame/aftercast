//! Projects: `aftercast project new` with an audio file makes the next episode of a series,
//! `post` runs without a YouTube video or a picture (VOD and calibration skipped, no
//! frames), and `render` cuts an audio item to `clip.m4a`. Needs ffmpeg; the transcript is a
//! fixture.

use std::fs;
use std::path::Path;
use std::process::Command;

use serde_json::{Value, json};

fn ok(cmd: &mut Command) -> String {
    let out = cmd.output().unwrap();
    assert!(
        out.status.success(),
        "{cmd:?}\n{}\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn read(path: &Path) -> Value {
    serde_json::from_str(&fs::read_to_string(path).unwrap()).unwrap()
}

#[test]
fn audio_project_posts_and_renders_audio_clips() {
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path().join("Streams");
    let bin = env!("CARGO_BIN_EXE_aftercast");
    let aftercast = || {
        let mut c = Command::new(bin);
        c.arg("--home").arg(&home);
        c
    };
    ok(aftercast().arg("init"));
    // No GPU venv here: the voice is not separated.
    let config = home.join("aftercast.toml");
    let toml = fs::read_to_string(&config).unwrap();
    fs::write(&config, toml.replace("\nclean = true", "\nclean = false")).unwrap();

    // Two WAVs that cannot simply be copied together: 44.1 kHz mono and 48 kHz stereo.
    let wav = tmp.path().join("voice over.wav");
    let wav2 = tmp.path().join("outro.wav");
    for (path, src) in [
        (&wav, "sine=f=330:d=20:sample_rate=44100"),
        (&wav2, "sine=f=440:d=10:sample_rate=48000"),
    ] {
        ok(Command::new("ffmpeg")
            .args(["-hide_banner", "-loglevel", "error", "-y"])
            .args(["-f", "lavfi", "-i", src, "-ac"])
            .arg(if path == &wav { "1" } else { "2" })
            .arg(path));
    }

    let out = ok(aftercast()
        .args(["project", "new", "--title", "Voice over"])
        .arg(&wav));
    assert!(out.contains("project "), "{out}");
    let state = fs::read_to_string(home.join("state/state.toml")).unwrap();
    assert!(state.contains("next_episode = 2"), "{state}");
    let sessions = ok(aftercast().args(["sessions", "--json"]));
    let sessions: Value = serde_json::from_str(&sessions).unwrap();
    let dir = Path::new(sessions[0]["path"].as_str().unwrap()).to_path_buf();
    let meta = fs::read_to_string(dir.join("session.toml")).unwrap();
    assert!(meta.contains("platform = \"local\""), "{meta}");
    assert!(meta.contains("video_id = \"\""), "{meta}");

    ok(aftercast().args(["project", "add"]).arg(&wav2));

    let words = json!({ "language": "en", "model": "fixture", "segments": [
        { "start": 2.0, "end": 5.0, "text": "hello and welcome",
          "words": [ { "w": "hello", "start": 2.0, "end": 2.5 },
                     { "w": "and", "start": 3.0, "end": 3.3 },
                     { "w": "welcome", "start": 4.0, "end": 5.0 } ] },
    ]});
    let words_path = tmp.path().join("words.json");
    fs::write(&words_path, words.to_string()).unwrap();
    let post = ok(aftercast()
        .arg("post")
        .env("AFTERCAST_TRANSCRIBE_FIXTURE", &words_path));
    for stage in ["vod", "calibrate"] {
        assert!(
            post.lines()
                .any(|l| l.trim().starts_with(stage) && l.contains("no YouTube video")),
            "{post}"
        );
    }
    let master = read(&dir.join("media/master.json"));
    assert_eq!(master["path"], "media/master.m4a", "{master}");
    assert!(
        (master["duration_s"].as_f64().unwrap() - 30.0).abs() < 0.2,
        "{master}"
    );
    let frames = read(&dir.join("derived/frames.json"));
    assert_eq!(frames["frames"], json!([]));

    let suggestions = json!({
        "schema_version": 1,
        "session": dir.file_name().unwrap().to_string_lossy(),
        "items": [ { "id": "A1", "kind": "clip", "title": "Welcome", "slug": "welcome",
                     "ranges": [ { "start": 2.0, "end": 5.0 } ] } ]
    });
    fs::create_dir_all(dir.join("ai")).unwrap();
    fs::write(dir.join("ai/suggestions.json"), suggestions.to_string()).unwrap();
    let render = ok(aftercast().args(["render", "--captions", "burn"]));
    assert!(render.contains("1 rendered"), "{render}");
    let item = dir.join("out/clips/A1_welcome");
    assert!(item.join("clip.m4a").is_file(), "{render}");
    assert!(!item.join("clip.mp4").exists() && !item.join("thumb.jpg").exists());
    assert!(item.join("captions.srt").is_file());
    let meta = read(&item.join("meta.json"));
    let d = meta["duration_s"].as_f64().unwrap();
    assert!(
        (d - meta["expected_duration_s"].as_f64().unwrap()).abs() < 0.1,
        "{meta}"
    );

    // Edit: a cut renders out/<title>.m4a without it and keeps the piece in .trash/; undo
    // brings it back. The source is untouched.
    let probe = |path: &Path| -> f64 {
        ok(Command::new("ffprobe")
            .args([
                "-v",
                "error",
                "-show_entries",
                "format=duration",
                "-of",
                "csv=p=0",
            ])
            .arg(path))
        .trim()
        .parse()
        .unwrap()
    };
    let out_file = dir.join("out/voice-over.m4a");
    // Chunks as transcribe.py --chunks writes them (the test has no Whisper): a take, its
    // redo, a breath Whisper wrote words for, and the rest.
    let chunks = json!({ "language": "en", "model": "fixture", "chunks": [
        { "start": 2.0, "end": 3.0, "text": "hello there", "p": 0.9, "no_speech": 0.1 },
        { "start": 4.0, "end": 5.0, "text": "hello there again", "p": 0.9, "no_speech": 0.1 },
        { "start": 6.0, "end": 6.5, "text": "karte hain", "p": 0.7, "no_speech": 0.9 },
        { "start": 8.0, "end": 10.0, "text": "and welcome", "p": 0.9, "no_speech": 0.1 },
    ]});
    fs::write(dir.join("derived/chunks.json"), chunks.to_string()).unwrap();
    let retakes = ok(aftercast().args(["edit", "retakes"]));
    assert!(retakes.contains("R1 C1-C1 (2.0 s), keeps C2:"), "{retakes}");
    let edit = ok(aftercast().args(["edit", "cut", "C1", "25-27", "--why", "retake"]));
    assert!(edit.contains("cut #1 retake (2 ranges, 4.0 s)"), "{edit}");
    assert!((probe(&out_file) - 26.0).abs() < 0.1);
    assert!((probe(&dir.join(".trash/001-retake.m4a")) - 4.0).abs() < 0.1);
    let text = ok(aftercast().args(["edit", "text"]));
    assert_eq!(
        text,
        "C2 0:04.0 hello there again
C4 0:08.0 and welcome
"
    );
    let log = ok(aftercast().args(["edit", "log"]));
    assert!(log.contains("#1 retake 2 ranges 4.0 s"), "{log}");
    ok(aftercast().args(["edit", "undo"]));
    assert!((probe(&out_file) - 30.0).abs() < 0.1);
    assert!(!dir.join(".trash/001-retake.m4a").exists());
    assert!(wav.is_file());
    let bad = aftercast()
        .args(["edit", "cut", "C9", "--why", "x"])
        .output()
        .unwrap();
    assert!(!bad.status.success());
}
