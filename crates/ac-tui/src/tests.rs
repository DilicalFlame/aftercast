use super::*;
use ac_core::session::SessionMeta;
use aftercast::view::{SeriesChoice, SeriesInfo};

fn now() -> Timestamp {
    "2026-11-19T10:00:00Z".parse().unwrap()
}

#[test]
fn palette_commands() {
    assert_eq!(
        palette("cp Parser with nom", now()),
        Ok(Palette::Command(Command::Checkpoint {
            title: "Parser with nom".into(),
            pressed_at: now(),
            by: By::Palette
        }))
    );
    assert_eq!(
        palette("mark", now()),
        Ok(Palette::Command(Command::Mark {
            label: None,
            pressed_at: now(),
            by: By::Palette
        }))
    );
    assert_eq!(
        palette(" sync ", now()),
        Ok(Palette::Command(Command::Sync))
    );
    assert_eq!(palette("?", now()), Ok(Palette::Help));
    // :end asks (or confirms); with seconds, now or cancel it acts at once.
    assert_eq!(palette("end", now()), Ok(Palette::End));
    let end = |s| Ok(Palette::Command(Command::End { screen_s: s }));
    assert_eq!(palette("end 45", now()), end(45));
    assert_eq!(palette("end now", now()), end(0));
    assert_eq!(
        palette("end cancel", now()),
        Ok(Palette::Command(Command::CancelEnd))
    );
    assert!(palette("end 601", now()).is_err());
    assert!(
        palette("checkpoint", now())
            .unwrap_err()
            .contains("needs a title")
    );
    assert_eq!(
        palette("brb", now()),
        Ok(Palette::Command(Command::Brb {
            on: Some(true),
            by: By::Palette
        }))
    );
    assert_eq!(
        palette("privacy off", now()),
        Ok(Palette::Command(Command::Privacy {
            on: Some(false),
            by: By::Palette
        }))
    );
    assert_eq!(
        palette("scene Starting Soon", now()),
        Ok(Palette::Command(Command::Scene {
            name: "Starting Soon".into()
        }))
    );
    assert!(palette("privacy maybe", now()).is_err());
    assert_eq!(
        palette("say hello chat", now()),
        Ok(Palette::Command(Command::Say {
            text: "hello chat".into()
        }))
    );
    assert_eq!(
        palette("overlay toast off", now()),
        Ok(Palette::Command(Command::Overlay {
            name: "toast".into(),
            on: false
        }))
    );
    assert!(palette("overlay toast", now()).is_err());
    assert_eq!(
        palette("lat 2350", now()),
        Ok(Palette::Command(Command::LatencySample {
            counter: 2350,
            at: now()
        }))
    );
    assert!(palette("lat soon", now()).is_err());
    assert_eq!(palette("preflight", now()), Ok(Palette::Preflight));
    assert!(
        palette("frobnicate", now())
            .unwrap_err()
            .contains("unknown")
    );
}

fn sample_view(clock: &Clock) -> View {
    use ac_core::session::{Anchors, Status};
    let start = clock.now_ts().add_secs(-3725.0);
    let mut state = SessionState::default();
    let kinds = [
        EventKind::StreamStatus {
            status: StreamStatus::Live,
            source: ac_core::event::Source::Youtube,
        },
        EventKind::Checkpoint {
            cid: "1".into(),
            title: "Project setup".into(),
            pressed_at: start.add_secs(760.0),
            by: By::Tui,
            latency_corrected_s: None,
        },
        EventKind::Mark {
            label: Some("borrow checker rant".into()),
            pressed_at: start.add_secs(900.0),
            by: By::Tui,
            replay_path: None,
        },
    ];
    for kind in kinds {
        state.apply(&Event::new(clock, "tui", kind));
    }
    View {
        session: "2026-11-19_ep042".into(),
        readme: "sessions/2026/2026-11-19_ep042/README.md".into(),
        config: Arc::default(),
        config_path: "aftercast.toml".into(),
        begun: true,
        fresh: false,
        levels: ac_core::obs::Levels::default(),
        obs_scene: Arc::default(),
        obs_source: Arc::default(),
        samples: false,
        obs: Arc::new(ac_core::obs::Media {
            camera: false,
            transitions: Default::default(),
            studio: false,
            collections: Default::default(),
            scenes: vec!["Code".into(), "BRB".into()],
            audio: vec![ac_core::obs::Audio {
                name: "Mic/Aux".into(),
                kind: "wasapi_input_capture".into(),
                muted: false,
                volume_db: -3.0,
            }],
            items: vec![ac_core::obs::Item {
                scene: "Code".into(),
                source: "Camera".into(),
                id: 1,
                enabled: true,
                overlay: None,
                kind: "dshow_input".into(),
            }],
            devices: vec![
                ac_core::obs::Device {
                    input: "Mic/Aux".into(),
                    video: false,
                    name: "Microphone (Shure MV7)".into(),
                },
                ac_core::obs::Device {
                    input: "Camera".into(),
                    video: true,
                    name: "Logitech BRIO".into(),
                },
            ],
        }),
        meta: SessionMeta {
            schema_version: 1,
            id: "x".into(),
            episode: 42,
            series: String::new(),
            platform: "youtube".into(),
            video_id: "abcdefghijk".into(),
            live_chat_id: None,
            title_at_start: None,
            language: None,
            whisper_model: None,
            created_at: start,
            status: Status::Live,
            anchors: Anchors {
                yt_actual_start: Some(start),
                ..Anchors::default()
            },
        },
        state,
        chapters: Vec::new(),
        description: Some(Description {
            markdown: String::new(),
            text: "Line one".into(),
        }),
        render_error: None,
        quota_remaining: 9310,
        notice: Some("description pushed (8 chars)".into()),
        chat: Arc::new(VecDeque::from([ChatMessage {
            id: "m1".into(),
            t_received: start,
            t_published: None,
            author_channel_id: "UCbob".into(),
            author_name: "bob".into(),
            is_owner: false,
            is_moderator: false,
            is_member: false,
            kind: ac_core::chat::ChatKind::Text,
            text: "!q why rust over go?".into(),
            amount: None,
        }])),
        pending_title: None,
        latency_running: false,
        starting_since: None,
        ending_at: None,
        latency_s: 4.2,
        keys: KeysStatus::On,
        keys_per_min: vec![0, 10, 40],
        restart_series: None,
        rec: None,
        rec_s: 0.0,
        rehearse: false,
        title: String::new(),
        viewers: None,
        most_viewers: 0,
        overlays_off: Default::default(),
        series: SeriesInfo {
            slug: "idd".into(),
            all: vec![
                SeriesChoice {
                    slug: "idd".into(),
                    name: "Insomnia Driven Development".into(),
                    short: "IDD".into(),
                },
                SeriesChoice {
                    slug: "sd".into(),
                    name: "Saturday Diaries".into(),
                    short: "SD".into(),
                },
            ],
            name: "Insomnia Driven Development".into(),
            short: "IDD".into(),
            episodes: 42,
            aired_s: 90_000.0,
        },
        preflight: vec![
            Check {
                label: "OBS connected".into(),
                state: CheckState::Ok,
                detail: "ws://127.0.0.1:4455".into(),
                fix: String::new(),
            },
            Check {
                label: "OBS recording".into(),
                state: CheckState::Fail,
                detail: "the local recording is the editing source".into(),
                fix: "start recording in OBS (also :record start)".into(),
            },
        ],
        youtube: None,
    }
}

