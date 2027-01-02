//! What the editor shows and says is what the export has: the two frames of an open cut, and
//! when each word is heard after the voice waited. Needs ffmpeg.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use aftercast::editor::Desk;
use axum::body::Body;
use axum::extract::Request;
use http_body_util::BodyExt;

fn ok(cmd: &mut Command) -> String {
    let out = cmd.output().unwrap();
    let said = [&out.stdout[..], &out.stderr[..]].map(|o| String::from_utf8_lossy(o).into_owned());
    assert!(out.status.success(), "{cmd:?}\n{}", said.concat());
    said.concat()
}

fn ffmpeg(args: &[&str]) -> String {
    ok(Command::new("ffmpeg")
        .args(["-hide_banner", "-y"])
        .args(args))
}

/// How alike two pictures are, in dB.
fn alike(a: &Path, b: &Path) -> f64 {
    let (a, b) = (a.to_string_lossy(), b.to_string_lossy());
    let graph = "[0]scale=640:360[a];[1]scale=640:360[b];[a][b]psnr";
    let said = ffmpeg(&["-i", &a, "-i", &b, "-lavfi", graph, "-f", "null", "-"]);
    let at = said.rfind("average:").unwrap() + 8;
    let n: String = said[at..]
        .chars()
        .take_while(|c| !c.is_whitespace())
        .collect();
    n.parse().unwrap_or(f64::INFINITY)
}

/// A project of sound alone in a home of its own, its lines written: the home and its folder.
fn project(tmp: &Path, sound: &str) -> (PathBuf, PathBuf) {
    let wav = tmp.join("voice.wav");
    ffmpeg(&["-f", "lavfi", "-i", sound, wav.to_str().unwrap()]);
    project_of(tmp, &wav)
}

/// The same of a file that is there.
fn project_of(tmp: &Path, recording: &Path) -> (PathBuf, PathBuf) {
    let root = tmp.join("home");
    aftercast(&root, &["init"]);
    let config = root.join("aftercast.toml");
    let toml = fs::read_to_string(&config).unwrap();
    let toml = toml.replace("\nclean = true", "\nclean = false");
    fs::write(
        &config,
        toml.replace("encoder = \"auto\"", "encoder = \"processor\""),
    )
    .unwrap();
    let recording = recording.to_str().unwrap();
    aftercast(&root, &["project", "new", "--title", "Cut", recording]);
    let words = tmp.join("words.json");
    let none = r#"{"language":"en","model":"fixture","segments":[]}"#;
    fs::write(&words, none).unwrap();
    ok(Command::new(env!("CARGO_BIN_EXE_aftercast"))
        .arg("--home")
        .arg(&root)
        .arg("post")
        .env("AFTERCAST_TRANSCRIBE_FIXTURE", words));
    let year = fs::read_dir(root.join("sessions")).unwrap().next().unwrap();
    let dir = fs::read_dir(year.unwrap().path()).unwrap().next().unwrap();
    let dir = dir.unwrap().path();
    fs::create_dir_all(dir.join("imports")).unwrap();
    (root, dir)
}

fn aftercast(root: &Path, args: &[&str]) -> String {
    let mut c = Command::new(env!("CARGO_BIN_EXE_aftercast"));
    ok(c.arg("--home").arg(root).args(args))
}

fn video(dir: &Path) -> PathBuf {
    let full = fs::read_dir(dir.join("out/fulls")).unwrap().next().unwrap();
    full.unwrap().path().join("clip.mp4")
}

/// A "word" of 0.3 s in every second of the recording, and a video put in at 3.7 s, for which
/// the voice waits.
#[test]
fn every_word_after_a_wait_is_heard_when_the_edit_says() {
    use ac_render::edit;
    let tmp = tempfile::tempdir().unwrap();
    let words = "aevalsrc='0.5*sin(2*PI*440*t)*between(mod(t,1),0.2,0.5)':d=9:s=48000";
    let (root, dir) = project(tmp.path(), words);
    let to = dir.join("imports/a.mp4");
    let args = ["-f", "lavfi", "-i", "testsrc=r=30:d=2:s=640x360"];
    ffmpeg(&[&args[..], &["-pix_fmt", "yuv420p", to.to_str().unwrap()]].concat());
    let put = ["clip", "insert", "imports/a.mp4", "--at", "3.7", "--voice"];
    aftercast(&root, &put);
    aftercast(&root, &["board", "render"]);
    let plan = edit::plan(&edit::load(&dir).unwrap(), &[], 9.0);
    assert!((edit::length(&plan) - 10.98).abs() < 0.001, "{plan:?}");
    // The edit's own file, and the whole video, which is put together from what was made.
    fs::write(
        dir.join("derived/chunks.json"),
        r#"{"language":"en","model":"fixture","chunks":[]}"#,
    )
    .unwrap();
    fs::write(
        dir.join("ai/suggestions.json"),
        r#"{"schema_version":1,"session":"x","items":[]}"#,
    )
    .unwrap();
    let edit_file = video(&dir);
    aftercast(&root, &["board", "render", "--draft"]);
    aftercast(&root, &["render", "--ids", "full"]);
    for made in [edit_file, dir.join("out/fulls/full_full/clip.mp4")] {
        let look = "silencedetect=n=-40dB:d=0.3";
        let said = ffmpeg(&["-i", made.to_str().unwrap(), "-af", look, "-f", "null", "-"]);
        let heard: Vec<f64> = (said.split("silence_end: ").skip(1))
            .map(|s| s.split_whitespace().next().unwrap().parse().unwrap())
            .collect();
        for word in 1..9 {
            let at = edit::on_edit(&plan, f64::from(word) + 0.2);
            let near = heard.iter().any(|h| (h - at).abs() < 1.0 / 30.0);
            assert!(near, "{made:?}: {word}.2 s should be at {at:.3}: {heard:?}");
        }
    }
}

/// Two different sounds on one track crossed for a second: as loud in the middle as beside it.
#[test]
fn two_sounds_cross_without_a_dip() {
    let tmp = tempfile::tempdir().unwrap();
    let (root, dir) = project(tmp.path(), "sine=f=100:d=8:sample_rate=48000,volume=0.01");
    let mut ids = Vec::new();
    for (name, hertz, at) in [("a", 440, "0"), ("b", 1000, "3")] {
        let to = dir.join(format!("imports/{name}.wav"));
        let sound = format!("sine=f={hertz}:d=6:sample_rate=48000");
        ffmpeg(&["-f", "lavfi", "-i", &sound, to.to_str().unwrap()]);
        let file = format!("imports/{name}.wav");
        let said = aftercast(&root, &["clip", "add", &file, "--at", at, "--track", "a2"]);
        ids.push(said.rsplit(' ').next().unwrap().trim().to_owned());
    }
    // The one ends at 3 and the other begins there, a second into its file.
    aftercast(&root, &["clip", "trim", &ids[0], "--end-at", "3"]);
    aftercast(&root, &["clip", "slip", &ids[1], "--by", "1"]);
    aftercast(&root, &["clip", "cross", &ids[1], "--len", "1"]);
    aftercast(&root, &["board", "render"]);
    let made = video(&dir);
    let level = |from: f64| -> f64 {
        let cut = format!("atrim={from}:{},volumedetect", from + 0.1);
        let said = ffmpeg(&["-i", made.to_str().unwrap(), "-af", &cut, "-f", "null", "-"]);
        let (_, db) = said.split_once("mean_volume: ").unwrap();
        db.split(' ').next().unwrap().parse().unwrap()
    };
    let beside = level(2.2);
    for k in 0..10 {
        let at = 2.5 + f64::from(k) / 10.0;
        let now = level(at);
        assert!((now - beside).abs() < 1.0, "{at}: {now} beside {beside}");
    }
}

