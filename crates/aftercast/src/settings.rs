//! The settings worth changing from a page, in `aftercast.toml`: what each is called, holds and
//! may be. The desktop app and the terminal app show the same list.

mod bot;
mod captions;
mod capture;
mod display;
mod obs;
mod post;
mod recording;
mod stream;
mod youtube;

use ac_core::config::{
    Captions, Config, Encoder, KeysOverlay, OcrEngine, ReplyMode, TitleMode, Transcriber, Value,
};

/// What a setting holds and how it is changed.
#[derive(Debug, Clone, Copy)]
pub enum Kind {
    Bool,
    Int {
        min: i64,
        max: i64,
        step: i64,
    },
    Float {
        min: f64,
        max: f64,
        step: f64,
    },
    Text,
    /// Names separated by commas, saved as a list.
    List,
    Choice(&'static [&'static str]),
}

/// When a change takes effect.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum When {
    Now,
    Restart,
    NextSession,
    NextPost,
}

impl When {
    /// One or two words, for the tags under a setting.
    pub fn short(self) -> &'static str {
        match self {
            When::Now => "now",
            When::Restart => "after restart",
            When::NextSession => "next session",
            When::NextPost => "next post",
        }
    }

    pub fn text(self) -> &'static str {
        match self {
            When::Now => "applies now",
            When::Restart => "applies after restarting aftercast",
            When::NextSession => "applies from the next session",
            When::NextPost => "applies to the next post-processing or render",
        }
    }
}

#[derive(Clone)]
pub struct Setting {
    pub section: usize,
    /// Sub-heading within the section ("" for none).
    pub group: &'static str,
    /// Dotted key in `aftercast.toml`.
    pub key: &'static str,
    pub label: &'static str,
    pub help: &'static str,
    pub kind: Kind,
    pub when: When,
    pub get: fn(&Config) -> Value,
}

pub const SECTIONS: [&str; 10] = [
    "Captions",
    "Capture",
    "Chat bot",
    "Display",
    "OBS",
    "OBS live",
    "Post",
    "Stream",
    "YouTube",
    "Recording",
];

/// The section listing what OBS has right now: audio inputs and every scene's sources.
pub const OBS_LIVE: usize = 5;

fn text(s: &str) -> Value {
    Value::Text(s.to_owned())
}
/// Every setting on the page, by section and in display order.
pub fn all() -> Vec<Setting> {
    [
        captions::rows(),
        capture::rows(),
        bot::rows(),
        display::rows(),
        obs::rows(),
        post::rows(),
        stream::rows(),
        youtube::rows(),
        recording::rows(),
    ]
    .concat()
}

/// One setting, written short.
#[allow(clippy::too_many_arguments)]
fn row(
    section: usize,
    group: &'static str,
    key: &'static str,
    label: &'static str,
    help: &'static str,
    kind: Kind,
    when: When,
    get: fn(&Config) -> Value,
) -> Setting {
    Setting {
        section,
        group,
        key,
        label,
        help,
        kind,
        when,
        get,
    }
}

