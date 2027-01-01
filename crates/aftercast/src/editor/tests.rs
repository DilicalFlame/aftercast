use super::*;

#[test]
fn ranges_and_peaks() {
    assert_eq!(byte_range("bytes=0-", 10), Some((0, 9)));
    assert_eq!(byte_range("bytes=4-99", 10), Some((4, 9)));
    assert_eq!(byte_range("bytes=12-", 10), None);
    assert_eq!(byte_range("lines=1-2", 10), None);
    // An ordinary MP4 can be jumped about in, a fragmented one cannot.
    let dir = tempfile::tempdir().unwrap();
    let boxed = |name: &str, boxes: &[&[u8; 4]]| {
        let path = dir.path().join(name);
        let bytes: Vec<u8> = boxes
            .iter()
            .flat_map(|b| [&[0, 0, 0, 8][..], &b[..]].concat())
            .collect();
        fs::write(&path, bytes).unwrap();
        path
    };
    assert!(seekable(&boxed("a.mp4", &[b"ftyp", b"moov", b"mdat"])));
    assert!(seekable(&boxed("b.mp4", &[b"ftyp", b"mdat", b"moov"])));
    assert!(!seekable(&boxed(
        "c.mp4",
        &[b"ftyp", b"moov", b"moof", b"mdat"]
    )));
    assert!(!seekable(&boxed("d.mkv", &[b"ftyp", b"moov", b"mdat"])));
    // A WAV with a chunk before the data: two blocks of two samples.
    let mut wav = b"RIFF\0\0\0\0WAVEfmt \x02\0\0\0\x01\0data\x08\0\0\0".to_vec();
    for s in [0i16, -8192, 100, 32767] {
        wav.extend(s.to_le_bytes());
    }
    assert_eq!(wav_peaks(&wav, 2), [127, 254]);
}

#[test]
fn each_open_project_has_a_state_of_its_own() {
    let dir = tempfile::tempdir().unwrap();
    let home = Home::resolve(Some(dir.path().join("home"))).unwrap();
    home.init().unwrap();
    let desk = Desk::new(&home, &home.config_file());
    let ask = async |method: &str, uri: &str, body: Value, ours: bool| {
        let mut req = Request::builder()
            .method(method)
            .uri(uri)
            .header(header::CONTENT_TYPE, "application/json");
        if ours {
            req = req.header("x-aftercast", "1");
        }
        let res = desk
            .call(req.body(Body::from(body.to_string())).unwrap())
            .await;
        let status = res.status();
        let bytes = res.into_body().collect().await.unwrap().to_bytes();
        let value = serde_json::from_slice(&bytes)
            .unwrap_or_else(|_| json!(String::from_utf8_lossy(&bytes)));
        (status, value)
    };
    tokio::runtime::Runtime::new().unwrap().block_on(async {
        for title in ["One", "Two"] {
            let new = json!({ "title": title });
            let (status, said) = ask("POST", "/api/projects", new, true).await;
            assert_eq!(status, 200, "{said}");
        }
        let (_, list) = ask("GET", "/api/projects", Value::Null, false).await;
        let name = |i: usize| list["projects"][i]["name"].as_str().unwrap().to_owned();
        let (two, one) = (name(0), name(1));

        // Work in one leaves the other free.
        let state = desk.project(&one).unwrap();
        state.job().running = true;
        state.job().kind = "export".into();
        let job = async |p: &str| {
            let (_, v) = ask("GET", &format!("/p/{p}/api/job"), Value::Null, false).await;
            v["running"].clone()
        };
        assert_eq!(job(&one).await, true);
        assert_eq!(job(&two).await, false);
        assert_eq!(desk.busy(), [(one.clone(), busy("export"))]);

        // Not from another site, not to another project, not one that is not there.
        let undo = format!("/p/{two}/api/history");
        assert_eq!(ask("POST", &undo, json!({}), false).await.0, 403);
        let open = format!("/p/{two}/api/open");
        let other = json!({ "name": one });
        assert_eq!(ask("POST", &open, other.clone(), true).await.0, 404);
        assert_eq!(
            ask("GET", "/p/nope/api/job", Value::Null, false).await.0,
            400
        );

        // Deleted only once its work is done, and then its state is gone too.
        let gone = async || {
            ask("POST", "/api/projects/delete", other.clone(), true)
                .await
                .0
        };
        assert_eq!(gone().await, 409);
        state.job().running = false;
        assert_eq!(gone().await, 200);
        assert_eq!(desk.others_open(), [two]);
    });
}

