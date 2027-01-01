//! The chat bot, questions and moderation.

use super::*;

pub(super) fn rows() -> Vec<Setting> {
    use Kind::*;
    use When::*;
    let mut rows = vec![
        row(
            2,
            "",
            "bot.enabled",
            "Chat bot",
            "Answer !commands in chat.",
            Bool,
            Restart,
            |c| Value::Bool(c.bot.enabled),
        ),
        row(
            2,
            "",
            "bot.prefix",
            "Command prefix",
            "What chat commands start with.",
            Text,
            Restart,
            |c| text(&c.bot.prefix),
        ),
        row(
            2,
            "",
            "bot.default_reply",
            "Replies go to",
            "Where replies go; chat costs 20 units each.",
            Choice(&["overlay", "chat", "both"]),
            Restart,
            |c| {
                text(match c.bot.default_reply {
                    ReplyMode::Overlay => "overlay",
                    ReplyMode::Chat => "chat",
                    ReplyMode::Both => "both",
                })
            },
        ),
        row(
            2,
            "",
            "bot.global_cooldown_s",
            "Global cooldown (s)",
            "Least time between two replies.",
            Int {
                min: 0,
                max: 600,
                step: 1,
            },
            Restart,
            |c| Value::Int(c.bot.global_cooldown_s as i64),
        ),
        row(
            2,
            "",
            "bot.user_cooldown_s",
            "Per-viewer cooldown (s)",
            "Least time between one viewer's commands.",
            Int {
                min: 0,
                max: 3600,
                step: 5,
            },
            Restart,
            |c| Value::Int(c.bot.user_cooldown_s as i64),
        ),
        row(
            2,
            "",
            "bot.max_chat_replies_per_hour",
            "Chat replies per hour",
            "Chat replies per hour; more go to the overlay.",
            Int {
                min: 0,
                max: 1000,
                step: 5,
            },
            Restart,
            |c| Value::Int(c.bot.max_chat_replies_per_hour.into()),
        ),
        row(
            2,
            "Notifications",
            "notify.supporters",
            "Notify for supporters",
            "A Super Chat, Super Sticker or membership pops up a desktop notification.",
            Bool,
            Now,
            |c| Value::Bool(c.notify.supporters),
        ),
        row(
            2,
            "Notifications",
            "notify.sound",
            "Notification sound",
            "Play Windows' notification sound with it.",
            Bool,
            Now,
            |c| Value::Bool(c.notify.sound),
        ),
    ];
    rows.extend(frame!(2, "Question", question));
    rows.extend(frame!(2, "Toast", toast));
    rows.extend([
        dock!(2, "Toast", toast),
        Setting {
            section: 2,
            group: "Moderation",
            key: "bot.moderation.delete_links_from_non_mods",
            label: "Delete links",
            help: "Delete messages with links from viewers who are not moderators.",
            kind: Kind::Bool,
            when: When::Restart,
            get: |c| Value::Bool(c.bot.moderation.delete_links_from_non_mods),
        },
        Setting {
            section: 2,
            group: "Moderation",
            key: "bot.moderation.banned_words",
            label: "Banned words",
            help: "Messages with one of these are deleted.",
            kind: Kind::List,
            when: When::Restart,
            get: |c| Value::List(c.bot.moderation.banned_words.clone()),
        },
    ]);
    rows
}
