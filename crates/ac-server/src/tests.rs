use std::time::{Duration, Instant};

use futures_util::StreamExt;
use serde_json::json;

use super::*;

async fn start(dir: &Path) -> (SocketAddr, Overlays, mpsc::UnboundedReceiver<Command>) {
    let overlays = Overlays::default();
    let (tx, rx) = mpsc::unbounded_channel();
    let shared = Shared {
        overlays: overlays.clone(),
        state: watch::channel(SessionState::default()).1,
        commands: tx,
        clock: Arc::new(Clock::new()),
        token: "secret".into(),
        dir: dir.to_path_buf(),
        plugins: dir.join("plugins"),
        config: dir.join("aftercast.toml"),
        edit: Edit::default(),
        more: Router::new(),
    };
    let (addr, server) = bind(0, shared).await.unwrap();
    tokio::spawn(server);
    (addr, overlays, rx)
}

fn show_question() -> OverlayMsg {
    OverlayMsg {
        overlay: "question".into(),
        action: Action::Show,
        data: json!({ "author": "bob", "text": "why rust?" }),
    }
}

#[tokio::test]
async fn ws_replays_state_and_pushes_within_100ms() {
    let dir = tempfile::tempdir().unwrap();
    let (addr, overlays, _rx) = start(dir.path()).await;
    overlays.send(OverlayMsg {
        overlay: "now".into(),
        action: Action::Show,
        data: json!({ "quest": "Parser" }),
    });
    let (mut ws, _) = tokio_tungstenite::connect_async(format!("ws://{addr}/ws"))
        .await
        .unwrap();
    let mut next = async || {
        let text = ws.next().await.unwrap().unwrap().into_text().unwrap();
        serde_json::from_str::<Value>(&text).unwrap()
    };
    let hello = next().await;
    assert_eq!(hello["overlay"], "__hello");
    assert_eq!(hello["data"]["sample"], false);
    assert_eq!(next().await["overlay"], "now");

    let sent = Instant::now();
    overlays.send(show_question());
    let msg = tokio::time::timeout(Duration::from_millis(100), ws.next())
        .await
        .expect("pushed within 100 ms")
        .unwrap()
        .unwrap();
    let msg: OverlayMsg = serde_json::from_str(&msg.into_text().unwrap()).unwrap();
    assert_eq!(msg, show_question());
    assert!(sent.elapsed() < Duration::from_millis(100));
}

#[tokio::test]
async fn plugins_are_served_as_shells_with_files_and_settings() {
    let dir = tempfile::tempdir().unwrap();
    let plug = dir.path().join("plugins/goal");
    fs::create_dir_all(&plug).unwrap();
    fs::write(
        plug.join("overlay.toml"),
        "[overlay]
id='goal'
name='Goal'
api=1
[frame]
x=10
y=20
width=300
height=100
[[param]]
key='n'
type='number'
default=3
",
    )
    .unwrap();
    fs::write(
        plug.join("index.html"),
        "<html><head></head><body><div id='ac-frame'></div></body></html>",
    )
    .unwrap();
    fs::write(plug.join("app.js"), "1").unwrap();
    fs::write(
        dir.path().join("aftercast.toml"),
        "[plugins.goal.params]
n = 9
",
    )
    .unwrap();
    let (addr, ..) = start(dir.path()).await;
    let get = |p: &str| reqwest::get(format!("http://{addr}{p}"));

    let page = get("/overlay/goal").await.unwrap().text().await.unwrap();
    assert!(page.contains("<base href=\"/plugin/goal/\">"), "{page}");
    assert!(page.contains("<body data-overlay=\"goal\">"));
    assert!(
        page.contains("[data-overlay=\"goal\"] { --x: 10px; --y: 20px; --w: 300px; --h: 100px")
    );
    assert!(
        page.contains("\"n\":9"),
        "the saved setting is in the boot data"
    );
    assert!(page.contains("/sdk/aftercast.js"));

    assert_eq!(get("/plugin/goal/app.js").await.unwrap().status(), 200);
    for bad in [
        "/plugin/goal/.env",
        "/plugin/goal/..%2Faftercast.toml",
        "/plugin/nope/app.js",
    ] {
        assert_eq!(get(bad).await.unwrap().status(), 404, "{bad}");
    }
    assert_eq!(get("/sdk/aftercast.js").await.unwrap().status(), 200);
    let list: Value = get("/api/plugins").await.unwrap().json().await.unwrap();
    let goal = list
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["id"] == "goal")
        .expect("goal is listed");
    assert_eq!(goal["params_in_effect"]["n"], 9.0);
    assert!(
        list.as_array().unwrap().iter().any(|p| p["id"] == "brb"),
        "the built-in overlays are plugins too"
    );
    // A page for a plugin that is not installed is a 404 like any unknown overlay.
    assert_eq!(get("/overlay/ghost").await.unwrap().status(), 404);
}

