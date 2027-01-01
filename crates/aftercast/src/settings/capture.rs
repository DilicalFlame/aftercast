//! Capture: keys, hotkeys, what is private.

use super::*;

pub(super) fn rows() -> Vec<Setting> {
    use Kind::*;
    use When::*;
    let mut rows = vec![
        row(
            1,
            "",
            "capture.keys",
            "Record key presses",
            "Record typed keys (never in privacy or password boxes).",
            Bool,
            Restart,
            |c| Value::Bool(c.capture.keys),
        ),
        row(
            1,
            "",
            "capture.shell",
            "Record shell commands",
            "Record shell commands (aftercast shell-hook).",
            Bool,
            Restart,
            |c| Value::Bool(c.capture.shell),
        ),
    ];
    rows.extend(frame!(1, "Keys", keys));
    rows.extend([
        Setting {
            section: 1,
            group: "Privacy",
            key: "capture.keys_deny_apps",
            label: "Never record in",
            help: "Apps where nothing is recorded or shown, by their program's name.",
            kind: Kind::List,
            when: When::Restart,
            get: |c| Value::List(c.capture.keys_deny_apps.clone()),
        },
        Setting {
            section: 1,
            group: "Privacy",
            key: "capture.keys_deny_title_patterns",
            label: "Never record in windows named",
            help: "Patterns (regular expressions): nothing is recorded in a window whose title has one.",
            kind: Kind::List,
            when: When::Restart,
            get: |c| Value::List(
                (c.capture.keys_deny_title_patterns.iter())
                    .map(|p| p.to_string())
                    .collect(),
            ),
        },
        Setting {
            section: 1,
            group: "Privacy",
            key: "capture.keys_trusted_apps",
            label: "Editors and terminals",
            help: "Typed text is kept here without asking Windows about password boxes.",
            kind: Kind::List,
            when: When::Restart,
            get: |c| Value::List(c.capture.keys_trusted_apps.clone()),
        },
        Setting {
            section: 1,
            group: "Hotkeys",
            key: "hotkeys.mark",
            label: "Mark hotkey",
            help: "Marks the moment from any app.",
            kind: Kind::Text,
            when: When::Restart,
            get: |c| text(&c.hotkeys.mark),
        },
        Setting {
            section: 1,
            group: "Hotkeys",
            key: "hotkeys.checkpoint",
            label: "Chapter hotkey",
            help: "Starts a chapter from any app.",
            kind: Kind::Text,
            when: When::Restart,
            get: |c| text(&c.hotkeys.checkpoint),
        },
        Setting {
            section: 1,
            group: "Hotkeys",
            key: "hotkeys.privacy",
            label: "Privacy hotkey",
            help: "Hides the screen from any app.",
            kind: Kind::Text,
            when: When::Restart,
            get: |c| text(&c.hotkeys.privacy),
        },
        Setting {
            section: 1,
            group: "Hotkeys",
            key: "hotkeys.brb",
            label: "Break hotkey",
            help: "Starts and ends a break from any app.",
            kind: Kind::Text,
            when: When::Restart,
            get: |c| text(&c.hotkeys.brb),
        },
]);
    rows
}
