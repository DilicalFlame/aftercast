//! The desktop app's way of running a session: `--serve` keeps one going without a terminal.
//! Its view is for who has the token, waits for news, and shows what a command changed.

use std::fs;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use serde_json::Value;

/// One request to the overlay server: its status and JSON body.
fn ask(port: u16, token: &str, method: &str, path: &str, body: &str) -> Option<(u16, Value)> {
    let mut s = TcpStream::connect(("127.0.0.1", port)).ok()?;
    s.set_read_timeout(Some(Duration::from_secs(30))).ok()?;
    let len = body.len();
    write!(
        s,
        "{method} {path} HTTP/1.1\r\nhost: 127.0.0.1:{port}\r\nconnection: close\r\nx-aftercast-token: {token}\r\n\
         content-type: application/json\r\ncontent-length: {len}\r\n\r\n{body}"
    )
    .ok()?;
    let mut got = String::new();
    s.read_to_string(&mut got).ok()?;
    let status = got.split(' ').nth(1)?.parse().ok()?;
    let body = got.split_once("\r\n\r\n")?.1;
    Some((status, serde_json::from_str(body).unwrap_or_default()))
}

/// A session of the pretend YouTube and OBS on a new home: it, its port and its token.
fn serve(home: &Path, what: &[&str]) -> (Child, u16, String) {
    let bin = env!("CARGO_BIN_EXE_aftercast");
    let mut init = Command::new(bin);
    init.arg("--home").arg(home).arg("init");
    assert!(init.output().unwrap().status.success());
    let port = {
        let free = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        free.local_addr().unwrap().port()
    };
    let config = home.join("aftercast.toml");
    let toml = fs::read_to_string(&config)
        .unwrap()
        .replace("port = 7878", &format!("port = {port}"));
    fs::write(&config, toml).unwrap();
    let child = Command::new(bin)
        .arg("--home")
        .arg(home)
        .arg("--config")
        .arg(&config)
        .arg("--mock")
        .arg(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/basic"))
        .arg("--serve")
        .args(what)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let until = Instant::now() + Duration::from_secs(20);
    let token = loop {
        if let Ok(t) = fs::read_to_string(home.join("state/api-token"))
            && let Some((200, _)) = ask(port, t.trim(), "GET", "/live/view", "")
        {
            break t.trim().to_owned();
        }
        assert!(Instant::now() < until, "the session did not get ready");
        std::thread::sleep(Duration::from_millis(50));
    };
    (child, port, token)
}

#[test]
fn a_recording_is_followed_named_and_quit_over_the_server() {
    let tmp = tempfile::tempdir().unwrap();
    let (mut child, port, token) = serve(&tmp.path().join("Streams"), &["record"]);
    assert_eq!(ask(port, "no", "GET", "/live/view", "").unwrap().0, 401);

    // The page says which view it has, and is answered once there is another.
    let tell = |body: &str| ask(port, &token, "POST", "/api/command", body).unwrap().0;
    let wait_for = |right: &dyn Fn(&Value) -> bool| {
        let mut rev = String::new();
        loop {
            let path = format!("/live/view?since={rev}");
            let view = ask(port, &token, "GET", &path, "").unwrap().1;
            assert_ne!(view["rev"], rev.as_str(), "nothing changed for 25 s");
            if right(&view) {
                break view;
            }
            rev = view["rev"].as_str().unwrap().into();
        }
    };
    assert_eq!(tell(r#"{"cmd":"title","title":"Two parsers"}"#), 202);
    let view = wait_for(&|v| v["title"] == "Two parsers");
    assert_eq!(
        (&view["kind"], &view["begun"]),
        (&"record".into(), &false.into())
    );

    // The plan is kept beside the notes.
    let plan = r#"{"text":"Intro (2 min)\n"}"#;
    assert_eq!(
        ask(port, &token, "POST", "/live/plan", plan).unwrap().0,
        200
    );
    wait_for(&|v| v["outline"] == "Intro (2 min)\n");

    assert_eq!(tell(r#"{"cmd":"begin"}"#), 202);
    wait_for(&|v| v["state"]["obs_record"] == "started");
    assert_eq!(tell(r#"{"cmd":"record","action":"stop"}"#), 202);
    let view = wait_for(&|v| v["state"]["obs_record"] == "stopped");
    assert!(view["anchors"]["recordings"][0]["stop"].is_string());
    assert_eq!(tell(r#"{"cmd":"quit"}"#), 202);
    assert!(child.wait().unwrap().success());
}

#[test]
fn the_overlays_and_obs_are_edited_without_a_session() {
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path().join("Streams");
    let (mut child, port, token) = serve(&home, &["overlay", "edit"]);
    let send = |path: &str, body: &str| ask(port, &token, "POST", path, body).unwrap().0;
    let editing = |cmd: &str, right: &dyn Fn(&Value) -> bool| {
        assert_eq!(send("/api/command", cmd), 202);
        let until = Instant::now() + Duration::from_secs(10);
        loop {
            let view = ask(port, &token, "GET", "/live/view", "").unwrap().1;
            if right(&view["editing"]) {
                break view;
            }
            assert!(Instant::now() < until, "{cmd}: {}", view["editing"]);
            std::thread::sleep(Duration::from_millis(50));
        }
    };
    let main = ask(port, &token, "GET", "/live/view", "").unwrap().1["scenes"]["main"].clone();
    let cmd = |cmd: &str, more: Value| {
        let mut all = serde_json::json!({ "cmd": cmd, "scene": main });
        all.as_object_mut()
            .unwrap()
            .extend(more.as_object().unwrap().clone());
        all.to_string()
    };
    let view = editing(
        &cmd("watch_scene", Value::Object(Default::default())),
        &|e| e["scene"]["items"][0]["source"] == "Screen",
    );
    assert_eq!(view["kind"], "overlays");
    let away = serde_json::json!({ "id": 1, "edit": { "x": 40.0, "enabled": false } });
    editing(&cmd("edit_item", away), &|e| {
        let items = e["scene"]["items"].as_array().unwrap();
        items
            .iter()
            .any(|i| i["source"] == "Camera" && i["x"] == 40.0 && i["enabled"] == false)
    });

    // A scene that is used for something keeps its use under another name, and is deleted only
    // when another takes over.
    let scenes = |body: Value, right: &dyn Fn(&Value) -> bool| {
        assert_eq!(send("/api/command", &body.to_string()), 202);
        let until = Instant::now() + Duration::from_secs(10);
        loop {
            let view = ask(port, &token, "GET", "/live/view", "").unwrap().1;
            if right(&view) {
                break;
            }
            assert!(
                Instant::now() < until,
                "{body}: {} {}",
                view["notice"],
                view["obs"]
            );
            std::thread::sleep(Duration::from_millis(50));
        }
    };
    let edit = |edit: Value| serde_json::json!({ "cmd": "edit_scene", "edit": edit });
    let has = |v: &Value, name: &str| {
        let all = v["obs"]["scenes"].as_array().unwrap();
        all.iter().any(|s| s == name)
    };
    let copy = serde_json::json!({ "do": "copy", "scene": main, "name": "Second" });
    scenes(edit(copy), &|v| has(v, "Second"));
    let rename = serde_json::json!({ "do": "rename", "scene": "Privacy", "name": "Hidden" });
    scenes(edit(rename), &|v| {
        has(v, "Hidden") && v["scenes"]["privacy"] == "Hidden"
    });
    let alone = serde_json::json!({ "do": "remove", "scene": "Hidden" });
    scenes(edit(alone), &|v| {
        has(v, "Hidden")
            && v["notice"]
                .as_str()
                .is_some_and(|n| n.contains("privacy scene"))
    });
    let with = serde_json::json!({ "do": "remove", "scene": "Hidden", "instead": "Second" });
    scenes(edit(with), &|v| {
        !has(v, "Hidden") && v["scenes"]["privacy"] == "Second"
    });
    let order = serde_json::json!({ "cmd": "order_scenes", "scenes": ["Second", main] });
    scenes(order, &|v| v["obs"]["scenes"][0] == "Second");
    let slow =
        serde_json::json!({ "do": "transition", "scene": "BRB", "name": "Swipe", "ms": 900 });
    scenes(edit(slow), &|v| {
        v["obs"]["transitions"]["own"]["BRB"]["ms"] == 900
    });
    // Studio mode, and another collection and back.
    let studio = |on: bool| serde_json::json!({ "cmd": "studio", "on": on });
    scenes(studio(true), &|v| v["obs"]["studio"] == true);
    scenes(studio(false), &|v| v["obs"]["studio"] == false);
    let was = ask(port, &token, "GET", "/live/view", "").unwrap().1;
    let was = was["obs"]["collections"]["current"].clone();
    let to = |name: &Value, new: bool| serde_json::json!({ "cmd": "collection", "name": name, "new": new });
    scenes(to(&"Nowhere".into(), false), &|v| {
        v["notice"]
            .as_str()
            .is_some_and(|n| n.contains("no scene collection"))
    });
    scenes(to(&"Talks".into(), true), &|v| {
        !has(v, main.as_str().unwrap()) && v["obs"]["collections"]["current"] == "Talks"
    });
    scenes(to(&was, false), &|v| {
        has(v, main.as_str().unwrap()) && v["obs"]["collections"]["all"][1] == "Talks"
    });

    // An overlay's place goes into the config, for who has the token.
    let place = r#"{"name":"keys","x":12}"#;
    assert_eq!(
        ask(port, "no", "POST", "/edit/frames", place).unwrap().0,
        401
    );
    assert_eq!(send("/edit/frames", place), 204);
    let kept = ask(port, &token, "GET", "/edit/frames", "").unwrap().1;
    assert_eq!(kept["frames"]["keys"]["x"], 12);
    assert_eq!(send("/api/command", r#"{"cmd":"quit"}"#), 202);
    assert!(child.wait().unwrap().success());
}