/// One frame of a video, as it stands `at` seconds into it.
fn frame(of: &Path, at: f64, to: PathBuf) -> PathBuf {
    let at = format!("{at:.4}");
    let of = of.to_str().unwrap();
    ffmpeg(&["-ss", &at, "-i", of, "-frames:v", "1", to.to_str().unwrap()]);
    to
}

/// A video that counts its frames and clicks at every half second, its whole pictures far
/// apart: at half its speed, standing still, laid over another, higher, and found by its sound.
#[test]
fn footage_plays_at_its_speed_and_stands_still() {
    let tmp = tempfile::tempdir().unwrap();
    let at = |name: &str| tmp.path().join(name);
    let (root, dir) = project(tmp.path(), "sine=f=100:d=20:sample_rate=48000,volume=0.001");
    let run = |args: &[&str]| aftercast(&root, args);
    let file = dir.join("imports/a.mp4");
    let clicks = "aevalsrc='0.8*sin(2*PI*440*t)*lt(mod(t,1)-0.5,0.1)*gt(mod(t,1),0.5)\
                  *(0.3+0.7*mod(floor(t)*7,5)/4)':d=8:s=48000";
    let src = ["-f", "lavfi", "-i", "testsrc=r=30:d=8:s=640x360"];
    let how = ["-g", "250", "-pix_fmt", "yuv420p", file.to_str().unwrap()];
    ffmpeg(&[&src[..], &["-f", "lavfi", "-i", clicks], &how].concat());
    let made = |said: String| -> Vec<String> {
        let ids = said.lines().filter_map(|l| l.strip_prefix("made "));
        ids.map(str::to_owned).collect()
    };
    // From 1 s in, at half its speed: its click at 1.5 is heard at 1, and the next at 3.
    let ids = made(run(&[
        "clip",
        "add",
        "imports/a.mp4",
        "--at",
        "0",
        "--track",
        "v1",
    ]));
    run(&["clip", "trim", &ids[0], "--end-at", "6"]);
    run(&["clip", "slip", &ids[0], "--by", "1"]);
    run(&["clip", "speed", &ids[0], "--percent", "50"]);
    // It stands still on what is seen at 4 s, for two seconds.
    let still = made(run(&["clip", "freeze", &ids[0], "--at", "4"]));
    // Over it, from a second between two whole pictures.
    let over = made(run(&[
        "clip",
        "add",
        "imports/a.mp4",
        "--at",
        "9",
        "--track",
        "v2",
    ]));
    run(&["clip", "trim", &over[0], "--end-at", "11"]);
    run(&["clip", "slip", &over[0], "--by", "4.5"]);
    run(&["board", "render"]);
    let video = video(&dir);
    let alike = |t: f64, second: f64| {
        let seen = frame(&video, t, at("seen.png"));
        alike(&seen, &frame(&file, second, at("want.png")))
    };
    for (t, second) in [
        (1.0, 1.5),
        (3.0, 2.5),
        (4.0, 3.0),
        (5.5, 3.0),
        (8.0, 4.0),
        (9.5, 5.0),
    ] {
        let db = alike(t, second);
        assert!(
            db > 30.0,
            "{t} s should show {second} s of the file: {db} dB\n{still:?}"
        );
    }
    let look = "silencedetect=n=-45dB:d=0.3";
    let heard = ffmpeg(&[
        "-i",
        video.to_str().unwrap(),
        "-af",
        look,
        "-f",
        "null",
        "-",
    ]);
    for click in [1.0, 3.0] {
        let near = heard.split("silence_end: ").skip(1).any(|s| {
            let t: f64 = s.split_whitespace().next().unwrap().parse().unwrap();
            (t - click).abs() < 1.0 / 30.0
        });
        assert!(near, "a click should be heard at {click}: {heard}");
    }

    // Twelve half tones up is twice as high, and as long.
    let timeline = dir.join("ai/timeline.json");
    let all: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&timeline).unwrap()).unwrap();
    for c in all["clips"].as_array().unwrap() {
        run(&["clip", "remove", c["id"].as_str().unwrap()]);
    }
    let tone = dir.join("imports/tone.wav");
    let sine = "sine=f=440:d=4:sample_rate=48000";
    ffmpeg(&["-f", "lavfi", "-i", sine, tone.to_str().unwrap()]);
    let id = made(run(&[
        "clip",
        "add",
        "imports/tone.wav",
        "--at",
        "0",
        "--track",
        "a2",
    ]));
    run(&["clip", "set", &id[0], "pitch=12"]);
    run(&["board", "render"]);
    let level = |hertz: u32, from: f64| -> f64 {
        let cut = format!(
            "atrim={from}:{},bandpass=f={hertz}:w=60,volumedetect",
            from + 0.3
        );
        let said = ffmpeg(&[
            "-i",
            video.to_str().unwrap(),
            "-af",
            &cut,
            "-f",
            "null",
            "-",
        ]);
        let (_, db) = said.split_once("mean_volume: ").unwrap();
        db.split(' ').next().unwrap().parse().unwrap()
    };
    assert!(level(880, 2.0) > level(440, 2.0) + 20.0);
    assert!(
        (level(880, 3.6) - level(880, 2.0)).abs() < 2.0,
        "it ended early"
    );

    // The same sound in another file, 1.25 s later there.
    let late = dir.join("imports/late.mp4");
    let pad = [
        "-i",
        file.to_str().unwrap(),
        "-vf",
        "tpad=start_duration=1.25",
    ];
    ffmpeg(&[&pad[..], &["-af", "adelay=1250", late.to_str().unwrap()]].concat());
    let id = made(run(&[
        "clip",
        "add",
        "imports/a.mp4",
        "--at",
        "0",
        "--track",
        "v1",
    ]));
    run(&["clip", "trim", &id[0], "--end-at", "5"]);
    run(&["clip", "slip", &id[0], "--by", "1"]);
    run(&["clip", "replace", &id[0], "imports/late.mp4", "--by-sound"]);
    let all: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&timeline).unwrap()).unwrap();
    for c in all["clips"].as_array().unwrap() {
        if id.contains(&c["id"].as_str().unwrap().to_owned()) {
            assert_eq!(c["file"], "imports/late.mp4");
            let from = c["from"].as_f64().unwrap();
            assert!((from - 2.25).abs() < 0.02, "{from}");
        }
    }
}

