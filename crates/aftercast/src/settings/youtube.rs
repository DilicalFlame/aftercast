//! YouTube: the title, the description, the quota.

use super::*;

pub(super) fn rows() -> Vec<Setting> {
    use Kind::*;
    use When::*;
    vec![
        row(
            8,
            "Description",
            "youtube.push_on_start",
            "Push description at start",
            "Push the description at start (50 units).",
            Bool,
            NextSession,
            |c| Value::Bool(c.youtube.push_on_start),
        ),
        row(
            8,
            "Description",
            "youtube.push_on_end",
            "Push description at end",
            "Push the final description at the end (50 units).",
            Bool,
            Now,
            |c| Value::Bool(c.youtube.push_on_end),
        ),
        row(
            8,
            "Chat",
            "youtube.chat_idle_max_s",
            "Chat poll when idle (s)",
            "Longest wait between chat polls when chat is quiet.",
            Int {
                min: 5,
                max: 300,
                step: 5,
            },
            Restart,
            |c| Value::Int(c.youtube.chat_idle_max_s as i64),
        ),
        row(
            8,
            "Chat",
            "stream.default_latency_s",
            "Default latency (s)",
            "Stream delay until :latency measures it.",
            Float {
                min: 0.0,
                max: 600.0,
                step: 0.5,
            },
            Now,
            |c| Value::Float(c.stream.default_latency_s),
        ),
        row(
            8,
            "Quota",
            "youtube.daily_quota_reserve",
            "Quota reserve",
            "Quota kept for manual actions.",
            Int {
                min: 0,
                max: 10_000,
                step: 100,
            },
            Restart,
            |c| Value::Int(c.youtube.daily_quota_reserve.into()),
        ),
        Setting {
            section: 8,
            group: "Title",
            key: "channel.title_mode",
            label: "Title on YouTube",
            help: "keep: the title you gave it there. format: made from the title format.",
            kind: Kind::Choice(&["keep", "format"]),
            when: When::NextSession,
            get: |c| {
                text(match c.channel.title_mode {
                    TitleMode::Keep => "keep",
                    TitleMode::Format => "format",
                })
            },
        },
        Setting {
            section: 8,
            group: "Title",
            key: "channel.title_format",
            label: "Title format",
            help: "A template for the title, used when the title is made from it.",
            kind: Kind::Text,
            when: When::NextSession,
            get: |c| text(&c.channel.title_format),
        },
        Setting {
            section: 8,
            group: "Description",
            key: "youtube.live_autosync",
            label: "Push description while live",
            help: "Push the description each time it changes while live (50 units each).",
            kind: Kind::Bool,
            when: When::NextSession,
            get: |c| Value::Bool(c.youtube.live_autosync),
        },
        Setting {
            section: 8,
            group: "Description",
            key: "readme.max_chars",
            label: "Description length",
            help: "The longest a description may be; YouTube takes 5000.",
            kind: Kind::Int {
                min: 100,
                max: 5000,
                step: 100,
            },
            when: When::Now,
            get: |c| Value::Int(c.readme.max_chars as i64),
        },
    ]
}
