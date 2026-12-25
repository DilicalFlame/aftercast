//! The desktop app's way of running a session: `--serve` keeps one going without a terminal.
//! Its view is for who has the token, waits for news, and shows what a command changed.

use std::fs;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::Path;
use std::process::{Command, Stdio};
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

#[test]
fn a_recording_is_followed_named_and_quit_over_the_server() {
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path().join("Streams");
    let bin = env!("CARGO_BIN_EXE_aftercast");
    let mut init = Command::new(bin);
    init.arg("--home").arg(&home).arg("init");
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
    let mut child = Command::new(bin)
        .arg("--home")
        .arg(&home)
        .arg("--config")
        .arg(&config)
        .arg("--mock")
        .arg(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/basic"))
        .args(["--serve", "record"])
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
