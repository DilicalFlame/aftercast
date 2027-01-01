use super::*;

struct Fake {
    asked: Vec<String>,
}

fn session(i: u32) -> SessionRow {
    SessionRow {
        name: format!("2026-11-19_ep00{i}"),
        date: "2026-11-19".into(),
        series: "idd".into(),
        status: "posted".into(),
        length: "1:00:00".into(),
        steps: "post".into(),
        title: "t".into(),
        rehearse: false,
        path: "p".into(),
    }
}

fn command(title: &str, run: Run) -> Item {
    Item::Command(CommandRow {
        title: title.into(),
        detail: String::new(),
        run,
    })
}

impl Backend for Fake {
    fn search(&mut self, q: &Query, deep: bool, target: Option<&Item>) -> Result<Outcome, String> {
        self.asked.push(format!(
            "{:?}|{}|{:?}|{}|{}",
            q.scope,
            q.text,
            q.filters,
            deep,
            target.is_some()
        ));
        let items = match q.scope {
            Scope::Everything | Scope::Sessions if q.text.is_empty() => {
                vec![Item::Session(session(1)), Item::Session(session(2))]
            }
            Scope::Everything => (0..3)
                .map(|i| {
                    Item::Hit(Row {
                        kind: "chat".into(),
                        session: "2026-11-19_ep001".into(),
                        when: format!("0:0{i}:00"),
                        who: String::new(),
                        text: format!("{} {i}", q.text),
                        how: String::new(),
                    })
                })
                .collect(),
            Scope::Sessions => vec![Item::Session(session(1))],
            Scope::Series => vec![Item::Series(SeriesRow {
                slug: "idd".into(),
                name: "IDD".into(),
                episodes: 2,
                length: "2:00:00".into(),
                next: 3,
                current: true,
            })],
            Scope::Actions => vec![
                command("Read the description", Run::Page("description".into())),
                command("Run post", Run::External(vec!["post".into(), "x".into()])),
                command("Delete", Run::Ask(Action::DeleteSession("x".into()))),
            ],
        };
        Ok(Outcome {
            items,
            notes: vec![],
        })
    }
    fn preview(&mut self, item: &Item) -> String {
        format!("preview of {}", item_name(item))
    }
    fn page(&mut self, _: &Item, what: &str) -> Result<String, String> {
        Ok(what.to_owned())
    }
    fn values(&mut self, key: &str, prefix: &str) -> Vec<Suggestion> {
        if key == "series" {
            ["idd", "rdd"]
                .iter()
                .filter(|s| s.starts_with(prefix))
                .map(|s| Suggestion {
                    value: (*s).into(),
                    detail: "3 episodes".into(),
                })
                .collect()
        } else {
            vec![]
        }
    }
    fn totals(&mut self) -> Totals {
        Totals {
            episodes: 2,
            series: 1,
            next: Some(("IDD".into(), 3)),
        }
    }
    fn warn(&mut self, _: &Action) -> String {
        "this deletes".into()
    }
    fn act(&mut self, _: &Action) -> Result<String, String> {
        Ok("done".into())
    }
    fn cli(&self, args: &[String]) -> Vec<String> {
        args.to_vec()
    }
}

fn browser() -> (Browser, Fake) {
    let mut f = Fake { asked: vec![] };
    let mut b = Browser::new("");
    b.refresh(&mut f, false);
    (b, f)
}

fn press(b: &mut Browser, f: &mut Fake, code: KeyCode) -> Act {
    key(b, f, code, KeyModifiers::NONE)
}

fn key(b: &mut Browser, f: &mut Fake, code: KeyCode, mods: KeyModifiers) -> Act {
    let act = b.key(KeyEvent::new(code, mods));
    if b.dirty {
        b.dirty = false;
        b.refresh(f, false);
    }
    act
}

fn type_text(b: &mut Browser, f: &mut Fake, text: &str) {
    for c in text.chars() {
        press(b, f, KeyCode::Char(c));
    }
}