fn screen(app: &mut App, view: &View) -> String {
    screen_sized(app, view, 110, 16)
}

fn screen_sized(app: &mut App, view: &View, width: u16, height: u16) -> String {
    let mut terminal =
        ratatui::Terminal::new(ratatui::backend::TestBackend::new(width, height)).unwrap();
    terminal.draw(|f| app.draw(f, view)).unwrap();
    let buffer = terminal.backend().buffer().clone();
    (0..buffer.area.height)
        .map(|y| {
            (0..buffer.area.width)
                .map(|x| buffer[(x, y)].symbol())
                .collect::<String>()
        })
        .collect::<Vec<_>>()
        .join(
            "
",
        )
}

#[test]
fn a_recording_shows_takes_and_outline_and_has_its_own_keys() {
    use ac_core::command::OutputAction;
    let clock = Arc::new(Clock::new());
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("outline.md"), "# plan\n- Intro\n- Parser\n").unwrap();
    let mut view = sample_view(&clock);
    view.meta.video_id.clear();
    view.readme = dir.path().join("README.md");
    view.state.obs_record = Some(OutputState::Started);
    view.rec_s = 125.0;
    let now = clock.now_ts();
    view.state
        .retakes
        .push((now.add_secs(-12.0), now.add_secs(-2.0)));
    let (_tx, rx) = watch::channel(Arc::new(view.clone()));
    let (cmd_tx, mut cmd_rx) = mpsc::unbounded_channel();
    let mut app = App::new(clock.clone(), rx, cmd_tx);
    let press = |app: &mut App, code| app.key(KeyEvent::new(code, KeyModifiers::NONE), &view);
    press(&mut app, KeyCode::Esc);

    let text = screen_sized(&mut app, &view, 140, 20);
    assert!(text.contains("REC 00:02:05"), "{text}");
    assert!(text.contains("Takes"), "{text}");
    assert!(text.contains("bad take, 10 s cut"), "{text}");
    assert!(text.contains("Outline"), "{text}");
    assert!(text.contains("Intro"), "{text}");
    assert!(!text.contains("quota"), "{text}");
    assert!(!text.contains("Chat"), "{text}");

    press(&mut app, KeyCode::Char('x'));
    assert!(matches!(
        cmd_rx.try_recv().unwrap(),
        Command::Retake {
            since_mark: false,
            ..
        }
    ));
    press(&mut app, KeyCode::Char('X'));
    assert!(matches!(
        cmd_rx.try_recv().unwrap(),
        Command::Retake {
            since_mark: true,
            ..
        }
    ));
    press(&mut app, KeyCode::Char(' '));
    assert_eq!(
        cmd_rx.try_recv().unwrap(),
        Command::Record {
            action: OutputAction::Pause
        }
    );
    // Enter on the Outline starts its chapter.
    press(&mut app, KeyCode::Char('2'));
    press(&mut app, KeyCode::Enter);
    assert!(matches!(
        cmd_rx.try_recv().unwrap(),
        Command::Checkpoint { title, .. } if title == "Intro"
    ));
    press(&mut app, KeyCode::Char('s'));
    assert!(screen(&mut app, &view).contains("Stop recording"));
}

#[test]
fn draws_status_chapters_log_and_prompt() {
    let clock = Arc::new(Clock::new());
    let view = sample_view(&clock);
    let (_tx, rx) = watch::channel(Arc::new(view.clone()));
    let (cmd_tx, mut cmd_rx) = mpsc::unbounded_channel();
    let mut app = App::new(clock.clone(), rx, cmd_tx);

    // Home opens first (this session has started); Esc goes to the dashboard.
    let text = screen_sized(&mut app, &view, 110, 24);
    assert!(text.contains("STARTED"), "{text}");
    assert!(text.contains("Dashboard"), "{text}");
    assert!(text.contains("✖ OBS recording"), "{text}");
    app.key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE), &view);

    let text = screen(&mut app, &view);
    if std::env::var_os("SHOW_TUI").is_some() {
        println!("{text}");
    }
    assert!(text.contains("#042"), "{text}");
    assert!(text.contains("LIVE 01:02:05"), "{text}");
    assert!(text.contains("quota 9,310"), "{text}");
    assert!(text.contains("0:12:40  Project setup"), "{text}");
    assert!(text.contains("Project setup"), "{text}");
    assert!(text.contains("mark \"borrow checker rant\""), "{text}");
    assert!(text.contains("description pushed"), "{text}");
    assert!(text.contains("✖ 1 pre-flight"), "{text}");
    assert!(text.contains("keys ▁▃█"), "{text}");

    // `c` captures the time first; typing then Enter sends the checkpoint.
    let press = |app: &mut App, code| app.key(KeyEvent::new(code, KeyModifiers::NONE), &view);
    press(&mut app, KeyCode::Char('c'));
    let Mode::Input { pressed_at, .. } = app.mode.clone() else {
        panic!("prompt open")
    };
    assert!(screen(&mut app, &view).contains("Checkpoint title"));
    clock.advance(Duration::from_secs(30));
    for c in "Parser".chars() {
        press(&mut app, KeyCode::Char(c));
    }
    press(&mut app, KeyCode::Enter);
    assert_eq!(
        cmd_rx.try_recv().unwrap(),
        Command::Checkpoint {
            title: "Parser".into(),
            pressed_at,
            by: By::Tui
        }
    );

    // Esc cancels without recording anything.
    press(&mut app, KeyCode::Char('n'));
    press(&mut app, KeyCode::Char('x'));
    press(&mut app, KeyCode::Esc);
    assert!(cmd_rx.try_recv().is_err());

    // `s` previews, Enter pushes.
    press(&mut app, KeyCode::Char('s'));
    assert!(screen(&mut app, &view).contains("Description preview"));
    press(&mut app, KeyCode::Enter);
    assert_eq!(cmd_rx.try_recv().unwrap(), Command::Sync);

    // `r` queues the README for Neovim (opened by the run loop); nothing is pushed.
    press(&mut app, KeyCode::Char('r'));
    assert_eq!(app.edit_readme.as_deref(), Some(view.readme.as_path()));
    assert!(cmd_rx.try_recv().is_err());
}