/// A file of 60 pictures a second with two sound tracks, read as 30, turned, and the other
/// track heard; and the cuts found in one that has seven, and none where it only fades.
#[test]
fn a_file_is_read_as_it_is_told_and_its_cuts_are_found() {
    let tmp = tempfile::tempdir().unwrap();
    let at = |name: &str| tmp.path().join(name);
    let (root, dir) = project(tmp.path(), "sine=f=100:d=20:sample_rate=48000,volume=0.001");
    let run = |args: &[&str]| aftercast(&root, args);
    let file = dir.join("imports/fast.mp4");
    let src = "testsrc=r=60:d=3:s=640x360";
    ffmpeg(&[
        "-f",
        "lavfi",
        "-i",
        src,
        "-f",
        "lavfi",
        "-i",
        "sine=f=300:d=3",
        "-f",
        "lavfi",
        "-i",
        "sine=f=2000:d=3",
        "-map",
        "0",
        "-map",
        "1",
        "-map",
        "2",
        "-pix_fmt",
        "yuv420p",
        file.to_str().unwrap(),
    ]);
    run(&["clip", "files"]);
    let shelf = dir.join("ai/media.json");
    let read = |p: &Path| -> serde_json::Value {
        serde_json::from_str(&fs::read_to_string(p).unwrap()).unwrap()
    };
    let mut list = read(&shelf);
    let of = &mut list["files"]["imports/fast.mp4"];
    assert_eq!((&of["fps"], &of["sounds"]), (&60.0.into(), &2.into()));
    of["read"] = serde_json::json!({"fps": 30.0, "turn": 180, "sound": 1});
    fs::write(&shelf, list.to_string()).unwrap();
    let put = [
        "clip",
        "add",
        "imports/fast.mp4",
        "--at",
        "0",
        "--track",
        "v1",
    ];
    let id = run(&put)
        .lines()
        .find_map(|l| l.strip_prefix("made ").map(str::to_owned))
        .unwrap();
    let listed = run(&["clip", "list"]);
    assert!(listed.contains("6.000"), "three seconds are six: {listed}");
    run(&["board", "render"]);
    let video = video(&dir);
    let seen = frame(&video, 4.0, at("seen.png"));
    let want = at("want.png");
    let turned = frame(&file, 2.0, at("as it is.png"));
    ffmpeg(&[
        "-i",
        turned.to_str().unwrap(),
        "-vf",
        "hflip,vflip",
        want.to_str().unwrap(),
    ]);
    assert!(alike(&seen, &want) > 30.0, "{}", alike(&seen, &want));
    let level = |hertz: u32| -> f64 {
        let cut = format!("atrim=4:5.5,bandpass=f={hertz}:w=60,volumedetect");
        let said = ffmpeg(&[
            "-i",
            video.to_str().unwrap(),
            "-af",
            &cut,
            "-f",
            "null",
            "-",
        ]);
        let (_, db) = said.split_once("mean_volume: ").unwrap();
        db.split(' ').next().unwrap().parse().unwrap()
    };
    assert!(level(2000) > level(300) + 20.0);
    run(&["clip", "remove", &id]);

    // Eight pictures of a second each, then one that fades to black for three.
    let eight = (0..8).fold(String::new(), |g, n| {
        let hue = n * 47;
        g + &format!(
            "testsrc2=r=30:d=1:s=640x360,hue=h={hue}:b={}[c{n}];",
            (n % 3) - 1
        )
    });
    let names: String = (0..8).map(|n| format!("[c{n}]")).collect();
    let graph = format!(
        "{eight}testsrc2=r=30:d=3:s=640x360,hue=h=329:b=0,fade=t=out:d=3[c8];\
         {names}[c8]concat=n=9[v]"
    );
    let cuts = dir.join("imports/cuts.mp4");
    let how = ["-map", "[v]", "-pix_fmt", "yuv420p", cuts.to_str().unwrap()];
    ffmpeg(&[&["-filter_complex", graph.as_str()][..], &how].concat());
    let put = [
        "clip",
        "add",
        "imports/cuts.mp4",
        "--at",
        "0",
        "--track",
        "v1",
    ];
    let id = run(&put)
        .lines()
        .find_map(|l| l.strip_prefix("made ").map(str::to_owned))
        .unwrap();
    run(&["clip", "scenes", &id, "--cut"]);
    let clips = read(&dir.join("ai/timeline.json"));
    let mut at: Vec<f64> = (clips["clips"].as_array().unwrap().iter())
        .filter(|c| c["file"] == "imports/cuts.mp4")
        .map(|c| c["start"].as_f64().unwrap())
        .collect();
    at.sort_by(f64::total_cmp);
    let want: Vec<f64> = (0..8).map(f64::from).collect();
    assert_eq!(at.len(), 8, "{at:?}");
    assert!(
        at.iter().zip(&want).all(|(a, b)| (a - b).abs() < 0.05),
        "{at:?}"
    );
}

/// The sound of a file as numbers, 8000 a second.
fn heard(file: &Path, tmp: &Path) -> Vec<f64> {
    let raw = tmp.join("heard.raw");
    let (from, to) = (file.to_str().unwrap(), raw.to_str().unwrap());
    ffmpeg(&["-i", from, "-ac", "1", "-ar", "8000", "-f", "s16le", to]);
    let bytes = fs::read(raw).unwrap();
    let all = bytes
        .chunks_exact(2)
        .map(|b| f64::from(i16::from_le_bytes([b[0], b[1]])));
    all.map(|v| v / 32768.0).collect()
}

/// A short of a filmed and of a spoken recording, exported as it always was and then from a
/// timeline of its own: the same. What is changed in that one is in no other.
#[test]
fn a_short_is_the_same_with_a_timeline_of_its_own() {
    for filmed in [true, false] {
        let tmp = tempfile::tempdir().unwrap();
        let rec = tmp.path().join(if filmed { "rec.mp4" } else { "rec.wav" });
        let tone = "aevalsrc='0.3*sin(2*PI*(200+20*t)*t)*between(mod(t,1),0.1,0.7)':d=20:s=48000";
        let mut made = vec!["-f", "lavfi", "-i", tone];
        if filmed {
            made.extend(["-f", "lavfi", "-i", "testsrc2=r=30:d=20:s=640x360"]);
            made.extend(["-pix_fmt", "yuv420p", "-g", "15"]);
        }
        made.push(rec.to_str().unwrap());
        ffmpeg(&made);
        let (root, dir) = project_of(tmp.path(), &rec);
        let run = |args: &[&str]| aftercast(&root, args);
        for (name, of) in [
            ("a.png", "mandelbrot=s=640x360"),
            ("b.wav", "sine=f=900:d=3"),
        ] {
            let to = dir.join("imports").join(name);
            let one = if name == "a.png" { "1" } else { "200" };
            ffmpeg(&[
                "-f",
                "lavfi",
                "-i",
                of,
                "-frames",
                one,
                to.to_str().unwrap(),
            ]);
        }
        let scene = [
            ("imports/a.png", "4", "9", "v1"),
            ("imports/b.wav", "5", "7", "a2"),
        ];
        for (file, from, to, track) in scene {
            run(&[
                "clip", "put", file, "--from", from, "--to", to, "--track", track,
            ]);
        }
        let (name, item) = (dir.file_name().unwrap().to_string_lossy(), |id: &str| {
            format!(
                r#"{{"id":"{id}","kind":"short","title":"Short {id}","slug":"short-{id}","captions":false,
                "keys_overlay":false,"vertical":{{"x":0.3}},"ranges":[{{"start":3.02,"end":6.5}},
                {{"start":8.2,"end":14.0,"speed":1.5}}]}}"#
            )
        });
        let list = format!(
            r#"{{"schema_version":1,"session":"{name}","items":[{},{}]}}"#,
            item("001"),
            item("002")
        );
        fs::write(dir.join("ai/suggestions.json"), list).unwrap();
        if !filmed {
            run(&["board", "render", "--draft"]); // the picture it is cut from
        }
        run(&["render"]);
        let out = |id: &str| dir.join(format!("out/shorts/{id}_short-{id}/clip.mp4"));
        let before = tmp.path().join("before.mp4");
        fs::copy(out("001"), &before).unwrap();
        let main = fs::read(dir.join("ai/timeline.json")).unwrap();

        // There and back: a timeline of its own that says what there was.
        run(&["clip", "--timeline", "001", "closer", "1.3"]);
        run(&["clip", "--timeline", "001", "closer", "--off"]);
        assert!(dir.join("ai/timelines/001.json").is_file());
        let other = fs::metadata(out("002")).unwrap().modified().unwrap();
        run(&["render"]);
        let len = |p: &Path| ac_len(p);
        assert!((len(&before) - len(&out("001"))).abs() < 0.04, "{filmed}");
        for at in [0.5, 2.0, 4.2, 6.0] {
            let was = frame(&before, at, tmp.path().join("was.png"));
            let is = frame(&out("001"), at, tmp.path().join("is.png"));
            assert!(
                alike(&was, &is) > 30.0,
                "{filmed} at {at}: {}",
                alike(&was, &is)
            );
        }
        let (a, b) = (heard(&before, tmp.path()), heard(&out("001"), tmp.path()));
        let loud = |v: &[f64]| (v.iter().map(|x| x * x).sum::<f64>() / v.len() as f64).sqrt();
        // A tenth of a second at a time. What is sped up (`atempo`) may begin a window of it,
        // some 20 ms, earlier or later: that is as loud as this where a tone begins.
        for (x, y) in a.chunks(1600).zip(b.chunks(1600)) {
            assert!(
                (loud(x) - loud(y)).abs() < 0.035,
                "{filmed}: {} {}",
                loud(x),
                loud(y)
            );
        }
        // Changed: only this one.
        run(&[
            "clip",
            "--timeline",
            "001",
            "extract",
            "--from",
            "1",
            "--to",
            "2",
        ]);
        run(&["render"]);
        let gone = len(&before) - len(&out("001"));
        assert!((gone - 1.0).abs() < 0.08, "{filmed}: {gone}");
        assert_eq!(other, fs::metadata(out("002")).unwrap().modified().unwrap());
        assert_eq!(main, fs::read(dir.join("ai/timeline.json")).unwrap());
    }
}