/// One overlay's frame (`[overlay.<name>]`) in a group "<Title> overlay". The
/// app's overlay editor changes the same values with the mouse.
macro_rules! frame {
    ($section:expr, $title:literal, $name:ident) => {{
        let int = |field, label, help, min, max, step, get| Setting {
            section: $section,
            group: concat!($title, " overlay"),
            key: field,
            label,
            help,
            kind: Kind::Int { min, max, step },
            when: When::Now,
            get,
        };
        [
            int(
                concat!("overlay.", stringify!($name), ".x"),
                concat!($title, " x"),
                "Left edge of the frame on the 1920x1080 canvas. Drag it in the app: aftercast overlay edit.",
                -1920,
                3840,
                10,
                |c| Value::Int(c.overlay.$name.x.into()),
            ),
            int(
                concat!("overlay.", stringify!($name), ".y"),
                concat!($title, " y"),
                "Top edge of the frame on the canvas.",
                -1080,
                2160,
                10,
                |c| Value::Int(c.overlay.$name.y.into()),
            ),
            int(
                concat!("overlay.", stringify!($name), ".width"),
                concat!($title, " width"),
                "Width the content lays out in, before Size scales it.",
                20,
                3840,
                20,
                |c| Value::Int(c.overlay.$name.width.into()),
            ),
            int(
                concat!("overlay.", stringify!($name), ".height"),
                concat!($title, " height"),
                "Height the content lays out in, before Size scales it.",
                20,
                2160,
                20,
                |c| Value::Int(c.overlay.$name.height.into()),
            ),
            int(
                concat!("overlay.", stringify!($name), ".size"),
                concat!($title, " size %"),
                "Scales the frame and everything in it; 100 is the built-in size.",
                10,
                400,
                5,
                |c| Value::Int(c.overlay.$name.size.into()),
            ),
            int(
                concat!("overlay.", stringify!($name), ".rotate"),
                concat!($title, " rotation"),
                "Degrees clockwise around the frame's center.",
                -180,
                180,
                5,
                |c| Value::Int(c.overlay.$name.rotate.into()),
            ),
            Setting {
                section: $section,
                group: concat!($title, " overlay"),
                key: concat!("overlay.", stringify!($name), ".align"),
                label: concat!($title, " align"),
                help: "Line the content up on the left, center or right of the frame.",
                kind: Kind::Choice(&["left", "center", "right"]),
                when: When::Now,
                get: |c| Value::Text(c.overlay.$name.align.name().into()),
            },
            Setting {
                section: $section,
                group: concat!($title, " overlay"),
                key: concat!("overlay.", stringify!($name), ".bg"),
                label: concat!($title, " background"),
                help: "Card color, #RRGGBB; empty uses the overlay background in OBS.",
                kind: Kind::Text,
                when: When::Now,
                get: |c| Value::Text(c.overlay.$name.bg.clone()),
            },
            int(
                concat!("overlay.", stringify!($name), ".opacity"),
                concat!($title, " background opacity %"),
                "0 is see-through, 100 solid.",
                0,
                100,
                5,
                |c| Value::Int(c.overlay.$name.opacity.into()),
            ),
            Setting {
                section: $section,
                group: concat!($title, " overlay"),
                key: concat!("overlay.", stringify!($name), ".skin"),
                label: concat!($title, " skin"),
                help: "This overlay's own skin; empty wears the skin pack.",
                kind: Kind::Text,
                when: When::Now,
                get: |c| Value::Text(c.overlay.$name.skin.clone()),
            },
            Setting {
                section: $section,
                group: concat!($title, " overlay"),
                key: concat!("overlay.", stringify!($name), ".hide_when"),
                label: concat!($title, " hidden while"),
                help: "Overlays that hide this one while they are on screen, comma separated (e.g. question, brb).",
                kind: Kind::List,
                when: When::Now,
                get: |c| Value::List(c.overlay.$name.hide_when.clone()),
            },
        ]
    }};
}
use frame;

/// Whether an overlay shows in the status bar instead of its own frame.
macro_rules! dock {
    ($section:expr, $title:literal, $name:ident) => {
        Setting {
            section: $section,
            group: concat!($title, " overlay"),
            key: concat!("overlay.", stringify!($name), ".dock"),
            label: concat!($title, " in the status bar"),
            help: "Show it as a segment of the status bar instead of in its own frame.",
            kind: Kind::Bool,
            when: When::Now,
            get: |c| Value::Bool(c.overlay.$name.dock),
        }
    };
}
use dock;

pub fn show(v: &Value) -> String {
    match v {
        Value::Bool(true) => "on".into(),
        Value::Bool(false) => "off".into(),
        Value::Int(i) => i.to_string(),
        Value::Float(f) => format!("{f}"),
        Value::Text(t) if t.is_empty() => "(empty)".into(),
        Value::Text(t) => t.clone(),
        Value::List(l) => l.join(", "),
    }
}
