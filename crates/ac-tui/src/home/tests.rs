use super::*;

#[test]
fn meters_fill_and_color_by_level() {
    let text = |spans: Vec<Span>| {
        spans
            .iter()
            .map(|s| s.content.to_string())
            .collect::<String>()
    };
    assert_eq!(text(meter(Some(-60.0), false, 6)), "▕░░░░░░▏");
    assert_eq!(text(meter(Some(0.0), false, 6)), "▕██████▏");
    assert_eq!(text(meter(Some(-30.0), false, 6)), "▕███░░░▏");
    let loud = meter(Some(0.0), false, 20);
    assert_eq!(loud[20].style.fg, Some(ACCENT));
    assert_eq!(loud[18].style.fg, Some(WARN));
    assert_eq!(loud[1].style.fg, Some(OK));
    assert_eq!(meter(Some(0.0), true, 6)[6].style.fg, Some(FAINT));
}

#[test]
fn checks_aftercast_can_fix_have_keys() {
    let check = |label: &str, state| Check {
        label: label.into(),
        state,
        detail: String::new(),
        fix: "do it".into(),
    };
    assert_eq!(
        fix_key(&check("OBS recording", CheckState::Fail)),
        Some('R')
    );
    assert_eq!(fix_key(&check("OBS recording", CheckState::Ok)), None);
    assert_eq!(fix_key(&check("Mic live", CheckState::Fail)), Some('M'));
    assert_eq!(fix_key(&check("Config valid", CheckState::Fail)), None);
}

#[test]
fn scrolls_just_enough_to_show_the_focused_line() {
    let lines: Vec<Line> = (0..10).map(|i| Line::raw(format!("line {i}"))).collect();
    assert_eq!(scroll_to(&lines, None, 20, 4), 0);
    assert_eq!(scroll_to(&lines, Some(2), 20, 4), 0);
    assert_eq!(scroll_to(&lines, Some(9), 20, 4), 6);
    let mut wide = lines.clone();
    wide[0] = Line::raw("x".repeat(30));
    assert_eq!(scroll_to(&wide, Some(3), 20, 4), 1);
}

#[test]
fn scene_names_are_cut_to_their_shortest_unique_start() {
    let scenes: Vec<String> = [
        "Code",
        "BRB",
        "BRB_Video",
        "Starting Soon",
        "Stream Ending",
        "Ok",
    ]
    .map(String::from)
    .to_vec();
    assert_eq!(
        short_names(&scenes),
        ["Cod", "BRB", "BRB_", "Sta", "Str", "Ok"]
    );
}