#[test]
fn the_prompt_is_parsed_into_list_filters_and_words() {
    let q = parse("kind:chat,question since:2w borrow checker");
    assert_eq!(
        (q.scope, q.text.as_str()),
        (Scope::Everything, "borrow checker")
    );
    assert_eq!(q.filter("kind"), Some("chat,question"));
    assert_eq!(q.filter("since"), Some("2w"));
    let q = parse("@ status:posted steps:none ep");
    assert_eq!(
        (q.scope, q.text.as_str(), q.filters.len()),
        (Scope::Sessions, "ep", 2)
    );
    assert_eq!(parse("#rdd").scope, Scope::Series);
    assert_eq!(parse("> del").scope, Scope::Actions);
    // Not a filter: an unknown key, or no value yet.
    assert_eq!(
        parse("http://x.com nope:1 kind:").text,
        "http://x.com nope:1 kind:"
    );
}

#[test]
fn an_empty_prompt_shows_the_lists_and_the_newest_sessions() {
    let (mut b, mut f) = browser();
    assert!(matches!(b.items[0], Item::Menu(_)));
    assert_eq!(
        b.items
            .iter()
            .filter(|i| matches!(i, Item::Menu(_)))
            .count(),
        4
    );
    assert!(matches!(b.items[4], Item::Session(_)));
    b.update_preview(&mut f);
    assert!(b.preview.contains("filters that work here"));
    // Picking "@ sessions" puts the sigil in the prompt.
    press(&mut b, &mut f, KeyCode::Down);
    press(&mut b, &mut f, KeyCode::Enter);
    assert_eq!(b.input, "@");
    assert_eq!(b.query().scope, Scope::Sessions);
}

#[test]
fn completion_offers_filters_then_values_and_tab_takes_them() {
    let (mut b, mut f) = browser();
    type_text(&mut b, &mut f, "ser");
    assert_eq!(
        b.popup.iter().map(|s| s.token.as_str()).collect::<Vec<_>>(),
        ["series:"]
    );
    press(&mut b, &mut f, KeyCode::Tab);
    assert_eq!(b.input, "series:");
    // Values come from the backend.
    assert_eq!(b.popup.len(), 2);
    type_text(&mut b, &mut f, "r");
    assert_eq!(b.popup.len(), 1);
    press(&mut b, &mut f, KeyCode::Tab);
    assert_eq!(b.input, "series:rdd ");
    assert!(b.popup.is_empty());
    // Kinds are a comma list: the last piece completes.
    type_text(&mut b, &mut f, "kind:chat,sp");
    assert_eq!(b.popup[0].token, "kind:chat,spoken");
    press(&mut b, &mut f, KeyCode::Down);
    press(&mut b, &mut f, KeyCode::Enter);
    assert_eq!(b.input, "series:rdd kind:chat,spoken ");
    // Filters that do not belong to the list are not offered: status is for sessions.
    let (mut b, mut f) = browser();
    type_text(&mut b, &mut f, "stat");
    assert!(b.popup.is_empty());
    let (mut b, mut f) = browser();
    type_text(&mut b, &mut f, "@stat");
    assert_eq!(b.popup[0].token, "status:");
}

#[test]
fn esc_closes_completions_then_clears_then_quits() {
    let (mut b, mut f) = browser();
    type_text(&mut b, &mut f, "ser");
    assert!(matches!(press(&mut b, &mut f, KeyCode::Esc), Act::None));
    assert!(b.popup_off && !b.input.is_empty());
    assert!(matches!(press(&mut b, &mut f, KeyCode::Esc), Act::None));
    assert!(b.input.is_empty());
    assert!(matches!(press(&mut b, &mut f, KeyCode::Esc), Act::Quit));
}

#[test]
fn enter_opens_hits_and_sessions_and_uses_a_series() {
    let (mut b, mut f) = browser();
    type_text(&mut b, &mut f, "hello");
    assert!(matches!(b.items[0], Item::Hit(_)));
    assert!(
        matches!(press(&mut b, &mut f, KeyCode::Enter), Act::Page { ref what, .. } if what == "hit")
    );
    let (mut b, mut f) = browser();
    type_text(&mut b, &mut f, "@");
    assert!(
        matches!(press(&mut b, &mut f, KeyCode::Enter), Act::Page { ref what, .. } if what == "description")
    );
    let (mut b, mut f) = browser();
    type_text(&mut b, &mut f, "#");
    assert!(matches!(
        press(&mut b, &mut f, KeyCode::Enter),
        Act::Do(Action::UseSeries(_))
    ));
}