fn ac_len(p: &Path) -> f64 {
    let args = [
        "-v",
        "error",
        "-show_entries",
        "format=duration",
        "-of",
        "csv=p=0",
    ];
    ok(Command::new("ffprobe").args(args).arg(p))
        .trim()
        .parse()
        .unwrap()
}

/// Ways in with fields, as the made video has them: every kind can be made, a dip goes through
/// its colour, a wipe in the middle of the cut is half way there.
#[test]
fn a_way_in_looks_as_its_fields_say() {
    let tmp = tempfile::tempdir().unwrap();
    let (root, dir) = project(tmp.path(), "sine=f=100:d=60:sample_rate=48000,volume=0.001");
    let run = |args: &[&str]| aftercast(&root, args);
    for (name, colour) in [("blue", "blue"), ("green", "lime")] {
        let file = dir.join(format!("imports/{name}.png"));
        let src = format!("color=c={colour}:s=640x360");
        ffmpeg(&[
            "-f",
            "lavfi",
            "-i",
            &src,
            "-frames:v",
            "1",
            file.to_str().unwrap(),
        ]);
    }
    let ways = [
        "dip 1 colour=#c02060 at=middle",
        "wipe-left 1 at=middle soft=0.1",
        "push-up 1 ease=both",
        "whip-right 0.5 ease=out",
        "cover-down 0.5 ease=in",
        "reveal-left 0.5 ease=out",
        "iris 1 soft=0.2 at=before",
        "zoom 0.5 ease=both",
        "dissolve 1 ease=in",
        "flash 0.4 ease=out",
        "blur 0.5",
    ];
    for i in 0..=ways.len() {
        let file = format!("imports/{}.png", ["blue", "green"][i % 2]);
        let (a, b) = ((i * 3).to_string(), (i * 3 + 3).to_string());
        run(&[
            "clip", "put", &file, "--from", &a, "--to", &b, "--track", "v1",
        ]);
    }
    let all = ways.join(", ");
    run(&["clip", "ways", &all]);
    run(&["board", "render"]);
    let video = video(&dir);
    // The mean colour of the left or the right half at a second.
    let half = |t: f64, x: &str| -> Vec<u8> {
        let at = format!("{t:.3}");
        let cut = format!(
            "crop=iw/2-20:ih:{x}:0,scale=1:1:flags=area:in_color_matrix=bt709,format=rgb24"
        );
        let out = tmp.path().join("dot.raw");
        ffmpeg(&[
            "-ss",
            &at,
            "-i",
            video.to_str().unwrap(),
            "-frames:v",
            "1",
            "-vf",
            &cut,
            "-f",
            "rawvideo",
            out.to_str().unwrap(),
        ]);
        fs::read(out).unwrap()
    };
    let near = |got: Vec<u8>, want: [i32; 3]| {
        let far = got
            .iter()
            .zip(want)
            .map(|(a, b)| (i32::from(*a) - b).abs())
            .max()
            .unwrap();
        assert!(far < 30, "{got:?} is not {want:?}");
    };
    near(half(3.7, "0"), [0, 255, 0]);
    near(half(6.0, "0"), [0, 255, 0]);
    near(half(6.0, "iw/2+20"), [0, 0, 255]);
}

#[tokio::test(flavor = "multi_thread")]
async fn the_frames_of_an_open_cut_are_those_of_the_export() {
    let tmp = tempfile::tempdir().unwrap();
    let at = |name: &str| tmp.path().join(name);
    let (root, dir) = project(tmp.path(), "sine=f=330:d=8:sample_rate=48000");
    let aftercast = |args: &[&str]| aftercast(&root, args);
    let (home, config) = (ac_core::Home::new(&root), root.join("aftercast.toml"));

    // Two videos that count their frames, joined at the 91st frame.
    for (name, src) in [
        ("a", "testsrc=r=30:d=6:s=640x360"),
        ("b", "testsrc2=r=30:d=6:s=640x360"),
    ] {
        let to = dir.join(format!("imports/{name}.mp4"));
        let to = to.to_str().unwrap();
        ffmpeg(&["-f", "lavfi", "-i", src, "-pix_fmt", "yuv420p", to]);
    }
    let made = |out: String| out.rsplit(' ').next().unwrap().trim().to_owned();
    let add = |file: &str, at: &str| {
        made(aftercast(&[
            "clip", "add", file, "--at", at, "--track", "v1",
        ]))
    };
    let a = add("imports/a.mp4", "0");
    aftercast(&["clip", "ripple", &a, "--end", "3"]);
    let b = add("imports/b.mp4", "3");
    aftercast(&["clip", "slip", &b, "--by", "0.5"]);
    aftercast(&["board", "render"]);

    let frames = at("f%d.png");
    ffmpeg(&[
        "-i",
        video(&dir).to_str().unwrap(),
        "-vf",
        "select='between(n,87,92)'",
        "-fps_mode",
        "passthrough",
        frames.to_str().unwrap(),
    ]);
    let desk = Desk::new(&home, &config);
    let name = dir.file_name().unwrap().to_str().unwrap();
    for (clip, second, frame) in [(&a, 3.0 - 1.0 / 30.0, 89), (&b, 0.5, 90)] {
        let uri = format!("/p/{name}/media/frame?clip={clip}&at={second:.4}");
        let got = desk
            .call(Request::get(uri).body(Body::empty()).unwrap())
            .await;
        assert!(got.status().is_success());
        let still = at("still.jpg");
        fs::write(&still, got.into_body().collect().await.unwrap().to_bytes()).unwrap();
        let of = |n: u32| alike(&still, &at(&format!("f{}.png", n - 86)));
        let best = (87..=92).max_by(|x, y| of(*x).total_cmp(&of(*y)));
        assert_eq!(best, Some(frame), "{clip}");
    }
}