#[test]
fn hotkey_checkpoints_prompt_in_order_and_save_untitled_after_timeout() {
    let clock = Arc::new(Clock::new());
    let view = sample_view(&clock);
    let (_tx, rx) = watch::channel(Arc::new(view.clone()));
    let (cmd_tx, mut cmd_rx) = mpsc::unbounded_channel();
    let (ext_tx, ext_rx) = std::sync::mpsc::channel();
    let mut app = App::new(clock.clone(), rx, cmd_tx);
    app.external = Some(ext_rx);
    app.mode = Mode::Normal;
    let first = clock.now_ts();
    ext_tx.send(External::Checkpoint(first)).unwrap();
    ext_tx
        .send(External::Checkpoint(first.add_secs(1.0)))
        .unwrap();
    app.poll_external(&view);
    assert!(screen(&mut app, &view).contains("Checkpoint title (hotkey)"));

    // Ten minutes later both are saved with default titles at their press times.
    clock.advance(Duration::from_secs(601));
    app.poll_external(&view);
    let saved: Vec<Command> = std::iter::from_fn(|| cmd_rx.try_recv().ok()).collect();
    let times: Vec<_> = saved
        .iter()
        .map(|c| match c {
            Command::Checkpoint {
                pressed_at,
                by: By::Hotkey,
                title,
            } => {
                assert!(title.starts_with("Checkpoint "));
                *pressed_at
            }
            other => panic!("{other:?}"),
        })
        .collect();
    assert_eq!(times, [first, first.add_secs(1.0)]);
    assert_eq!(app.mode, Mode::Normal);
}

#[test]
fn questions_pane_shows_and_dismisses_and_title_asks() {
    let clock = Arc::new(Clock::new());
    let mut view = sample_view(&clock);
    // The Super Chat arrives last but is pinned first.
    let asks = [
        ("q1", "bob", None),
        ("q2", "cy", None),
        ("s1", "eve", Some("₹100.00")),
    ];
    for (qid, author, amount) in asks {
        let kind = EventKind::QuestionAdd {
            qid: qid.into(),
            author: author.into(),
            author_id: format!("UC{author}"),
            text: "why rust?".into(),
            support: amount.map(|label: &str| ac_core::chat::Support {
                kind: ChatKind::Superchat,
                label: label.into(),
            }),
        };
        view.state.apply(&Event::new(&clock, "bot", kind));
    }
    let (_tx, rx) = watch::channel(Arc::new(view.clone()));
    let (cmd_tx, mut cmd_rx) = mpsc::unbounded_channel();
    let mut app = App::new(clock, rx, cmd_tx);
    app.mode = Mode::Normal;
    let text = screen(&mut app, &view);
    assert!(text.contains(" 2  Inbox All 3 · 1 to thank"), "{text}");
    assert!(
        text.contains(" ₹100.00  eve: why rust?"),
        "pinned first: {text}"
    );
    assert!(
        text.contains("bob: !q why rust over go?"),
        "chat pane: {text}"
    );
    assert!(text.contains("lat 4.2s"), "{text}");

    let press = |app: &mut App, code| app.key(KeyEvent::new(code, KeyModifiers::NONE), &view);
    press(&mut app, KeyCode::Char('2'));
    app.last_frame -= Duration::from_secs(1); // let the pane finish growing
    let text = screen(&mut app, &view);
    assert!(
        text.contains("All 3 · Questions 2 · Super Chats 1 ─"),
        "tabs when focused: {text}"
    );
    // `]` filters to questions: the Super Chat is hidden, q1 is first.
    press(&mut app, KeyCode::Char(']'));
    let text = screen(&mut app, &view);
    assert!(!text.contains("₹100.00  eve"), "{text}");
    press(&mut app, KeyCode::Char('j'));
    press(&mut app, KeyCode::Enter);
    assert_eq!(
        cmd_rx.try_recv().unwrap(),
        Command::Question {
            qid: "q2".into(),
            action: QuestionAction::Show
        }
    );
    press(&mut app, KeyCode::Char('x'));
    assert_eq!(
        cmd_rx.try_recv().unwrap(),
        Command::Question {
            qid: "q2".into(),
            action: QuestionAction::Dismiss
        }
    );
    // While the selected question is on stream, its border says so.
    let mut shown = view.clone();
    shown.state.apply(&Event::new(
        &Clock::new(),
        "tui",
        EventKind::QuestionShow { qid: "q2".into() },
    ));
    app.last_frame -= Duration::from_secs(1);
    press(&mut app, KeyCode::Char('j'));
    let text = screen(&mut app, &shown);
    assert!(
        text.contains("● ON STREAM · Enter mark answered · x dismiss"),
        "{text}"
    );
    press(&mut app, KeyCode::Char('k'));
    let text = screen(&mut app, &shown);
    assert!(
        text.contains("Enter show instead of cy · x dismiss"),
        "{text}"
    );
    press(&mut app, KeyCode::Char('j'));
    // `]` again: Super Chats only. A supporter is not dismissed; `t` thanks them.
    press(&mut app, KeyCode::Char(']'));
    screen(&mut app, &view);
    press(&mut app, KeyCode::Char('x'));
    assert!(cmd_rx.try_recv().is_err());
    assert!(
        app.message
            .as_deref()
            .unwrap_or("")
            .contains("thanked with t")
    );
    press(&mut app, KeyCode::Char('t'));
    assert_eq!(
        cmd_rx.try_recv().unwrap(),
        Command::Question {
            qid: "s1".into(),
            action: QuestionAction::Answer
        }
    );

    app.mode = Mode::ConfirmTitle("New title".into());
    assert!(screen(&mut app, &view).contains("Set the YouTube title"));
    press(&mut app, KeyCode::Char('y'));
    assert_eq!(
        cmd_rx.try_recv().unwrap(),
        Command::ConfirmTitle { ok: true }
    );
    assert_eq!(app.title_answered.as_deref(), Some("New title"));
}

#[test]
fn number_keys_focus_panes_and_tab_completes_commands() {
    let clock = Arc::new(Clock::new());
    let view = sample_view(&clock);
    let (_tx, rx) = watch::channel(Arc::new(view.clone()));
    let (cmd_tx, mut cmd_rx) = mpsc::unbounded_channel();
    let mut app = App::new(clock, rx, cmd_tx);
    app.mode = Mode::Normal;
    let press = |app: &mut App, code| app.key(KeyEvent::new(code, KeyModifiers::NONE), &view);
    for (key, pane) in [('1', Pane::Chat), ('4', Pane::Log), ('2', Pane::Questions)] {
        press(&mut app, KeyCode::Char(key));
        assert_eq!(app.focus, pane);
    }
    press(&mut app, KeyCode::Char('9'));
    assert_eq!(app.focus, Pane::Questions);

    press(&mut app, KeyCode::Char(':'));
    for c in "sy".chars() {
        press(&mut app, KeyCode::Char(c));
    }
    press(&mut app, KeyCode::Tab);
    press(&mut app, KeyCode::Enter);
    assert_eq!(cmd_rx.try_recv().unwrap(), Command::Sync);
}

#[test]
fn focused_pane_grows_and_quiet_panes_shrink_to_their_content() {
    let body = Rect::new(0, 0, 120, 40);
    let busy = [40, 40, 40, 40];
    for pane in Pane::ORDER {
        let areas = pane_areas(body, target_split(pane, body, busy));
        let focused = areas[pane.number() - 1];
        for (i, a) in areas.iter().enumerate() {
            assert!(a.height >= 3 && a.width >= 20, "{pane:?} pane {i}: {a:?}");
            assert!(focused.area() >= a.area(), "{pane:?} is the largest");
        }
    }
    // One chapter needs 4 rows (2 for content, 2 border): the log gets the rest.
    let split = target_split(Pane::Chat, body, [40, 4, 4, 40]);
    let [_, _, chapters, log] = pane_areas(body, split);
    assert_eq!((chapters.height, log.height), (4, 36));
    // Tiny terminals still split instead of panicking.
    let tiny = Rect::new(0, 0, 10, 4);
    let areas = pane_areas(tiny, target_split(Pane::Chat, tiny, busy));
    assert!(areas.iter().all(|a| a.width > 0));
}