#[test]
fn only_pictures_are_taken_with_an_ask() {
    let b64 = |b: &[u8]| base64::engine::general_purpose::STANDARD.encode(b);
    let got = pictures_of(&[b64(b"\x89PNG...."), b64(b"RIFF1234WEBP")]).unwrap();
    assert_eq!((got[0].1, got[1].1), ("png", "webp"));
    assert!(pictures_of(&[b64(b"MZ\x90")]).is_err() && pictures_of(&["?".into()]).is_err());
}

#[test]
fn the_assistant_works_beside_an_export() {
    let dir = tempfile::tempdir().unwrap();
    let home = Home::resolve(Some(dir.path().join("home"))).unwrap();
    home.init().unwrap();
    let project = dir.path().join("ep");
    fs::create_dir_all(project.join(".trash")).unwrap();
    let app = App::new(
        &home,
        &home.config_file(),
        Some(project.clone()),
        Claude::default(),
        Open::default(),
    );
    app.take("export").unwrap();
    app.take("assistant").unwrap();
    assert!(app.take("video").is_err());
    assert!(app.lines_free().is_ok() && app.edit_dir().is_err());
    app.job().running = false;
    assert!(app.take("hear").is_err() && app.take("video").is_ok());
    (app.job().running, app.asked().running) = (false, false);
    app.take("prepare").unwrap();
    assert!(app.take("assistant").is_err() && app.lines_free().is_err());

    // The owner corrects a word in the middle of a turn: three steps, in their order.
    let file = project.join(EDIT_FILES[0]);
    let write = |s: &str| fs::write(&file, s).unwrap();
    write("a");
    *app.turn_before() = app.before();
    write("ab");
    let before = app.before().unwrap();
    write("abc");
    app.changed(before);
    write("abcd");
    let turn = app.turn_before().take().unwrap();
    app.changed(turn);
    let steps: Vec<_> = (app.history(&project).undo.iter())
        .map(|s| s.snap[0].as_ref().unwrap().to_vec())
        .collect();
    assert_eq!(steps, [b"a".to_vec(), b"ab".to_vec(), b"abc".to_vec()]);
}

#[test]
fn ten_steps_are_gone_back_and_forward_to_the_byte() {
    tokio::runtime::Runtime::new().unwrap().block_on(async {
        let dir = tempfile::tempdir().unwrap();
        let home = Home::resolve(Some(dir.path().join("home"))).unwrap();
        home.init().unwrap();
        let project = dir.path().join("ep");
        let app = App::new(
            &home,
            &home.config_file(),
            Some(project.clone()),
            Claude::default(),
            Open::default(),
        );
        let file = project.join(ac_render::seq::FILE);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        let write = |n: usize| fs::write(&file, format!("{{ \"fps\": {n} }}")).unwrap();
        write(0);
        for n in 1..=10 {
            let before = app.before().unwrap();
            write(n);
            app.changed_as(before, Some(format!("Step {n}")));
        }
        let at = async |n: usize| {
            let to = Json(ToReq { at: n });
            let _ = history_to(State(Arc::clone(&app)), to).await;
            fs::read_to_string(&file).unwrap()
        };
        let Json(list) = steps(State(Arc::clone(&app))).await.unwrap();
        assert_eq!(list["steps"][2]["name"], "Step 3");
        assert_eq!(at(3).await, "{ \"fps\": 3 }");
        assert_eq!(at(0).await, "{ \"fps\": 0 }");
        assert_eq!(at(10).await, "{ \"fps\": 10 }");
        // A command wrote meanwhile: that is a step too, and can be taken back.
        write(77);
        let Json(list) = steps(State(Arc::clone(&app))).await.unwrap();
        assert_eq!(
            (&list["at"], &list["steps"][10]["who"]),
            (&json!(11), &json!("command"))
        );
        assert_eq!(at(10).await, "{ \"fps\": 10 }");
    });
}

