//! A cut, opened: the two frames the editor shows are the two frames of the export. Needs
//! ffmpeg.

use std::fs;
use std::path::Path;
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

#[tokio::test(flavor = "multi_thread")]
async fn the_frames_of_an_open_cut_are_those_of_the_export() {
    let tmp = tempfile::tempdir().unwrap();
    let at = |name: &str| tmp.path().join(name);
    let root = at("home");
    let aftercast = |args: &[&str]| {
        let mut c = Command::new(env!("CARGO_BIN_EXE_aftercast"));
        ok(c.arg("--home").arg(&root).args(args))
    };
    aftercast(&["init"]);
    let config = root.join("aftercast.toml");
    let toml = fs::read_to_string(&config).unwrap();
    let toml = toml.replace("\nclean = true", "\nclean = false");
    fs::write(&config, toml.replace("\"h264_nvenc\" ", "\"libx264\" ")).unwrap();
    let wav = at("voice.wav");
    let wav = wav.to_str().unwrap();
    ffmpeg(&["-f", "lavfi", "-i", "sine=f=330:d=8:sample_rate=48000", wav]);
    aftercast(&["project", "new", "--title", "Cut", wav]);
    fs::write(
        at("words.json"),
        r#"{"language":"en","model":"fixture","segments":[]}"#,
    )
    .unwrap();
    ok(Command::new(env!("CARGO_BIN_EXE_aftercast"))
        .arg("--home")
        .arg(&root)
        .arg("post")
        .env("AFTERCAST_TRANSCRIBE_FIXTURE", at("words.json")));
    let home = ac_core::Home::new(&root);
    let year = fs::read_dir(root.join("sessions")).unwrap().next().unwrap();
    let dir = fs::read_dir(year.unwrap().path()).unwrap().next().unwrap();
    let dir = dir.unwrap().path();

    // Two videos that count their frames, joined at the 91st frame.
    fs::create_dir_all(dir.join("imports")).unwrap();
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

    let out = fs::read_dir(dir.join("out")).unwrap();
    let video = out
        .map(|e| e.unwrap().path())
        .find(|p| p.extension().is_some_and(|x| x == "mp4"));
    let frames = at("f%d.png");
    ffmpeg(&[
        "-i",
        video.unwrap().to_str().unwrap(),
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