#[test]
fn split_glides_to_the_focused_pane() {
    let clock = Arc::new(Clock::new());
    let view = sample_view(&clock);
    let (_tx, rx) = watch::channel(Arc::new(view.clone()));
    let (cmd_tx, _cmd_rx) = mpsc::unbounded_channel();
    let mut app = App::new(clock, rx, cmd_tx);
    app.mode = Mode::Normal;
    screen(&mut app, &view);
    app.last_frame -= Duration::from_secs(1); // one long frame finishes a move
    screen(&mut app, &view);
    assert!(!app.resizing());
    app.key(KeyEvent::new(KeyCode::Char('3'), KeyModifiers::NONE), &view);
    screen(&mut app, &view);
    assert!(app.resizing());
    app.last_frame -= Duration::from_secs(1);
    screen(&mut app, &view);
    assert!(!app.resizing());
}

#[test]
fn long_lines_end_in_an_ellipsis_and_the_cursor_line_wraps_in_full() {
    let line = || {
        Line::from(vec![
            Span::raw("bob: "),
            Span::raw("why rust over go for this project"),
        ])
    };
    let text = |l: &Line| {
        l.spans
            .iter()
            .map(|s| s.content.as_ref())
            .collect::<String>()
    };
    assert_eq!(text(&truncate(line(), 16)), "bob: why rust o…");
    assert_eq!(text(&truncate(line(), 80)), text(&line()));
    let rows: Vec<String> = wrap(line(), 16, 5).iter().map(text).collect();
    assert_eq!(
        rows,
        [
            "bob: why rust ",
            "     over go for",
            "     this ",
            "     project"
        ]
    );

    let entries = vec![(line(), 5), (line(), 5)];
    let rows = feed_rows(entries.clone(), None, false, 16, 10);
    assert_eq!(rows.len(), 2, "one row per entry when nothing is open");
    assert_eq!(feed_rows(entries.clone(), None, true, 16, 10).len(), 8);
    let rows = feed_rows(entries, Some(1), false, 16, 3);
    assert_eq!(
        rows.len(),
        3,
        "the open entry pushes older ones off the top"
    );
    assert_eq!(text(&rows[2]).trim_end(), "     project");
}

#[test]
fn feed_cursor_moves_inside_a_still_view_and_holds_while_new_lines_arrive() {
    let ids: Vec<String> = (0..10).map(|i| format!("m{i}")).collect();
    let make = |i: usize| (Line::raw(format!("message {i}")), 0);
    let text = |l: &Line| {
        l.spans
            .iter()
            .map(|s| s.content.as_ref())
            .collect::<String>()
    };
    let shown = |feed: &mut Feed, ids: &[String]| {
        let ids: Vec<&str> = ids.iter().map(String::as_str).collect();
        let (rows, newer) = feed.layout(&ids, make, true, false, (20, 4));
        let rows: Vec<String> = rows.iter().map(|r| text(r).trim_end().to_owned()).collect();
        (rows, newer)
    };
    let mut feed = Feed::default();
    let (rows, newer) = shown(&mut feed, &ids);
    assert_eq!(rows, ["message 6", "message 7", "message 8", "message 9"]);
    assert_eq!(newer, 0);

    // k moves the cursor up; the lines stay where they are until it reaches the top.
    let step = |feed: &mut Feed, ids: &[String], d| {
        let ids: Vec<&str> = ids.iter().map(String::as_str).collect();
        feed.step(d, &ids)
    };
    step(&mut feed, &ids, -3);
    let (rows, newer) = shown(&mut feed, &ids);
    assert_eq!(rows[0], "message 6");
    assert_eq!(newer, 3);
    assert_eq!(feed.cursor.as_deref(), Some("m6"));
    step(&mut feed, &ids, -1);
    assert_eq!(
        shown(&mut feed, &ids).0[0],
        "message 5",
        "scrolls at the edge"
    );

    // New chat while reading back moves neither the cursor nor the view.
    let mut more = ids.clone();
    more.extend(["m10".into(), "m11".into()]);
    let (rows, newer) = shown(&mut feed, &more);
    assert_eq!(rows, ["message 5", "message 6", "message 7", "message 8"]);
    assert_eq!(newer, 6);

    // Walking back down to the newest follows the feed again.
    step(&mut feed, &more, 100);
    assert_eq!(feed.cursor, None);
    assert_eq!(shown(&mut feed, &more).0[3], "message 11");
}

#[test]
fn done_tab_lists_handled_items_and_u_brings_the_last_one_back() {
    let clock = Arc::new(Clock::new());
    let mut view = sample_view(&clock);
    let add = |view: &mut View, qid: &str, author: &str, support: Option<&str>| {
        let kind = EventKind::QuestionAdd {
            qid: qid.into(),
            author: author.into(),
            author_id: format!("UC{author}"),
            text: "hi".into(),
            support: support.map(|label| ac_core::chat::Support {
                kind: ChatKind::Superchat,
                label: label.into(),
            }),
        };
        view.state.apply(&Event::new(&clock, "bot", kind));
    };
    add(&mut view, "q1", "bob", None);
    add(&mut view, "s1", "eve", Some("₹100.00"));
    add(&mut view, "q2", "cy", None);
    add(&mut view, "q3", "dan", None);
    for (secs, kind) in [
        (1, EventKind::QuestionAnswered { qid: "q1".into() }),
        (2, EventKind::QuestionAnswered { qid: "s1".into() }),
        (3, EventKind::QuestionDismiss { qid: "q2".into() }),
    ] {
        clock.advance(Duration::from_secs(secs));
        view.state.apply(&Event::new(&clock, "tui", kind));
    }
    let (_tx, rx) = watch::channel(Arc::new(view.clone()));
    let (cmd_tx, mut cmd_rx) = mpsc::unbounded_channel();
    let mut app = App::new(clock, rx, cmd_tx);
    app.mode = Mode::Normal;
    let press = |app: &mut App, code| app.key(KeyEvent::new(code, KeyModifiers::NONE), &view);
    press(&mut app, KeyCode::Char('2'));
    app.last_frame -= Duration::from_secs(1);
    let text = screen(&mut app, &view);
    // Too narrow for all five tabs: the empty ones give way.
    assert!(
        text.contains("Inbox All 1 · Questions 1 · Done 3"),
        "{text}"
    );
    assert!(
        text.contains("Enter show on stream · x dismiss · u undo"),
        "{text}"
    );

    // u from All brings back the last one handled: cy's dismissed question.
    press(&mut app, KeyCode::Char('u'));
    assert_eq!(
        cmd_rx.try_recv().unwrap(),
        Command::Question {
            qid: "q2".into(),
            action: QuestionAction::Reopen
        }
    );
    assert_eq!(
        app.message.as_deref(),
        Some("cy's question is back in the Inbox")
    );

    // Done lists newest first with what happened; Enter shows one again.
    press(&mut app, KeyCode::Char('['));
    let text = screen(&mut app, &view);
    let rows: Vec<&str> = text.lines().filter(|l| l.contains(": hi")).collect();
    assert!(rows[0].contains("✕") && rows[0].contains("cy"), "{rows:?}");
    assert!(rows[1].contains("♥") && rows[1].contains("eve"), "{rows:?}");
    assert!(rows[2].contains("✔") && rows[2].contains("bob"), "{rows:?}");
    assert!(text.contains("Enter/u back to waiting"), "{text}");
    press(&mut app, KeyCode::Char('j'));
    press(&mut app, KeyCode::Enter);
    assert_eq!(
        cmd_rx.try_recv().unwrap(),
        Command::Question {
            qid: "s1".into(),
            action: QuestionAction::Reopen
        }
    );
    assert_eq!(
        app.message.as_deref(),
        Some("eve's Super Chat is back in the Inbox")
    );
    press(&mut app, KeyCode::Char('x'));
    assert!(cmd_rx.try_recv().is_err(), "x does nothing in Done");
}