#[tokio::test]
async fn a_plugin_page_is_sandboxed_and_sees_only_what_it_reads() {
    use futures_util::StreamExt;
    use tokio_tungstenite::tungstenite::client::IntoClientRequest;
    let dir = tempfile::tempdir().unwrap();
    let plug = dir.path().join("plugins/goal");
    fs::create_dir_all(&plug).unwrap();
    fs::write(
            plug.join("overlay.toml"),
            "[overlay]\nid='goal'\nname='Goal'\napi=1\n[capabilities]\nreads=['now']\nnetwork=['api.example.com']\n[[part]]\nid='bar'\n",
        )
        .unwrap();
    fs::write(
        plug.join("index.html"),
        "<html><head></head><body></body></html>",
    )
    .unwrap();
    fs::write(
        dir.path().join("aftercast.toml"),
        "[plugins.goal.parts.nvim.bar]\nx = 5\ny = 6\n",
    )
    .unwrap();
    let (addr, overlays, _rx) = start(dir.path()).await;

    // The page and its files: a sandbox, only the host and the listed network hosts.
    let res = reqwest::get(format!("http://{addr}/overlay/goal"))
        .await
        .unwrap();
    let csp = res.headers()["content-security-policy"]
        .to_str()
        .unwrap()
        .to_owned();
    assert!(csp.starts_with("sandbox allow-scripts;"), "{csp}");
    assert!(
        csp.contains("default-src 'none'") && csp.contains("https://api.example.com"),
        "{csp}"
    );
    assert!(!csp.contains("allow-same-origin"));
    let page = res.text().await.unwrap();
    assert!(
        page.contains("\"parts\":[\"bar\"]") && page.contains("\"x\":5"),
        "{page}"
    );
    // Read only services carry CORS headers (a sandboxed page has an opaque origin); the
    // host's own data does not.
    let file = reqwest::get(format!("http://{addr}/sdk/aftercast.js"))
        .await
        .unwrap();
    assert_eq!(file.headers()["access-control-allow-origin"], "*");
    let plugins = reqwest::get(format!("http://{addr}/api/plugins"))
        .await
        .unwrap();
    assert!(
        plugins
            .headers()
            .get("access-control-allow-origin")
            .is_none()
    );

    // The socket: a page with `Origin: null` gets the streams of `reads`, the host's pages all.
    for (overlay, data) in [
        ("question", json!({ "text": "secret" })),
        ("now", json!({ "quest": "Parser" })),
    ] {
        overlays.send(OverlayMsg {
            overlay: overlay.into(),
            action: Action::Show,
            data,
        });
    }
    let mut request = format!("ws://{addr}/ws?plugin=goal")
        .into_client_request()
        .unwrap();
    request
        .headers_mut()
        .insert("origin", "null".parse().unwrap());
    let (mut ws, _) = tokio_tungstenite::connect_async(request).await.unwrap();
    let mut seen = Vec::new();
    while let Ok(Some(Ok(m))) = tokio::time::timeout(Duration::from_millis(400), ws.next()).await {
        let v: Value = serde_json::from_str(m.to_text().unwrap()).unwrap();
        seen.push(v["overlay"].as_str().unwrap().to_owned());
    }
    assert!(seen.contains(&"now".to_owned()), "{seen:?}");
    assert!(!seen.contains(&"question".to_owned()), "{seen:?}");
    let (mut open, _) = tokio_tungstenite::connect_async(format!("ws://{addr}/ws"))
        .await
        .unwrap();
    let mut all = Vec::new();
    while let Ok(Some(Ok(m))) = tokio::time::timeout(Duration::from_millis(400), open.next()).await
    {
        let v: Value = serde_json::from_str(m.to_text().unwrap()).unwrap();
        all.push(v["overlay"].as_str().unwrap().to_owned());
    }
    assert!(all.contains(&"question".to_owned()), "{all:?}");
}