#[test]
fn ctrl_o_lists_the_actions_for_the_selected_item() {
    let (mut b, mut f) = browser();
    type_text(&mut b, &mut f, "hello");
    assert!(matches!(
        key(&mut b, &mut f, KeyCode::Char('o'), KeyModifiers::CONTROL),
        Act::None
    ));
    assert_eq!(b.query().scope, Scope::Actions);
    assert!(
        f.asked.last().unwrap().ends_with("|true"),
        "the actions are asked for the target"
    );
    assert!(
        matches!(press(&mut b, &mut f, KeyCode::Enter), Act::Page { ref what, .. } if what == "description")
    );
    press(&mut b, &mut f, KeyCode::Down);
    assert!(
        matches!(press(&mut b, &mut f, KeyCode::Enter), Act::External(ref a) if a[0] == "post")
    );
    press(&mut b, &mut f, KeyCode::Down);
    let Act::Warn(a) = press(&mut b, &mut f, KeyCode::Enter) else {
        panic!("delete asks first")
    };
    assert_eq!(a, Action::DeleteSession("x".into()));
    b.modal = Some(Modal::Confirm {
        text: String::new(),
        action: a,
        need: None,
        typed: String::new(),
    });
    assert!(matches!(
        press(&mut b, &mut f, KeyCode::Char('y')),
        Act::Do(Action::DeleteSession(_))
    ));
}

#[test]
fn typing_a_sigil_makes_the_selected_item_the_target() {
    let (mut b, mut f) = browser();
    type_text(&mut b, &mut f, "@");
    type_text(&mut b, &mut f, "x");
    let mut f2 = Fake { asked: vec![] };
    b.input = ">".into();
    b.refresh(&mut f2, false);
    assert!(matches!(b.target, Some(Item::Session(_))));
}

#[test]
fn pruning_a_series_needs_its_name_typed() {
    let (mut b, mut f) = browser();
    b.modal = Some(Modal::Confirm {
        text: String::new(),
        action: Action::PruneSeries {
            slug: "idd".into(),
            drop: false,
        },
        need: Some("idd".into()),
        typed: String::new(),
    });
    for c in "id".chars() {
        press(&mut b, &mut f, KeyCode::Char(c));
    }
    assert!(
        matches!(press(&mut b, &mut f, KeyCode::Enter), Act::None),
        "not yet"
    );
    press(&mut b, &mut f, KeyCode::Char('d'));
    assert!(matches!(
        press(&mut b, &mut f, KeyCode::Enter),
        Act::Do(Action::PruneSeries { drop: false, .. })
    ));
}

/// Draws on a fake screen and reads it back as text.
fn screen(b: &Browser) -> String {
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;
    let mut terminal = Terminal::new(TestBackend::new(130, 30)).unwrap();
    terminal.draw(|f| b.draw(f)).unwrap();
    let buf = terminal.backend().buffer().clone();
    (0..buf.area.height)
        .map(|y| {
            (0..buf.area.width)
                .map(|x| buf[(x, y)].symbol())
                .collect::<String>()
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn the_screens_draw() {
    let (mut b, mut f) = browser();
    b.totals = f.totals();
    b.update_preview(&mut f);
    let home = screen(&b);
    assert!(
        home.contains("everything")
            && home.contains("@")
            && home.contains("filters that work here")
    );
    type_text(&mut b, &mut f, "kind:chat hello se");
    b.update_preview(&mut f);
    let typing = screen(&b);
    assert!(typing.contains("chat") && typing.contains("complete") && typing.contains("series:"));
    let (mut b2, mut f2) = browser();
    type_text(&mut b2, &mut f2, "@");
    b2.update_preview(&mut f2);
    assert!(screen(&b2).contains("posted"));
    if std::env::var_os("BROWSE_DUMP").is_some() {
        println!("{home}\n{typing}\n{}", screen(&b2));
    }
}