#[test]
fn palette_obs_and_settings_commands() {
    let p = |line: &str| palette(line, now());
    assert_eq!(
        p("mute Desktop Audio off"),
        Ok(Palette::Command(Command::Mute {
            input: "Desktop Audio".into(),
            on: Some(false)
        }))
    );
    assert_eq!(
        p("mute Mic/Aux"),
        Ok(Palette::Command(Command::Mute {
            input: "Mic/Aux".into(),
            on: None
        }))
    );
    assert_eq!(
        p("vol Mic/Aux -6dB"),
        Ok(Palette::Command(Command::Volume {
            input: "Mic/Aux".into(),
            db: -6.0
        }))
    );
    assert!(p("volume Mic").is_err());
    assert_eq!(
        p("hide Camera"),
        Ok(Palette::Command(Command::Source {
            source: "Camera".into(),
            scene: None,
            visible: Some(false)
        }))
    );
    assert_eq!(
        p("set tui.wrap_lines on"),
        Ok(Palette::Set {
            key: "tui.wrap_lines".into(),
            value: Some("on".into())
        })
    );
    assert_eq!(p("set"), Ok(Palette::Settings));
}

#[test]
fn typed_set_writes_the_config_and_tab_completes_from_obs() {
    let clock = Arc::new(Clock::new());
    let mut view = sample_view(&clock);
    view.state.scene = Some("Code".into());
    let dir = tempfile::tempdir().unwrap();
    view.config_path = dir.path().join("aftercast.toml");
    std::fs::write(&view.config_path, "").unwrap();
    let (_tx, rx) = watch::channel(Arc::new(view.clone()));
    let (cmd_tx, mut cmd_rx) = mpsc::unbounded_channel();
    let mut app = App::new(clock, rx, cmd_tx);
    app.mode = Mode::Normal;
    let press = |app: &mut App, code| app.key(KeyEvent::new(code, KeyModifiers::NONE), &view);
    let typed = |app: &mut App, text: &str| {
        press(app, KeyCode::Char(':'));
        for c in text.chars() {
            press(app, KeyCode::Char(c));
        }
    };
    // `:set stream.chapter_on_brb off` writes the file and reloads.
    typed(&mut app, "set stream.chapter_on_brb off");
    press(&mut app, KeyCode::Enter);
    assert_eq!(cmd_rx.try_recv().unwrap(), Command::Reload);
    let file = std::fs::read_to_string(&view.config_path).unwrap();
    assert!(file.contains("chapter_on_brb = false"), "{file}");
    // Tab completes the mic's name from OBS; Enter runs the full line.
    typed(&mut app, "mute mi");
    press(&mut app, KeyCode::Tab);
    press(&mut app, KeyCode::Enter);
    assert_eq!(
        cmd_rx.try_recv().unwrap(),
        Command::Mute {
            input: "Mic/Aux".into(),
            on: None
        }
    );
    // Ctrl+J moves down the list (typing j would type); Tab takes the pick.
    typed(&mut app, "s");
    let ctrl = |app: &mut App, c| {
        app.key(
            KeyEvent::new(KeyCode::Char(c), KeyModifiers::CONTROL),
            &view,
        )
    };
    ctrl(&mut app, 'j');
    ctrl(&mut app, 'j');
    ctrl(&mut app, 'k');
    assert_eq!(app.pick, 1);
    let Mode::Input { text, .. } = &app.mode else {
        panic!("palette open")
    };
    assert_eq!(text, "s");
    app.mode = Mode::Normal;
    // Enter on a half-typed name takes the suggestion first, then runs.
    typed(&mut app, "hide cam");
    press(&mut app, KeyCode::Enter);
    assert!(cmd_rx.try_recv().is_err());
    press(&mut app, KeyCode::Enter);
    assert_eq!(
        cmd_rx.try_recv().unwrap(),
        Command::Source {
            source: "Camera".into(),
            scene: None,
            visible: Some(false)
        }
    );
}

#[test]
fn palette_history_is_saved_and_offered_first() {
    let clock = Arc::new(Clock::new());
    let mut view = sample_view(&clock);
    let dir = tempfile::tempdir().unwrap();
    view.config_path = dir.path().join("aftercast.toml");
    let (_tx, rx) = watch::channel(Arc::new(view.clone()));
    let (cmd_tx, _cmd_rx) = mpsc::unbounded_channel();
    let mut app = App::new(clock.clone(), rx, cmd_tx);
    app.mode = Mode::Normal;
    let press = |app: &mut App, code| app.key(KeyEvent::new(code, KeyModifiers::NONE), &view);
    for line in ["mute Mic/Aux", "sync", "mute Mic/Aux"] {
        press(&mut app, KeyCode::Char(':'));
        for c in line.chars() {
            press(&mut app, KeyCode::Char(c));
        }
        press(&mut app, KeyCode::Enter);
    }
    let saved = std::fs::read_to_string(dir.path().join("state").join("history")).unwrap();
    assert_eq!(
        saved,
        "sync
mute Mic/Aux
"
    );
    // A fresh TUI reads it back: the newest line is the first suggestion.
    let (_tx, rx) = watch::channel(Arc::new(view.clone()));
    let (cmd_tx, _cmd_rx) = mpsc::unbounded_channel();
    let mut app = App::new(clock, rx, cmd_tx);
    app.mode = Mode::Normal;
    app.key(KeyEvent::new(KeyCode::Char(':'), KeyModifiers::NONE), &view);
    assert_eq!(app.suggestions("", &view)[0].line, "mute Mic/Aux");
}