/// An export lands on the loudness that was asked for, whatever it starts from, and its peaks
/// stay below -1 dB. A sound on one side is in both after one change.
#[test]
fn an_export_is_as_loud_as_it_is_asked() {
    let tmp = tempfile::tempdir().unwrap();
    // Loud and quiet by turns, with sharp peaks, on the left alone.
    let sound = "aevalsrc='(0.05+0.3*gt(mod(t,4),2))*sin(2*PI*220*t)*(1+2*gt(mod(t,0.5),0.48))|0':s=48000:d=12";
    let (root, dir) = project(tmp.path(), sound);
    aftercast(&root, &["clip", "track", "voice", "--sides", "left"]);
    for target in [-14.0, -23.0] {
        aftercast(&root, &["edit", "loudness", &target.to_string()]);
        aftercast(&root, &["edit", "render"]);
        let out = fs::read_dir(dir.join("out")).unwrap().next().unwrap();
        let out = out.unwrap().path();
        let look = "ebur128=peak=true:framelog=quiet,astats=measure_perchannel=RMS_level:measure_overall=none";
        let said = ffmpeg(&["-i", out.to_str().unwrap(), "-af", look, "-f", "null", "-"]);
        let after = |key: &str| -> Vec<f64> {
            let found = said.split(key).skip(1);
            found
                .filter_map(|s| s.split_whitespace().next()?.parse().ok())
                .collect()
        };
        let (whole, peak) = (after(" I:")[0], after("Peak:")[0]);
        assert!((whole - target).abs() < 0.5, "{whole} for {target}");
        assert!(peak <= -1.0, "{peak}");
        let sides = after("RMS level dB:");
        assert!((sides[0] - sides[1]).abs() < 0.1, "{sides:?}");
    }
}

/// The mean level of `file` for a tenth of a second from `at`.
fn level(file: &Path, at: f64) -> f64 {
    let cut = format!("atrim={at}:{},volumedetect", at + 0.1);
    let said = ffmpeg(&["-i", file.to_str().unwrap(), "-af", &cut, "-f", "null", "-"]);
    let (_, db) = said.split_once("mean_volume: ").unwrap();
    db.split(' ').next().unwrap().parse().unwrap()
}

/// A level follows the line that was drawn, and music is down before the first word is said.
#[test]
fn a_sound_follows_its_line_and_steps_back_before_a_word() {
    let tmp = tempfile::tempdir().unwrap();
    let (root, dir) = project(
        tmp.path(),
        "sine=f=100:d=14:sample_rate=48000,volume=0.0005",
    );
    let line = |s: f64, e: f64| {
        format!(
            r#"{{"start":{s},"end":{e},"text":"a","p":1,"words":[{{"w":"a","s":{s},"e":{e},"p":1}}]}}"#
        )
    };
    fs::write(
        dir.join("derived/chunks.json"),
        format!(
            r#"{{"language":"en","model":"fixture","chunks":[{},{}]}}"#,
            line(6.0, 6.5),
            line(7.5, 8.5)
        ),
    )
    .unwrap();
    let to = dir.join("imports/a.wav");
    let sine = "sine=f=1000:d=14:sample_rate=48000";
    ffmpeg(&["-f", "lavfi", "-i", sine, to.to_str().unwrap()]);
    let add = ["clip", "add", "imports/a.wav", "--at", "0", "--track", "a3"];
    let said = aftercast(&root, &add);
    let id = said.rsplit(' ').next().unwrap().trim().to_owned();
    let made = || {
        aftercast(&root, &["board", "render"]);
        video(&dir)
    };
    aftercast(&root, &["clip", "set", &id, "duck=false"]);
    let plain = level(&made(), 2.0);
    aftercast(&root, &["clip", "set", &id, "duck=true"]);
    let out = made();
    // Down a quarter of a second before, through a pause of one second, and up after the last.
    for (at, db) in [
        (5.0, 0.0),
        (5.77, -6.0),
        (7.0, -6.0),
        (8.3, -6.0),
        (9.5, 0.0),
    ] {
        let now = level(&out, at) - plain;
        assert!((now - db).abs() < 0.5, "{at}: {now}, not {db}");
    }
    aftercast(&root, &["clip", "set", &id, "duck=false"]);
    aftercast(
        &root,
        &["clip", "gain", &id, "--at", "2=-3", "--at", "4=-18"],
    );
    let out = made();
    for (at, db) in [(1.0, -3.0), (2.95, -10.5), (3.45, -14.25), (9.0, -18.0)] {
        let now = level(&out, at) - plain;
        assert!((now - db).abs() < 0.5, "{at}: {now}, not {db}");
    }
}

/// A short sound that plays again and again goes on to the end of its clip, and fades there.
#[test]
fn a_sound_that_goes_round_fades_at_the_end_of_its_clip() {
    let tmp = tempfile::tempdir().unwrap();
    let (root, dir) = project(
        tmp.path(),
        "sine=f=100:d=10:sample_rate=48000,volume=0.0005",
    );
    let to = dir.join("imports/a.wav");
    ffmpeg(&[
        "-f",
        "lavfi",
        "-i",
        "sine=f=1000:d=1.5",
        to.to_str().unwrap(),
    ]);
    let add = ["clip", "add", "imports/a.wav", "--at", "0", "--track", "a3"];
    let said = aftercast(&root, &add);
    let id = said.rsplit(' ').next().unwrap().trim().to_owned();
    let set = [
        "clip",
        "set",
        &id,
        "loop=true",
        "duck=false",
        "end=8",
        "fade_out=2",
    ];
    aftercast(&root, &set);
    aftercast(&root, &["board", "render"]);
    let out = video(&dir);
    let plain = level(&out, 1.0);
    for (at, db) in [(4.0, 0.0), (5.9, 0.0), (6.95, -6.0), (8.5, -40.0)] {
        let now = (level(&out, at) - plain).max(-40.0);
        assert!((now - db).abs() < 1.0, "{at}: {now}, not {db}");
    }
}