#[test]
fn overlays_hide_while_the_ones_they_hide_for_are_on_screen() {
    let o = Overlays::default();
    o.set_rules(BTreeMap::from([(
        "keys".to_owned(),
        vec!["question".to_owned()],
    )]));
    let names = |o: &Overlays| {
        o.last
            .lock()
            .unwrap()
            .get("__suppress")
            .map(|m| m.data["names"].clone())
    };
    o.suppress_tick();
    assert_eq!(
        names(&o),
        None,
        "nothing is hidden at first, and nothing is sent"
    );
    o.send(OverlayMsg {
        overlay: "question".into(),
        action: Action::Show,
        data: json!({}),
    });
    o.suppress_tick();
    assert_eq!(names(&o), Some(json!(["keys"])));
    o.send(OverlayMsg {
        overlay: "question".into(),
        action: Action::Hide,
        data: json!({}),
    });
    o.suppress_tick();
    assert_eq!(names(&o), Some(json!([])));
}

#[tokio::test]
async fn pages_api_token_and_commands() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("sdk.js"), "/* mine */").unwrap();
    let (addr, _overlays, mut rx) = start(dir.path()).await;
    let http = reqwest::Client::new();
    let get = |path: &str| http.get(format!("http://{addr}{path}")).send();

    let page = get("/overlay/question")
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    assert!(page.contains("data-overlay=\"question\""), "{page}");
    assert!(page.contains("--accent: #FF5555"), "{page}");
    assert_eq!(get("/overlay/nope").await.unwrap().status(), 404);
    let sdk = get("/sdk/aftercast.js").await.unwrap();
    assert_eq!(
        sdk.text().await.unwrap(),
        "/* mine */",
        "home override wins"
    );
    fs::write(dir.path().join("logo.png"), b"fakepng").unwrap();
    let logo = get("/overlay/assets/logo.png").await.unwrap();
    assert_eq!(logo.headers()["content-type"], "image/png");
    assert_eq!(&logo.bytes().await.unwrap()[..], b"fakepng");
    for bad in ["nope.png", "..%5Csecret", "..%2Fsecret", ".hidden"] {
        let status = get(&format!("/overlay/assets/{bad}"))
            .await
            .unwrap()
            .status();
        assert_eq!(status, 404, "{bad}");
    }
    let state: Value = get("/api/state").await.unwrap().json().await.unwrap();
    assert_eq!(state["brb"], false);

    let post = |token: &str, body: Value| {
        http.post(format!("http://{addr}/api/command"))
            .header(TOKEN_HEADER, token)
            .json(&body)
            .send()
    };
    let mark = json!({ "cmd": "mark", "by": "palette" });
    assert_eq!(post("wrong", mark.clone()).await.unwrap().status(), 401);
    assert_eq!(
        post("secret", json!({ "cmd": "x" }))
            .await
            .unwrap()
            .status(),
        400
    );
    assert_eq!(post("secret", mark).await.unwrap().status(), 202);
    assert!(matches!(
        rx.recv().await,
        Some(Command::Mark { label: None, .. })
    ));
}

#[test]
fn only_the_overlay_editor_plays_samples_in_obs_but_never_a_full_screen() {
    let shared = |samples: bool| Shared {
        overlays: Overlays::default(),
        state: watch::channel(SessionState::default()).1,
        commands: mpsc::unbounded_channel().0,
        clock: Arc::new(Clock::new()),
        token: String::new(),
        dir: PathBuf::new(),
        plugins: PathBuf::new(),
        config: PathBuf::new(),
        edit: Edit::new(None, samples),
        more: Router::new(),
    };
    let editor = shared(true);
    assert!(sample_for(&editor, "keys") && sample_for(&editor, "status"));
    assert!(!sample_for(&editor, "brb") && !sample_for(&editor, "starting"));
    assert!(!sample_for(&shared(false), "keys"));
}