/// The whole screen as text, at `w` by `h`.
fn text_at(app: &mut App, view: &View, w: u16, h: u16) -> String {
    let mut t = ratatui::Terminal::new(ratatui::backend::TestBackend::new(w, h)).unwrap();
    t.draw(|f| app.draw(f, view)).unwrap();
    let b = t.backend().buffer().clone();
    (0..b.area.height)
        .map(|y| {
            (0..b.area.width)
                .map(|x| b[(x, y)].symbol())
                .collect::<String>()
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// A view with two scenes holding sources and a second audio input placed in BRB.
fn studio_view(clock: &Clock) -> View {
    let mut view = sample_view(clock);
    view.state.scene = Some("Code".into());
    let obs = Arc::make_mut(&mut view.obs);
    obs.audio.push(ac_core::obs::Audio {
        name: "Music".into(),
        kind: "ffmpeg_source".into(),
        muted: false,
        volume_db: 0.0,
    });
    obs.items.push(ac_core::obs::Item {
        scene: "BRB".into(),
        source: "Music".into(),
        id: 7,
        enabled: true,
        overlay: None,
        kind: "ffmpeg_source".into(),
    });
    view
}

#[test]
fn a_draft_home_starts_on_s_and_quits_keeping_nothing_on_q() {
    let clock = Arc::new(Clock::new());
    let mut view = sample_view(&clock);
    view.begun = false;
    view.fresh = true;
    let (_tx, rx) = watch::channel(Arc::new(view.clone()));
    let (cmd_tx, mut cmd_rx) = mpsc::unbounded_channel();
    let mut app = App::new(clock.clone(), rx, cmd_tx);
    let text = screen(&mut app, &view);
    // Top right: the buttons, the draft tag and the verdict; no status bar on Home.
    assert!(text.contains("Start") && text.contains("Quit"), "{text}");
    assert!(text.contains("DRAFT"), "{text}");
    // A margin row on top, then the episode.
    let mut lines = text.lines();
    assert!(lines.next().unwrap().trim().is_empty(), "{text}");
    assert!(lines.next().unwrap().contains("#042"), "{text}");
    // The footer of key hints stays under Home.
    assert!(text.lines().last().unwrap().contains("Tab"), "{text}");
    let press = |app: &mut App, code| app.key(KeyEvent::new(code, KeyModifiers::NONE), &view);
    // Esc does not leave a draft Home.
    press(&mut app, KeyCode::Esc);
    assert_eq!(app.mode, Mode::Preflight);
    // The palette opens over Home, settings as its own page; both come back to it.
    for open in [':', ','] {
        press(&mut app, KeyCode::Char(open));
        assert_ne!(app.mode, Mode::Preflight);
        let text = screen(&mut app, &view);
        let page = if open == ':' { "#042" } else { "Settings" };
        assert!(text.contains(page), "{open}: {text}");
        press(&mut app, KeyCode::Esc);
        assert_eq!(app.mode, Mode::Preflight, "back to Home after {open}");
    }
    // The buttons' keys work whatever has the focus: s starts and leaves for the
    // dashboard (uppercase S is the streaming fix).
    press(&mut app, KeyCode::Tab);
    press(&mut app, KeyCode::Char('s'));
    assert_eq!(cmd_rx.try_recv().unwrap(), Command::Begin);
    assert_eq!(app.mode, Mode::Normal);
    // While the broadcast is upcoming the same key is Go Live.
    app.mode = Mode::Preflight;
    let mut upcoming = view.clone();
    upcoming.state.stream = Some(StreamStatus::Upcoming);
    assert!(screen(&mut app, &upcoming).contains("Go Live"));
    app.key(
        KeyEvent::new(KeyCode::Char('s'), KeyModifiers::NONE),
        &upcoming,
    );
    assert_eq!(cmd_rx.try_recv().unwrap(), Command::GoLive);
    app.mode = Mode::Preflight;
    press(&mut app, KeyCode::Char('q'));
    assert_eq!(cmd_rx.try_recv().unwrap(), Command::Quit);
    assert!(app.exit);
}

#[test]
fn home_shows_what_youtube_reports() {
    let clock = Arc::new(Clock::new());
    let mut view = sample_view(&clock);
    view.begun = false;
    let (_tx, rx) = watch::channel(Arc::new(view.clone()));
    let (cmd_tx, _cmd_rx) = mpsc::unbounded_channel();
    let mut app = App::new(clock.clone(), rx, cmd_tx);
    assert!(screen_sized(&mut app, &view, 120, 30).contains("YOUTUBE"));
    view.youtube = Some(ac_core::youtube::LiveStatus {
        life_cycle: "ready".into(),
        privacy: Some("unlisted".into()),
        stream: Some("active".into()),
        health: Some("good".into()),
        resolution: Some("1080p".into()),
        frame_rate: Some("60fps".into()),
        latency: Some("low".into()),
        dvr: Some(true),
        issues: vec!["Bitrate is low".into()],
        ..Default::default()
    });
    let text = screen_sized(&mut app, &view, 120, 30);
    if std::env::var_os("SHOW_TUI").is_some() {
        println!("{text}");
    }
    for want in [
        "ready",
        "unlisted",
        "receiving · good",
        "1080p · 60fps",
        "low latency · DVR on",
        "Bitrate is low",
    ] {
        assert!(text.contains(want), "{want}: {text}");
    }
}

#[test]
fn tab_moves_between_cards_j_k_inside_and_ctrl_between_scenes() {
    let clock = Arc::new(Clock::new());
    let mut view = studio_view(&clock);
    view.begun = false;
    view.fresh = true;
    let (_tx, rx) = watch::channel(Arc::new(view.clone()));
    let (cmd_tx, mut cmd_rx) = mpsc::unbounded_channel();
    let mut app = App::new(clock, rx, cmd_tx);
    let key = |app: &mut App, code, mods| app.key(KeyEvent::new(code, mods), &view);
    let press = |app: &mut App, code| key(app, code, KeyModifiers::NONE);
    let ctrl = |app: &mut App, code| key(app, code, KeyModifiers::CONTROL);
    // Columns: Checks (focused first), Sources, Mixer.
    assert_eq!(app.home.card, home::Card::Checks);
    let text = text_at(&mut app, &view, 110, 30);
    assert!(text.contains("⏎ record"), "{text}");
    press(&mut app, KeyCode::Enter);
    assert_eq!(
        cmd_rx.try_recv().unwrap(),
        Command::Record {
            action: ac_core::command::OutputAction::Start
        }
    );
    // j inside a one-item card wraps onto itself: the focus stays in Checks.
    press(&mut app, KeyCode::Char('j'));
    assert_eq!(app.home.card, home::Card::Checks);
    // Sources of the scene on air; Enter hides the camera there.
    press(&mut app, KeyCode::Tab);
    assert_eq!(app.home.card, home::Card::Sources);
    press(&mut app, KeyCode::Enter);
    assert_eq!(
        cmd_rx.try_recv().unwrap(),
        Command::Source {
            source: "Camera".into(),
            scene: Some("Code".into()),
            visible: None
        }
    );
    // Mixer: Code uses the mic only; Ctrl+j to BRB adds its Music.
    press(&mut app, KeyCode::Tab);
    assert_eq!(app.home.card, home::Card::Mixer);
    let text = text_at(&mut app, &view, 110, 30);
    assert!(
        text.contains("Mic/Aux") && !text.contains("Music"),
        "{text}"
    );
    ctrl(&mut app, KeyCode::Char('j'));
    assert_eq!(app.home.scene.as_deref(), Some("BRB"));
    let text = text_at(&mut app, &view, 110, 30);
    assert!(text.contains("Music"), "{text}");
    press(&mut app, KeyCode::Char('j'));
    press(&mut app, KeyCode::Char('l'));
    assert_eq!(
        cmd_rx.try_recv().unwrap(),
        Command::Volume {
            input: "Music".into(),
            db: 1.0
        }
    );
    // Ctrl+k back to Code; Shift+Tab back to Sources; Tab past the last card wraps to
    // the first.
    ctrl(&mut app, KeyCode::Up);
    assert_eq!(app.home.scene.as_deref(), Some("Code"));
    press(&mut app, KeyCode::BackTab);
    assert_eq!(app.home.card, home::Card::Sources);
    press(&mut app, KeyCode::Tab);
    press(&mut app, KeyCode::Tab);
    assert_eq!(app.home.card, home::Card::Checks);
    // Numbers jump straight to a card.
    press(&mut app, KeyCode::Char('3'));
    assert_eq!(app.home.card, home::Card::Mixer);
    press(&mut app, KeyCode::Char('1'));
    assert_eq!(app.home.card, home::Card::Checks);
}

#[test]
fn both_layouts_draw_tabs_switch_and_v_switches_the_layout() {
    use ac_core::config::HomeLayout;
    let clock = Arc::new(Clock::new());
    let mut view = studio_view(&clock);
    let dir = tempfile::tempdir().unwrap();
    view.config_path = dir.path().join("aftercast.toml");
    std::fs::write(&view.config_path, "").unwrap();

    // Columns: Checks counts what passes (no Status: the tabs layout has it), Sources and the
    // Mixer carry the scenes as tabs (shortest unique names, the one on air marked).
    let (_tx, rx) = watch::channel(Arc::new(view.clone()));
    let (cmd_tx, _cmd_rx) = mpsc::unbounded_channel();
    let mut app = App::new(clock.clone(), rx, cmd_tx);
    let text = text_at(&mut app, &view, 110, 26);
    assert!(text.contains("✔ 1/2"), "{text}");
    assert!(!text.contains("OBS connected"), "{text}");
    assert!(!text.contains("STATUS"), "{text}");
    assert!(text.contains("●Cod") && text.contains("BRB"), "{text}");

    // Tabs: Checks lists passing ones too, beside Status, Session and Mic.
    let mut config = ac_core::config::Config::default();
    config.tui.home_layout = HomeLayout::Tabs;
    view.config = Arc::new(config);
    let (_tx, rx) = watch::channel(Arc::new(view.clone()));
    let (cmd_tx, _cmd_rx) = mpsc::unbounded_channel();
    let mut app = App::new(clock.clone(), rx, cmd_tx);
    let text = text_at(&mut app, &view, 110, 30);
    assert!(text.contains("✔ OBS connected"), "{text}");
    assert!(text.contains("SESSION") && !text.contains("MIC"), "{text}");
    // The mic's and camera's hardware.
    assert!(
        text.contains("Microphone (Shure MV7)") && text.contains("Logitech BRIO"),
        "{text}"
    );
    // A number opens its tab.
    app.key(KeyEvent::new(KeyCode::Char('3'), KeyModifiers::NONE), &view);
    assert_eq!(app.home.card, home::Card::Sources);
    app.key(KeyEvent::new(KeyCode::Char('1'), KeyModifiers::NONE), &view);
    let next =
        |app: &mut App| app.key(KeyEvent::new(KeyCode::Char(']'), KeyModifiers::NONE), &view);
    // Mixer, with every scene listed on the right.
    next(&mut app);
    assert_eq!(app.home.card, home::Card::Mixer);
    let text = text_at(&mut app, &view, 110, 26);
    assert!(text.contains("Scenes") && text.contains("● Code"), "{text}");
    // Sources.
    next(&mut app);
    let text = text_at(&mut app, &view, 110, 26);
    assert!(text.contains("Camera"), "{text}");

    // v writes the other layout and asks for a reload.
    let (_tx, rx) = watch::channel(Arc::new(view.clone()));
    let (cmd_tx, mut cmd_rx) = mpsc::unbounded_channel();
    let mut app = App::new(clock, rx, cmd_tx);
    app.key(KeyEvent::new(KeyCode::Char('v'), KeyModifiers::NONE), &view);
    assert_eq!(cmd_rx.try_recv().unwrap(), Command::Reload);
    let file = std::fs::read_to_string(&view.config_path).unwrap();
    assert!(file.contains("home_layout = \"columns\""), "{file}");
    // Layouts that were removed load as columns.
    for old in ["page", "row", "classic"] {
        std::fs::write(
            &view.config_path,
            format!("[tui]\nhome_layout = \"{old}\"\n"),
        )
        .unwrap();
        let config = ac_core::config::Config::load(&view.config_path).unwrap();
        assert_eq!(config.tui.home_layout, HomeLayout::Columns, "{old}");
    }
}

#[test]
fn mic_muted_shows_in_the_status_bar() {
    let clock = Arc::new(Clock::new());
    let mut view = sample_view(&clock);
    Arc::make_mut(&mut view.obs).audio[0].muted = true;
    let (_tx, rx) = watch::channel(Arc::new(view.clone()));
    let (cmd_tx, _cmd_rx) = mpsc::unbounded_channel();
    let mut app = App::new(clock, rx, cmd_tx);
    app.mode = Mode::Normal;
    assert!(screen(&mut app, &view).contains("MIC MUTED"));
}

#[test]
fn go_live_shows_the_starting_banner_at_once() {
    let clock = Arc::new(Clock::new());
    let mut view = sample_view(&clock);
    view.begun = false;
    view.state.stream = Some(StreamStatus::Upcoming);
    let starting = view.config.obs.scenes.starting.clone();
    let scenes = &mut Arc::make_mut(&mut view.obs).scenes;
    if !scenes.contains(&starting) {
        scenes.push(starting);
    }
    let (_tx, rx) = watch::channel(Arc::new(view.clone()));
    let (cmd_tx, mut cmd_rx) = mpsc::unbounded_channel();
    let mut app = App::new(clock, rx, cmd_tx);
    app.mode = Mode::Preflight;
    app.key(KeyEvent::new(KeyCode::Char('s'), KeyModifiers::NONE), &view);
    assert_eq!(cmd_rx.try_recv().unwrap(), Command::GoLive);
    // OBS has not switched scenes yet, and the banner is already up.
    assert!(!on_starting(&view));
    let text = screen(&mut app, &view);
    assert!(text.contains("On air soon"), "{text}");
}

#[test]
fn home_shows_the_series_loudly_and_c_switches_it() {
    let clock = Arc::new(Clock::new());
    let mut view = sample_view(&clock);
    view.begun = false;
    view.fresh = true;
    let (_tx, rx) = watch::channel(Arc::new(view.clone()));
    let (cmd_tx, mut cmd_rx) = mpsc::unbounded_channel();
    let mut app = App::new(clock, rx, cmd_tx);
    app.mode = Mode::Preflight;
    let text = text_at(&mut app, &view, 130, 40);
    assert!(
        text.contains("SERIES") && text.contains("INSOMNIA DRIVEN DEVELOPMENT"),
        "{text}"
    );
    assert!(
        text.contains("c: change") && text.contains("s · IDD"),
        "{text}"
    );
    // c opens the picker on the current series; j and Enter switch to the next one.
    app.key(KeyEvent::new(KeyCode::Char('c'), KeyModifiers::NONE), &view);
    assert_eq!(app.mode, Mode::SeriesPick(0));
    // Home stays under the list (not the dashboard), and Esc comes back to it.
    let text = screen(&mut app, &view);
    assert!(
        text.contains("Saturday Diaries") && text.contains("Checks"),
        "{text}"
    );
    app.key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE), &view);
    assert_eq!(app.mode, Mode::Preflight);
    app.key(KeyEvent::new(KeyCode::Char('c'), KeyModifiers::NONE), &view);
    app.key(KeyEvent::new(KeyCode::Char('j'), KeyModifiers::NONE), &view);
    app.key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE), &view);
    assert_eq!(
        cmd_rx.try_recv().unwrap(),
        Command::Series { name: "sd".into() }
    );
    // A resumed session cannot change series.
    view.fresh = false;
    app.mode = Mode::Preflight;
    app.key(KeyEvent::new(KeyCode::Char('c'), KeyModifiers::NONE), &view);
    assert_eq!(app.mode, Mode::Preflight);
}

