//! How the apps look.

use super::*;

pub(super) fn rows() -> Vec<Setting> {
    use Kind::*;
    use When::*;
    vec![
        row(
            3,
            "",
            "tui.wrap_lines",
            "Wrap long lines",
            "Wrap long lines instead of cutting them.",
            Bool,
            Now,
            |c| Value::Bool(c.tui.wrap_lines),
        ),
        row(
            3,
            "",
            "tui.animations",
            "Animations",
            "Pulsing dots, spinners, gliding panes.",
            Bool,
            Now,
            |c| Value::Bool(c.tui.animations),
        ),
        row(
            3,
            "",
            "tui.name_colors",
            "Name colors",
            "A color per chat author.",
            Bool,
            Now,
            |c| Value::Bool(c.tui.name_colors),
        ),
        row(
            3,
            "",
            "tui.home_layout",
            "Home layout",
            "columns: a grid with scene tabs. tabs: Checks, Mixer, Sources.",
            Choice(&["columns", "tabs"]),
            Now,
            |c| text(c.tui.home_layout.name()),
        ),
        Setting {
            section: 3,
            group: "App",
            key: "app.updates",
            label: "Newer versions",
            help: "The desktop app looks on GitHub once a day and brings a newer version down. It goes in when you say so.",
            kind: Kind::Bool,
            when: When::Now,
            get: |c| Value::Bool(c.app.updates),
        },
        Setting {
            section: 3,
            group: "App",
            key: "app.timecode",
            label: "Times with frames",
            help: "The editor shows 00:01:02:12 in place of 1:02.",
            kind: Kind::Bool,
            when: When::Now,
            get: |c| Value::Bool(c.app.timecode),
        },
    ]
}