/// With the room in the holes there is no moment without any sound between two words.
#[test]
fn the_room_is_heard_where_the_voice_waits() {
    let tmp = tempfile::tempdir().unwrap();
    let said = "aevalsrc='0.3*sin(2*PI*440*t)*between(mod(t,2),0.2,0.8)+0.004*(random(0)-0.5)':d=9:s=48000";
    let (root, dir) = project(tmp.path(), said);
    let to = dir.join("imports/a.mp4");
    let args = ["-f", "lavfi", "-i", "testsrc=r=30:d=2:s=640x360"];
    ffmpeg(&[&args[..], &["-pix_fmt", "yuv420p", to.to_str().unwrap()]].concat());
    aftercast(
        &root,
        &["clip", "insert", "imports/a.mp4", "--at", "3.5", "--voice"],
    );
    let silent = || {
        aftercast(&root, &["edit", "render"]);
        let out = fs::read_dir(dir.join("out")).unwrap();
        let out = out.map(|e| e.unwrap().path());
        let out = out.filter(|p| p.extension().is_some_and(|x| x == "m4a"));
        let look = "silencedetect=n=-75dB:d=0.05";
        let out = out.last().unwrap();
        let said = ffmpeg(&["-i", out.to_str().unwrap(), "-af", look, "-f", "null", "-"]);
        said.matches("silence_start").count()
    };
    assert_eq!(silent(), 1);
    aftercast(
        &root,
        &["clip", "do", r#"{"do":"whole","set":{"room":true}}"#],
    );
    assert_eq!(silent(), 0);
}

/// How loud one height is in `file` from `at` for half a second.
fn tone_at(file: &Path, hertz: u32, at: f64) -> f64 {
    let wide = (hertz / 50).max(2);
    let cut = format!(
        "atrim={at}:{},bandpass=f={hertz}:t=h:w={wide}:r=f64,bandpass=f={hertz}:t=h:w={wide}:r=f64,atrim=start={},volumedetect",
        at + 2.0,
        at + 1.0
    );
    let said = ffmpeg(&["-i", file.to_str().unwrap(), "-af", &cut, "-f", "null", "-"]);
    let (_, db) = said.split_once("mean_volume: ").unwrap();
    db.split(' ').next().unwrap().parse().unwrap()
}

fn sound_of(dir: &Path) -> PathBuf {
    let out = fs::read_dir(dir.join("out")).unwrap();
    let mut files = out.map(|e| e.unwrap().path());
    let found = files.find(|p| p.extension().is_some_and(|x| x == "m4a"));
    found.unwrap()
}

/// Hum goes, and the voice beside it stays; a whistle under it goes only where it was boxed.
#[test]
fn hum_goes_and_the_voice_stays() {
    let tmp = tempfile::tempdir().unwrap();
    // A voice of 130 Hz and what rings above it, a 50 Hz hum, and a whistle from 4 to 8 s.
    let ring: Vec<String> = (1..12)
        .map(|k| format!("0.08/{k}*sin(2*PI*{}*t)", 130 * k))
        .collect();
    let said = format!(
        "aevalsrc='{}+0.03*sin(2*PI*50*t)+0.01*sin(2*PI*150*t)+0.02*sin(2*PI*3000*t)*between(t,4,8)':d=12:s=48000",
        ring.join("+")
    );
    let (root, dir) = project(tmp.path(), &said);
    let made = || {
        aftercast(&root, &["edit", "render"]);
        sound_of(&dir)
    };
    assert!(aftercast(&root, &["edit", "repair"]).contains("hums at 50 Hz"));
    let heights = [50, 130, 260, 390, 1170, 3000];
    let levels = |f: &Path| heights.map(|h| tone_at(f, h, 5.0));
    let before = levels(&made());
    aftercast(&root, &["edit", "repair", "--hum"]);
    let after = levels(&made());
    let less: Vec<f64> = before.iter().zip(after).map(|(b, a)| b - a).collect();
    assert!(less[0] > 25.0, "{less:?}");
    assert!(less[1..].iter().all(|l| l.abs() < 1.0), "{less:?}");
    let boxed = r#"{"do":"whole","set":{"voice_chain":[{"name":"parts","values":{"boxes":[[4,8,2850,3150,-40]]}}]}}"#;
    aftercast(&root, &["clip", "do", boxed]);
    let out = made();
    let less: Vec<f64> = before
        .iter()
        .zip(levels(&out))
        .map(|(b, a)| b - a)
        .collect();
    assert!(less[5] > 25.0, "{less:?}");
    assert!(less[..5].iter().all(|l| l.abs() < 1.0), "{less:?}");
}

/// The takes of the voice are in step to the sample before they are mixed: what is alike in two
/// of them is as loud together as alone, up to the highest sounds.
#[test]
fn the_takes_of_a_voice_are_in_step() {
    let tmp = tempfile::tempdir().unwrap();
    let hiss = "anoisesrc=r=48000:a=0.3:seed=4:d=12";
    let (root, dir) = project(tmp.path(), hiss);
    let plain = level(&sound_rendered(&root, &dir), 5.0);
    // What a model gives back, late by some samples of its own,.
    let (voice, vocals) = (tmp.path().join("voice.wav"), dir.join("media/vocals.flac"));
    for (rate, late) in [
        (48000, "adelay=37S:all=1"),
        (48000, "atrim=start_sample=211"),
    ] {
        let f = format!("{late},aresample={rate}");
        let (voice, vocals) = (voice.to_str().unwrap(), vocals.to_str().unwrap());
        ffmpeg(&["-i", voice, "-af", &f, vocals]);
        aftercast(&root, &["edit", "repair", "--clean", "0.5"]);
        let both = level(&sound_rendered(&root, &dir), 5.0);
        assert!((both - plain).abs() < 0.3, "{late}: {both}, not {plain}");
        aftercast(&root, &["edit", "repair", "--clean", "0"]);
    }
}

fn sound_rendered(root: &Path, dir: &Path) -> PathBuf {
    aftercast(root, &["edit", "render"]);
    sound_of(dir)
}

/// Clicks go, in a pause as in a word, and nothing else does.
#[test]
fn clicks_go() {
    let tmp = tempfile::tempdir().unwrap();
    let click = "0.35*exp(-mod(n,24000)/4)*cos(1.3*mod(n,24000))*lt(mod(n,24000),14)";
    let said = |more: &str| {
        format!(
            "aevalsrc='0.1*sin(2*PI*220*t)*between(mod(t,2),0.3,1.3)+0.001*(random(0)-0.5){more}':d=12:s=48000"
        )
    };
    let (root, dir) = project(tmp.path(), &said(&format!("+{click}")));
    assert!(aftercast(&root, &["edit", "repair"]).contains("It clicks"));
    aftercast(&root, &["edit", "repair", "--clicks"]);
    let out = sound_rendered(&root, &dir);
    // What is left of it above the voice.
    let high = |f: &Path| {
        let look = "highpass=f=6000,highpass=f=6000,atrim=0.6:11,volumedetect";
        let said = ffmpeg(&["-i", f.to_str().unwrap(), "-af", look, "-f", "null", "-"]);
        let (_, db) = said.split_once("max_volume: ").unwrap();
        db.split(' ').next().unwrap().parse::<f64>().unwrap()
    };
    let (out, before) = (high(&out), high(&tmp.path().join("voice.wav")));
    assert!(before > -20.0 && out < before - 15.0, "{before}, {out}");
}

fn probed(file: &Path, what: &str) -> String {
    let mut c = Command::new("ffprobe");
    c.args([
        "-v",
        "error",
        "-show_entries",
        what,
        "-of",
        "default=nw=1:nk=1",
    ]);
    ok(c.arg(file))
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

#[test]
fn every_preset_makes_the_file_it_says_and_no_other() {
    let tmp = tempfile::tempdir().unwrap();
    let film = tmp.path().join("film.mp4");
    let film = film.to_str().unwrap();
    ffmpeg(&[
        "-f",
        "lavfi",
        "-i",
        "testsrc2=s=640x360:r=30:d=3",
        "-f",
        "lavfi",
        "-i",
        "sine=440:d=3",
        "-c:v",
        "libx264",
        "-pix_fmt",
        "yuv420p",
        "-c:a",
        "aac",
        film,
    ]);
    let (root, dir) = project_of(tmp.path(), Path::new(film));
    let export = |args: &[&str]| {
        let said = aftercast(&root, &[&["edit", "render"], args].concat());
        PathBuf::from(said.lines().last().unwrap())
    };
    for (preset, file, picture, sound) in [
        ("youtube", "clip.mp4", "h264", "aac"),
        ("podcast", "clip.m4a", "", "aac"),
        ("send", "clip.mp4", "h264", "aac"),
        ("h265", "clip.mp4", "hevc", "aac"),
        ("webm", "clip.webm", "vp9", "opus"),
        ("mkv", "clip.mkv", "h264", "flac"),
        ("prores", "clip.mov", "prores", "pcm_s24le"),
        ("dnxhr", "clip.mov", "dnxhd", "pcm_s24le"),
        ("gif", "clip.gif", "gif", ""),
        ("pictures", "00001.png", "png", ""),
        ("wav", "clip.wav", "", "pcm_s24le"),
        ("flac", "clip.flac", "", "flac"),
        ("mp3", "clip.mp3", "", "mp3"),
    ] {
        let out = export(&["--preset", preset, "--title", "समुद्र"]);
        assert_eq!(out.file_name().unwrap(), file, "{preset}");
        let codecs = [picture, sound].map(str::to_owned);
        let codecs = codecs.into_iter().filter(|c| !c.is_empty());
        let codecs: Vec<String> = codecs.collect();
        assert_eq!(
            probed(&out, "stream=codec_name"),
            codecs.join(" "),
            "{preset}"
        );
        if !["gif", "pictures"].contains(&preset) {
            let title = probed(&out, "format_tags=title");
            let title = if title.is_empty() {
                probed(&out, "stream_tags=title")
            } else {
                title
            };
            assert_eq!(title, "समुद्र", "{preset}");
        }
        if preset == "send" {
            assert_eq!(probed(&out, "stream=width,height"), "640 360");
        }
        // The one file, and nothing that was made on the way.
        let here = fs::read_dir(out.parent().unwrap()).unwrap();
        let clips = here.map(|e| e.unwrap().file_name().into_string().unwrap());
        let clips: Vec<String> = clips
            .filter(|n| n.starts_with("clip.") || n.starts_with("film."))
            .collect();
        assert_eq!(
            clips.len(),
            usize::from(preset != "pictures"),
            "{preset}: {clips:?}"
        );
    }
    // Two chapters, by their names, in sound and in a video.
    let home = ac_core::Home::new(root.clone());
    let desk = Desk::new(&home, &root.join("aftercast.toml"));
    let uri = format!(
        "/p/{}/api/publish/chapter",
        dir.file_name().unwrap().to_str().unwrap()
    );
    let chapter = r#"{"title":"दूसरा भाग","vod_t":1.5}"#;
    let ask = Request::post(uri)
        .header("content-type", "application/json")
        .header("x-aftercast", "1");
    let got = tokio::runtime::Runtime::new()
        .unwrap()
        .block_on(desk.call(ask.body(Body::from(chapter)).unwrap()));
    assert!(got.status().is_success());
    for preset in ["podcast", "mp3", "youtube"] {
        let names = probed(&export(&["--preset", preset]), "chapter_tags=title");
        assert!(
            names.ends_with("दूसरा भाग") && names.len() > 27,
            "{preset}: {names}"
        );
    }
    // A part begins with the frame it begins at, and one picture is that frame.
    let whole = video(&dir);
    let part = export(&["--from", "1.5", "--to", "2.5"]);
    let long: f64 = probed(&part, "format=duration").parse().unwrap();
    assert!((long - 1.0).abs() < 0.05, "{long}");
    let want = frame(&whole, 1.5, tmp.path().join("want.png"));
    let first = frame(&part, 0.0, tmp.path().join("first.png"));
    assert!(alike(&want, &first) > 30.0, "{}", alike(&want, &first));
    let one = export(&["--from", "1.5", "--frame"]);
    assert!(alike(&want, &one) > 30.0, "{}", alike(&want, &one));
}

#[test]
fn a_job_that_fails_leaves_the_rest_running() {
    let tmp = tempfile::tempdir().unwrap();
    let (root, dir) = project(tmp.path(), "sine=440:d=3");
    aftercast(&root, &["jobs", "add", "latest", "--preset", "mp3"]);
    aftercast(&root, &["jobs", "add", "latest", "--video", "999"]);
    aftercast(&root, &["jobs", "add", "latest", "--preset", "flac"]);
    aftercast(&root, &["jobs", "run"]);
    let list = aftercast(&root, &["jobs"]);
    let states = list.lines().filter(|l| !l.starts_with(' '));
    let states: Vec<&str> = states.filter_map(|l| l.split_whitespace().nth(1)).collect();
    assert_eq!(states, ["done", "failed", "done"], "{list}");
    assert!(list.contains("no item 999"), "{list}");
    let out = fs::read_dir(dir.join("out/fulls")).unwrap().next().unwrap();
    assert!(out.unwrap().path().join("flac/clip.flac").is_file());
}

#[test]
fn a_film_with_each_fault_once_gives_each_once() {
    let tmp = tempfile::tempdir().unwrap();
    let film = tmp.path().join("film.mp4");
    let film = film.to_str().unwrap();
    // Seconds 6 to 9 black, 12 to 14 flashing, 18 to 30 still; silent 32 to 37, loud 40 to 43.
    let picture = "testsrc2=s=640x360:r=30:d=46,\
        drawbox=c=black:t=fill:enable='between(t,6,9)',\
        geq=lum='if(between(T,12,14),if(mod(floor(T*12),2),235,16),lum(X,Y))':\
        cb='if(between(T,12,14),128,cb(X,Y))':cr='if(between(T,12,14),128,cr(X,Y))',\
        loop=loop=360:size=1:start=540,trim=duration=46,setpts=N/30/TB";
    let sound =
        "aevalsrc='if(between(t,32,37),0,if(between(t,40,43),0.7,0.05))*sin(440*2*PI*t)':d=46";
    ffmpeg(&[
        "-f",
        "lavfi",
        "-i",
        picture,
        "-f",
        "lavfi",
        "-i",
        sound,
        "-c:v",
        "libx264",
        "-pix_fmt",
        "yuv420p",
        "-c:a",
        "aac",
        "-shortest",
        film,
    ]);
    let (root, dir) = project_of(tmp.path(), Path::new(film));
    let run = |args: &[&str]| aftercast(&root, args);
    // One picture that goes, and a title over the edge.
    let gone = dir.join("imports/gone.png");
    ffmpeg(&[
        "-f",
        "lavfi",
        "-i",
        "color=red:s=64x64",
        "-frames:v",
        "1",
        gone.to_str().unwrap(),
    ]);
    run(&[
        "clip",
        "put",
        "imports/gone.png",
        "--from",
        "1",
        "--to",
        "2",
        "--track",
        "v1",
    ]);
    fs::remove_file(&gone).unwrap();
    let place = dir.join("ai/timeline.json");
    let mut seq: serde_json::Value = serde_json::from_slice(&fs::read(&place).unwrap()).unwrap();
    let more = serde_json::json!([
        { "id": "t1", "track": "v2", "start": 3.0, "end": 4.0, "text": "Over", "place": [0.8, 0.1, 0.5, 0.0] },
        { "id": "w1", "track": "w9", "start": 10.0, "end": 11.0 },
        { "id": "w2", "track": "w9", "start": 15.0, "end": 15.6,
          "text": "far too many words to be read in so little time by anybody" },
    ]);
    let clips = seq["clips"].as_array_mut().unwrap();
    clips.extend(more.as_array().unwrap().iter().cloned());
    let tracks = seq["tracks"].as_array_mut().unwrap();
    tracks.push(serde_json::json!({ "id": "w9", "kind": "words", "name": "Captions" }));
    fs::write(&place, seq.to_string()).unwrap();
    let hit = r#"[{"t":24.0,"source":"ocr","pattern_name":"key"}]"#;
    fs::write(dir.join("derived/secrets.json"), hit).unwrap();

    let look = |args: &[&str]| -> serde_json::Value {
        let said = run(&[&["edit", "check", "--json"], args].concat());
        serde_json::from_str(&said).unwrap()
    };
    let got = look(&[]);
    let of = |v: &serde_json::Value| -> Vec<(String, f64)> {
        let all = v["faults"].as_array().unwrap().iter();
        all.map(|f| {
            (
                f["kind"].as_str().unwrap().to_owned(),
                f["at"].as_f64().unwrap(),
            )
        })
        .collect()
    };
    let want = [
        ("missing", 1.0),
        ("edge", 3.0),
        ("black", 6.0),
        ("empty", 10.0),
        ("flash", 12.0),
        ("fast", 15.0),
        ("still", 18.0),
        ("secret", 24.0),
        ("silent", 32.0),
        ("loud", 40.0),
    ];
    let found = of(&got);
    assert_eq!(found.len(), want.len(), "{got}");
    for (f, w) in found.iter().zip(want) {
        assert!(f.0 == w.0 && (f.1 - w.1).abs() < 1.1, "{f:?} {w:?}");
    }
    assert_eq!(got["watched"], true);
    // It is meant: said no more.
    let key = got["faults"][2]["key"].as_str().unwrap();
    assert_eq!(
        of(&look(&["--quick", "--meant", key])).len(),
        want.len() - 1
    );
    assert!(!dir.join("derived/check").exists() && !dir.join("out").exists());
}

#[test]
fn what_goes_to_another_editor_comes_back_with_the_same_cuts() {
    let tmp = tempfile::tempdir().unwrap();
    let film = tmp.path().join("film.mp4");
    let film = film.to_str().unwrap();
    ffmpeg(&[
        "-f",
        "lavfi",
        "-i",
        "testsrc2=s=640x360:r=30:d=30",
        "-f",
        "lavfi",
        "-i",
        "sine=d=30",
        "-pix_fmt",
        "yuv420p",
        "-c:a",
        "aac",
        "-shortest",
        film,
    ]);
    let (root, dir) = project_of(tmp.path(), Path::new(film));
    for (name, len) in [("b", "20"), ("c", "9")] {
        let to = dir.join(format!("imports/{name}.mp4"));
        ffmpeg(&[
            "-f",
            "lavfi",
            "-i",
            "testsrc=s=640x360:r=25",
            "-f",
            "lavfi",
            "-i",
            "sine=f=300",
            "-t",
            len,
            "-pix_fmt",
            "yuv420p",
            "-c:a",
            "aac",
            to.to_str().unwrap(),
        ]);
    }
    let sequence = serde_json::json!({
        "tracks": [
            { "id": "v2", "kind": "video", "name": "Overlays" },
            { "id": "v1", "kind": "video", "name": "Scenes" },
            { "id": "a1", "kind": "audio", "name": "Voice +" },
            { "id": "a2", "kind": "audio", "name": "Effects" },
        ],
        "clips": [
            { "id": "p1", "track": "v1", "start": 1.0, "end": 4.0, "file": "imports/b.mp4", "from": 2.0 },
            { "id": "p2", "track": "v1", "start": 4.0, "end": 8.5, "file": "imports/c.mp4", "from": 1.5,
              "into": "dissolve 0.6 at=middle", "speed": 1.5 },
            { "id": "o1", "track": "v2", "start": 9.0, "end": 12.0, "file": "imports/b.mp4",
              "place": [0.6, 0.1, 0.3, 0.0], "opacity": 0.8 },
            { "id": "t1", "track": "v2", "start": 13.0, "end": 15.0, "text": "By the sea" },
            { "id": "s1", "track": "a2", "start": 2.0, "end": 9.0, "file": "imports/b.mp4", "gain": 0.5 },
            { "id": "s2", "track": "a2", "start": 8.0, "end": 16.0, "file": "imports/c.mp4", "speed": 0.5 },
        ],
        "markers": [{ "id": "m1", "at": 10.0, "words": "look" }],
    });
    fs::create_dir_all(dir.join("ai")).unwrap();
    fs::write(dir.join("ai/timeline.json"), sequence.to_string()).unwrap();
    let run = |args: &[&str]| aftercast(&root, args);
    run(&["edit", "cut", "5.5-6.5", "--why", "slip"]);
    run(&["edit", "cut", "17-19", "--why", "slip"]);
    let json =
        |p: &Path| -> serde_json::Value { serde_json::from_slice(&fs::read(p).unwrap()).unwrap() };
    let place = dir.join("ai/timeline.json");
    let cuts = dir.join(".trash/cuts.json");
    let (was, was_cuts) = (json(&place), json(&cuts));
    let said = run(&["clip", "exchange", "--to", "otio"]);
    assert!(
        said.contains("By the sea"),
        "the title is on the list: {said}"
    );
    let out = dir.join("out/other-editors/otio");
    let file = fs::read_dir(&out).unwrap().map(|e| e.unwrap().path());
    let file = file
        .filter(|p| p.extension().is_some_and(|e| e == "otio"))
        .find(|p| !p.to_string_lossy().contains("plain paths"))
        .unwrap();

    // Out and in again: the same, to the last field.
    fs::write(&place, r#"{"clips":[]}"#).unwrap();
    run(&["clip", "exchange", "--from", file.to_str().unwrap()]);
    let clips = |v: &serde_json::Value| {
        let mut all = v["clips"].as_array().unwrap().clone();
        all.sort_by_key(|c| c["id"].to_string());
        all
    };
    let back = json(&place);
    assert_eq!(clips(&back), clips(&was));
    assert_eq!(back["markers"], was["markers"]);
    assert_eq!(json(&cuts), was_cuts);

    // As another editor gives it back, with nothing in it that only Aftercast knows, and in a
    // project where nothing was cut yet.
    fn plain(v: &mut serde_json::Value) {
        match v {
            serde_json::Value::Object(m) => {
                m.remove("aftercast");
                m.values_mut().for_each(plain);
            }
            serde_json::Value::Array(a) => a.iter_mut().for_each(plain),
            _ => {}
        }
    }
    let mut theirs = json(&file);
    plain(&mut theirs);
    fs::write(&file, theirs.to_string()).unwrap();
    fs::remove_file(&place).unwrap();
    fs::remove_file(&cuts).unwrap();
    run(&["clip", "exchange", "--from", file.to_str().unwrap()]);
    let plan = |c: &serde_json::Value| {
        let c: ac_render::edit::Cuts = serde_json::from_value(c.clone()).unwrap();
        ac_render::edit::plan(&c, &[], 30.0)
    };
    let (a, b) = (plan(&was_cuts), plan(&json(&cuts)));
    assert_eq!(a.len(), b.len());
    let near = |x: f64, y: f64| (x - y).abs() <= 1.0 / 30.0;
    for (x, y) in a.iter().zip(&b) {
        assert!(near(x.start, y.start) && near(x.end, y.end), "{x:?} {y:?}");
    }
    let back = json(&place);
    assert_eq!(back["clips"].as_array().unwrap().len(), 5, "{back}");
    for c in was["clips"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|c| c["id"] != "t1")
    {
        let num = |c: &serde_json::Value, k: &str, or: f64| c[k].as_f64().unwrap_or(or);
        let same = back["clips"].as_array().unwrap().iter().any(|o| {
            ["start", "end", "from"]
                .iter()
                .all(|k| near(num(c, k, 0.0), num(o, k, 0.0)))
                && (num(c, "speed", 1.0) - num(o, "speed", 1.0)).abs() < 1e-6
        });
        assert!(same, "{c}\n{back}");
    }
    assert!(
        back.to_string().contains("dissolve 0.600 at=middle"),
        "{back}"
    );
    for to in ["fcpxml", "edl"] {
        run(&["clip", "exchange", "--to", to]);
    }
}