#[test]
fn starting_scene_shows_the_banner_and_enter_moves_on() {
    let clock = Arc::new(Clock::new());
    let mut view = sample_view(&clock);
    view.state.scene = Some("Starting Soon".into());
    let (_tx, rx) = watch::channel(Arc::new(view.clone()));
    let (cmd_tx, mut cmd_rx) = mpsc::unbounded_channel();
    let mut app = App::new(clock, rx, cmd_tx);
    app.mode = Mode::Normal;
    let text = screen(&mut app, &view);
    assert!(
        text.contains("On air soon") && text.contains("go to Code"),
        "{text}"
    );
    app.key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE), &view);
    assert_eq!(
        cmd_rx.try_recv().unwrap(),
        Command::Scene {
            name: "Code".into()
        }
    );
}

#[test]
fn the_end_prompt_shows_the_banner_and_its_keys() {
    let clock = Arc::new(Clock::new());
    let view = sample_view(&clock);
    let (_tx, rx) = watch::channel(Arc::new(view.clone()));
    let (cmd_tx, mut cmd_rx) = mpsc::unbounded_channel();
    let mut app = App::new(clock, rx, cmd_tx);
    app.mode = Mode::Ended;
    // Wide: one line of letters; narrow: the words stack; the keys are always there.
    for (w, h) in [(120, 24), (60, 24), (40, 12)] {
        let text = screen_sized(&mut app, &view, w, h);
        assert!(
            text.contains("Off air") && text.contains("Finalize"),
            "{w}x{h}
{text}"
        );
        assert!(
            text.contains("keep open") || w < 60,
            "{w}x{h}
{text}"
        );
    }
    // It lists what the end is still getting through, and ticks it off when done.
    let mut busy = view.clone();
    busy.state.obs_stream = Some(OutputState::Started);
    busy.state.obs_record = Some(OutputState::Started);
    let text = screen_sized(&mut app, &busy, 120, 30);
    assert!(text.contains("OBS is stopping the stream"), "{text}");
    assert!(text.contains("OBS is closing the recording"), "{text}");
    busy.state.obs_stream = Some(OutputState::Stopped);
    busy.state.obs_record = Some(OutputState::Stopped);
    let text = screen_sized(&mut app, &busy, 120, 30);
    assert!(
        text.contains("OBS stopped the stream") && text.contains("✓"),
        "{text}"
    );
    app.key(KeyEvent::new(KeyCode::Char('f'), KeyModifiers::NONE), &view);
    assert_eq!(cmd_rx.try_recv().unwrap(), Command::Finalize);
}