#[tokio::test]
async fn overlay_frames_are_saved_and_reloaded() {
    let dir = tempfile::tempdir().unwrap();
    let config = dir.path().join("aftercast.toml");
    fs::write(&config, "# mine\n").unwrap();
    let (tx, mut rx) = mpsc::unbounded_channel();
    let shared = Shared {
        overlays: Overlays::default(),
        state: watch::channel(SessionState::default()).1,
        commands: tx,
        clock: Arc::new(Clock::new()),
        token: "secret".into(),
        dir: dir.path().to_path_buf(),
        plugins: dir.path().join("plugins"),
        config: config.clone(),
        edit: Edit::default(),
        more: Router::new(),
    };
    let (addr, server) = bind(0, shared).await.unwrap();
    tokio::spawn(server);
    let url = format!("http://{addr}/edit/frames");
    // Without the token nothing is told or changed.
    assert_eq!(reqwest::get(&url).await.unwrap().status(), 401);
    let token = [(TOKEN_HEADER.parse().unwrap(), "secret".parse().unwrap())];
    let http = reqwest::Client::builder()
        .default_headers(reqwest::header::HeaderMap::from_iter(token))
        .build()
        .unwrap();
    let post = |body: Value| http.post(&url).json(&body).send();
    let get = || async {
        let v: Value = http.get(&url).send().await.unwrap().json().await.unwrap();
        v["frames"].clone()
    };

    let frame = json!({ "name": "keys", "x": -50, "y": 9999, "width": 300, "height": 700,
                            "size": 80, "rotate": -12, "align": "right", "bg": "#112233",
                            "opacity": 60 });
    assert_eq!(post(frame).await.unwrap().status(), 204);
    assert_eq!(rx.recv().await, Some(Command::Reload));
    assert_eq!(
        get().await["keys"],
        json!({ "x": -50, "y": 2160, "width": 300, "height": 700, "size": 80, "rotate": -12,
                    "align": "right", "bg": "#112233", "opacity": 60, "skin": "",
                    "dock": false, "hide_when": [], "mute": false, "sound": "", "shuffle": true, "pin": false, "skins": {} })
    );
    // Position and look can be saved for one skin: the overlay's own frame stays, the theme
    // gives the skin worn its changes, and a reset takes only that skin's back.
    let r = post(
        json!({ "name": "keys", "for_skin": "clean", "size": 150, "x": 7,
                              "mute": true }),
    );
    assert_eq!(r.await.unwrap().status(), 204);
    let keys = get().await["keys"].clone();
    assert_eq!(
        (keys["size"].clone(), keys["x"].clone()),
        (json!(80), json!(-50))
    );
    assert_eq!(keys["skins"]["clean"], json!({ "size": 150, "x": 7 }));
    assert_eq!(keys["mute"], true);
    let theme = config::Config::load(&config).unwrap().overlay;
    let css = theme_for(&theme, "clean");
    assert!(
        css.contains("--x: 7px") && css.contains("--s: 1.5") && css.contains("--mute: 1"),
        "{css}"
    );
    let r = post(json!({ "name": "keys", "for_skin": "clean", "reset": true }));
    assert_eq!(r.await.unwrap().status(), 204);
    assert_eq!(get().await["keys"]["skins"], json!({}));
    let r = post(json!({ "name": "keys", "for_skin": "../x", "size": 100 }));
    assert_eq!(r.await.unwrap().status(), 400);
    let r = post(json!({ "name": "keys", "hide_when": ["question", "toast"] }));
    assert_eq!(r.await.unwrap().status(), 204);
    assert_eq!(
        get().await["keys"]["hide_when"],
        json!(["question", "toast"])
    );
    let r = post(json!({ "name": "keys", "dock": true }));
    assert_eq!(r.await.unwrap().status(), 400, "keys cannot dock");
    assert_eq!(get().await["now"]["width"], config::FRAMES[0].3);
    assert!(fs::read_to_string(&config).unwrap().starts_with("# mine"));

    // One bad field and nothing is saved.
    let bad = json!({ "name": "keys", "x": 0, "bg": "red" });
    assert_eq!(post(bad).await.unwrap().status(), 400);
    assert_eq!(get().await["keys"]["x"], -50, "nothing saved");
    let bad = post(json!({ "name": "nope", "x": 0 }));
    assert_eq!(bad.await.unwrap().status(), 400);

    let r = post(json!({ "name": "keys", "reset": true }));
    assert_eq!(r.await.unwrap().status(), 204);
    assert_eq!(get().await["keys"]["x"], config::FRAMES[6].1);

    // Layer order: saved, reloaded, refused when it names an unknown overlay.
    let order_url = format!("http://{addr}/edit/order");
    let r = http
        .post(&order_url)
        .json(&json!({ "order": ["keys", "toast"] }))
        .send();
    assert_eq!(r.await.unwrap().status(), 204);
    let all: Value = http.get(&url).send().await.unwrap().json().await.unwrap();
    assert_eq!(all["order"][0], "keys");
    assert_eq!(all["order"].as_array().unwrap().len(), 11);
    let r = http
        .post(&order_url)
        .json(&json!({ "order": ["nope"] }))
        .send();
    assert_eq!(r.await.unwrap().status(), 400);

    // Layer folders: empty before the first save, kept in the home, only an object accepted.
    let layers_url = format!("http://{addr}/edit/layers");
    let got: Value = http
        .get(&layers_url)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(got, json!({}));
    let doc = json!({ "folders": { "Scene": { "list": [{ "id": "f1", "name": "Camera" }] } } });
    let r = http.post(&layers_url).json(&doc).send();
    assert_eq!(r.await.unwrap().status(), 204);
    let got: Value = http
        .get(&layers_url)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(got, doc);
    let r = http.post(&layers_url).json(&json!([1])).send();
    assert_eq!(r.await.unwrap().status(), 400);

    // Skins: a pack, an overlay's own, custom files listed and served, odd names refused.
    let skins = dir.path().join("skins/keys");
    fs::create_dir_all(&skins).unwrap();
    fs::write(skins.join("neon.css"), ".key { color: lime; }").unwrap();
    fs::write(skins.join("Bad Name.css"), "").unwrap();
    let pack_url = format!("http://{addr}/edit/pack");
    let r = http
        .post(&pack_url)
        .json(&json!({ "skin": "clean" }))
        .send();
    assert_eq!(r.await.unwrap().status(), 204);
    let r = http.post(&pack_url).json(&json!({ "skin": "../x" })).send();
    assert_eq!(r.await.unwrap().status(), 400);
    let r = post(json!({ "name": "keys", "skin": "neon" }));
    assert_eq!(r.await.unwrap().status(), 204);
    let all: Value = http.get(&url).send().await.unwrap().json().await.unwrap();
    assert_eq!(all["pack"], "clean");
    assert_eq!(all["frames"]["keys"]["skin"], "neon");
    assert_eq!(
        all["skins"]["keys"],
        json!(["nvim", "clean", "broadcast", "glass", "minimal", "neon"])
    );
    assert_eq!(all["skins"]["now"].as_array().unwrap().len(), 5);
    assert!(all["packs"].as_array().unwrap().contains(&json!("neon")));
    for (path, want) in [
        ("keys/neon.css", ".key { color: lime; }"),
        ("keys/clean.css", ""),
        ("keys/..%2F..%2Faftercast.toml.css", ""),
        ("nope/neon.css", ""),
    ] {
        let u = format!("http://{addr}/overlay/skins/{path}");
        let got = http.get(u).send().await.unwrap().text().await.unwrap();
        assert_eq!(got, want, "{path}");
    }

    // Sound skins: listed, their files served, odd names refused.
    let sounds = dir.path().join("sounds/mine");
    fs::create_dir_all(&sounds).unwrap();
    fs::write(sounds.join("coin.wav"), b"RIFF").unwrap();
    fs::write(sounds.join("notes.txt"), b"no").unwrap();
    let all: Value = http.get(&url).send().await.unwrap().json().await.unwrap();
    assert_eq!(all["sound_skins"], json!(["mine"]));
    assert_eq!(all["sound"]["skin"], "default");
    let base = format!("http://{addr}/overlay/sounds");
    let list: Value = http
        .get(format!("{base}/mine/index.json"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(list, json!(["coin.wav"]));
    let got = http
        .get(format!("{base}/mine/coin.wav"))
        .send()
        .await
        .unwrap();
    assert_eq!(got.status(), 200);
    assert_eq!(got.bytes().await.unwrap().as_ref(), b"RIFF");
    for bad in [
        "mine/notes.txt",
        "mine/..%2Fcoin.wav",
        "Bad%20Name/coin.wav",
        "mine/missing.wav",
    ] {
        let got = http.get(format!("{base}/{bad}")).send().await.unwrap();
        assert_eq!(got.status(), 404, "{bad}");
    }
    let r = http
        .post(format!("http://{addr}/edit/options"))
        .json(&json!({ "sound_skin": "mine" }))
        .send();
    assert_eq!(r.await.unwrap().status(), 204);
    let all: Value = http.get(&url).send().await.unwrap().json().await.unwrap();
    assert_eq!(all["sound"]["skin"], "mine");

    // The BRB screen: playlists listed with their tracks, the UPI QR code made from the config.
    let list = dir.path().join("sounds/brb");
    fs::create_dir_all(&list).unwrap();
    fs::write(list.join("b side.mp3"), b"not really audio").unwrap();
    fs::write(list.join("a song.mp3"), b"not really audio").unwrap();
    fs::write(list.join("cover.png"), b"PNG").unwrap();
    let all: Value = http.get(&url).send().await.unwrap().json().await.unwrap();
    assert_eq!(all["tracks"], json!(2));
    let music = format!("http://{addr}/overlay/music/brb");
    let tracks: Value = http
        .get(format!("{music}/index.json"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(tracks[0]["file"], "a song.mp3");
    assert_eq!(
        tracks[0]["title"], "a song",
        "the file's name when the tags say nothing"
    );
    assert_eq!(tracks[1]["file"], "b side.mp3");
    let got = http
        .get(format!("{music}/a%20song.mp3"))
        .send()
        .await
        .unwrap();
    assert_eq!(got.status(), 200);
    let art = http
        .get(format!("http://{addr}/overlay/cover/brb/a%20song.mp3"))
        .send()
        .await
        .unwrap();
    assert_eq!(art.status(), 200);
    assert_eq!(art.bytes().await.unwrap().as_ref(), b"PNG");
    assert_eq!(
        http.get(format!("{music}/..%2Fx.mp3"))
            .send()
            .await
            .unwrap()
            .status(),
        404
    );
    let none = http
        .get(format!("http://{addr}/overlay/upi.svg"))
        .send()
        .await
        .unwrap();
    assert_eq!(none.status(), 404, "no UPI id yet");
    let mut text = fs::read_to_string(&config).unwrap();
    text.push_str(
        "
[vars.support]
upi = \"me@bank\"
",
    );
    fs::write(&config, text).unwrap();
    let qr = http
        .get(format!("http://{addr}/overlay/upi.svg"))
        .send()
        .await
        .unwrap();
    assert_eq!(qr.status(), 200);
    assert!(qr.text().await.unwrap().starts_with("<svg"));
}

/// The theme css of `o` with `skin` as the pack every overlay wears.
fn theme_for(o: &config::Overlay, skin: &str) -> String {
    let mut o = o.clone();
    o.skin = skin.into();
    theme(&o)
}

#[test]
fn theme_frames_every_overlay() {
    let mut o = config::Overlay::default();
    o.keys.0.bg = "#102030".into();
    o.keys.0.opacity = 40;
    o.keys.0.rotate = -5;
    let css = theme(&o);
    let keys = css.lines().find(|l| l.contains("\"keys\"")).unwrap();
    assert!(
        keys.contains("--x: 1400px; --y: 120px; --w: 480px; --h: 520px"),
        "{keys}"
    );
    assert!(keys.contains("--r: -5deg; --align: center"), "{keys}");
    assert!(keys.contains("--skin: nvim;"), "the pack: {keys}");
    assert!(
        keys.contains("--bg: rgb(16 32 48 / 40%); --bg-solid: rgb(16 32 48)"),
        "{keys}"
    );
    assert!(
        css.contains("--bg: rgb(48 48 48 / 100%)"),
        "theme color for the rest"
    );
    assert_eq!(css.matches("--s:").count(), OVERLAYS.len());
}

#[test]
fn token_is_created_once() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("state/api-token");
    let a = token(&path).unwrap();
    assert_eq!(a.len(), 48);
    assert_eq!(token(&path).unwrap(), a);
}