#[test]
fn the_assistant_is_told_what_is_at_the_playhead() {
    let seq = serde_json::from_value(json!({ "clips": [
            { "id": "p1", "track": "v1", "start": 10.0, "end": 14.0, "asset": 7, "label": "a door" },
            { "id": "p2", "track": "v1", "start": 14.0, "end": 20.0, "asset": 8 }
        ] }))
        .unwrap();
    let here = Here {
        at: 12.0,
        edit: 9.0,
        picked: vec!["p2".into()],
    };
    let said = whereabouts(&here, &seq, &[]);
    assert!(said.contains("source second 12.00"), "{said}");
    assert!(said.contains("under it: `p1` on track v1 (10.00 to 14.00 s, asset 7, a door)."));
    assert!(said.contains("Picked in the page: `p2`"));
}

#[test]
fn a_turn_is_read_from_claudes_stream() {
    let mut turn = Turn::default();
    let lines = [
        r#"{"type":"system","subtype":"init","session_id":"s1"}"#,
        r#"{"type":"assistant","message":{"content":[{"type":"text","text":"Reading the lines."},{"type":"tool_use","name":"PowerShell","input":{"command":"aftercast edit text --session ep1"}}]}}"#,
        r#"{"type":"assistant","message":{"content":[{"type":"tool_use","name":"Read","input":{"file_path":"P:\\x\\.trash\\marks.json"}}]}}"#,
        "not json",
        r#"{"type":"assistant","message":{"content":[{"type":"text","text":"Cut C4, a retake."}]}}"#,
        r#"{"type":"result","is_error":false,"result":"Cut C4, a retake.","total_cost_usd":0.1,"session_id":"s1"}"#,
    ];
    let ids: Vec<_> = lines.iter().filter_map(|l| heard(l, &mut turn)).collect();
    assert_eq!(ids, ["s1", "s1"]);
    let step = |kind: &str, text: &str| Step {
        kind: kind.into(),
        text: text.into(),
    };
    assert_eq!(
        turn.steps,
        [
            step("say", "Reading the lines."),
            step("run", "aftercast edit text --session ep1"),
            step("run", "read marks.json"),
        ]
    );
    assert_eq!(turn.reply, "Cut C4, a retake.");
    assert!(turn.error.is_none());
}

/// The timelines videos have of their own are one thing in a step: one that is new goes again,
/// one that changed is as it was, and a request says by its address which it is about.
#[test]
fn a_step_back_takes_a_new_timeline_away() {
    use ac_render::seq::films;
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    fs::create_dir_all(dir.join("ai/timelines")).unwrap();
    let write = |id: &str, fps: u8| {
        fs::write(films::place(dir, id), format!("{{\"fps\":{fps}.0}}")).unwrap();
    };
    write("001", 30);
    let before = snap(dir);
    write("001", 25);
    write("002", 30);
    let after = snap(dir);
    assert_eq!(told(&before, &after), "Changed a short's timeline");
    restore(dir, &before).unwrap();
    assert_eq!(films::ids(dir), ["001"]);
    assert!(snap(dir) == before);
    restore(dir, &after).unwrap();
    assert!(snap(dir) == after);
    assert_eq!(
        super::films::parted("t/001/api/seq"),
        (Some("001".into()), "api/seq")
    );
    assert_eq!(super::films::parted("t/../api/seq"), (None, "t/../api/seq"));
}