#[test]
fn comma_opens_settings_and_a_change_is_saved_then_reloaded() {
    let clock = Arc::new(Clock::new());
    let mut view = sample_view(&clock);
    let dir = tempfile::tempdir().unwrap();
    view.config_path = dir.path().join("aftercast.toml");
    std::fs::write(
        &view.config_path,
        "# keep me
",
    )
    .unwrap();
    let (_tx, rx) = watch::channel(Arc::new(view.clone()));
    let (cmd_tx, mut cmd_rx) = mpsc::unbounded_channel();
    let mut app = App::new(clock, rx, cmd_tx);
    app.mode = Mode::Normal;
    let press = |app: &mut App, code| app.key(KeyEvent::new(code, KeyModifiers::NONE), &view);
    press(&mut app, KeyCode::Char(','));
    // Sections are alphabetical: Display is the fourth.
    press(&mut app, KeyCode::Char('4'));
    let text = screen(&mut app, &view);
    assert!(
        text.contains("Settings") && text.contains("Wrap long lines"),
        "{text}"
    );
    press(&mut app, KeyCode::Char(' '));
    assert_eq!(cmd_rx.try_recv().unwrap(), Command::Reload);
    let file = std::fs::read_to_string(&view.config_path).unwrap();
    assert!(
        file.starts_with("# keep me") && file.contains("wrap_lines = true"),
        "{file}"
    );
    press(&mut app, KeyCode::Esc);
    assert_eq!(app.mode, Mode::Normal);
}

#[test]
fn gauge_fills_and_turns_red_past_the_limit() {
    assert_eq!(gauge(0, 5000, 5), ("▱▱▱▱▱".into(), OK));
    assert_eq!(gauge(4500, 5000, 5), ("▰▰▰▰▰".into(), WARN));
    assert_eq!(gauge(6000, 5000, 5).1, ACCENT);
}

#[test]
fn sparkline_scales_to_the_peak() {
    assert_eq!(sparkline(&[0, 10, 40, 20]), "▁▃█▅");
    assert_eq!(sparkline(&[0, 0]), "▁▁");
}

#[test]
fn thousands_separators() {
    assert_eq!(thousands(9310), "9,310");
    assert_eq!(thousands(999), "999");
    assert_eq!(thousands(-1500), "-1,500");
    assert_eq!(thousands(1_000_000), "1,000,000");
}

#[test]
fn a_key_changed_in_the_app_is_changed_here_too() {
    let mut keys = ac_core::action::Keys::default();
    keys.own
        .insert("live-mark".into(), ac_core::action::Own::One("k".into()));
    let press = |c| keys::usual_key(KeyCode::Char(c), &keys, true);
    assert_eq!(press('k'), KeyCode::Char('m'));
    assert_eq!(press('m'), KeyCode::Null);
    assert_eq!(press('X'), KeyCode::Char('X'));
    assert_eq!(press(' '), KeyCode::Char(' '));
    assert_eq!(press('q'), KeyCode::Char('q'));
}
