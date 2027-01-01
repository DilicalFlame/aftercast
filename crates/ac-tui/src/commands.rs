//! The command line: what a typed line asks for.

use super::*;

/// A parsed `:` command.
#[derive(Debug, PartialEq)]
pub(super) enum Palette {
    Settings,
    /// `:stream stop`: confirmed first.
    StopStream,
    /// `:end`: asks for the end screen's seconds, or confirms when it is off.
    End,
    Set {
        key: String,
        value: Option<String>,
    },
    Reset {
        key: String,
    },
    Command(Command),
    Help,
    Preflight,
}

/// The longest end screen `:end` shows (the setting's range).
pub(crate) const END_SCREEN_MAX_S: u32 = 600;

/// Seconds of end screen typed at `:end`.
pub(super) fn end_seconds(text: &str) -> Result<u32, String> {
    match text.trim().parse::<u32>() {
        Ok(s) if s <= END_SCREEN_MAX_S => Ok(s),
        _ => Err(format!(":end <seconds 0 to {END_SCREEN_MAX_S}|now|cancel>")),
    }
}

/// Parses a palette line (specs/02, "Command palette"); `now` is when Enter was pressed.
pub(super) fn palette(line: &str, now: Timestamp) -> Result<Palette, String> {
    let (name, args) = line.trim().split_once(' ').unwrap_or((line.trim(), ""));
    let args = args.trim().to_owned();
    let need = |what: &str| {
        if args.is_empty() {
            Err(format!(":{name} needs {what}"))
        } else {
            Ok(args.clone())
        }
    };
    let cmd = match name {
        "checkpoint" | "cp" => Command::Checkpoint {
            title: need("a title")?,
            pressed_at: now,
            by: By::Palette,
        },
        "mark" => Command::Mark {
            label: Some(args.clone()).filter(|a| !a.is_empty()),
            pressed_at: now,
            by: By::Palette,
        },
        "note" => Command::Note {
            text: need("text")?,
            pressed_at: now,
        },
        "quest" => Command::Quest {
            title: need("a title")?,
        },
        "series" => Command::Series { name: args.clone() },
        "find" => Command::Find {
            query: need("words to look for")?,
        },
        "sync" => Command::Sync,
        "finalize" => Command::Finalize,
        "reload" => Command::Reload,
        "quit" | "q" => Command::Quit,
        "help" | "?" => return Ok(Palette::Help),
        "preflight" | "home" => return Ok(Palette::Preflight),
        "record" | "rec" => Command::Record {
            action: match args.as_str() {
                "start" | "" => ac_core::command::OutputAction::Start,
                "stop" => ac_core::command::OutputAction::Stop,
                "pause" => ac_core::command::OutputAction::Pause,
                "resume" => ac_core::command::OutputAction::Resume,
                _ => return Err(":record start|stop|pause|resume".into()),
            },
        },
        "end" => match args.as_str() {
            "" => return Ok(Palette::End),
            "cancel" => Command::CancelEnd,
            "now" => Command::End { screen_s: 0 },
            n => Command::End {
                screen_s: end_seconds(n)?,
            },
        },
        "stream" => match args.as_str() {
            "start" => Command::Stream { on: true },
            "stop" => return Ok(Palette::StopStream),
            _ => return Err(":stream start|stop".into()),
        },
        "settings" => return Ok(Palette::Settings),
        "set" if args.is_empty() => return Ok(Palette::Settings),
        "set" => {
            let (key, value) = args.split_once(' ').unwrap_or((args.as_str(), ""));
            let value = Some(value.trim().to_owned()).filter(|v| !v.is_empty());
            return Ok(Palette::Set {
                key: key.to_owned(),
                value,
            });
        }
        "reset" => {
            return Ok(Palette::Reset {
                key: need("a setting")?,
            });
        }
        "mute" => {
            let (input, on) = palette::trailing_switch(&need("an audio input")?);
            Command::Mute { input, on }
        }
        "unmute" => Command::Mute {
            input: need("an audio input")?,
            on: Some(false),
        },
        "volume" | "vol" => {
            let usage = || ":volume <input> <dB>, e.g. :volume Mic/Aux -6".to_owned();
            let (input, db) = need("an audio input and dB")?
                .rsplit_once(' ')
                .map(|(i, d)| (i.trim().to_owned(), d.to_lowercase()))
                .ok_or_else(usage)?;
            let db = db.trim_end_matches("db").parse().map_err(|_| usage())?;
            Command::Volume { input, db }
        }
        "hide" | "show" => Command::Source {
            source: need("a source")?,
            scene: None,
            visible: Some(name == "show"),
        },
        "break" | "b" | "brb" => Command::Brb {
            on: Some(true),
            by: By::Palette,
        },
        "back" => Command::Brb {
            on: Some(false),
            by: By::Palette,
        },
        "privacy" => Command::Privacy {
            on: match args.as_str() {
                "on" => Some(true),
                "off" => Some(false),
                "" => None,
                _ => return Err(":privacy takes on or off".into()),
            },
            by: By::Palette,
        },
        "scene" => Command::Scene {
            name: need("a scene name")?,
        },
        "say" => Command::Say {
            text: need("text")?,
        },
        "overlay" => {
            let (overlay, state) = args.split_once(' ').unwrap_or((args.as_str(), ""));
            let on = match state.trim() {
                "on" => true,
                "off" => false,
                _ => return Err(":overlay <name> on|off".into()),
            };
            Command::Overlay {
                name: overlay.to_owned(),
                on,
            }
        }
        "latency" => Command::Latency,
        "lat" => Command::LatencySample {
            counter: need("the number shown on stream")?
                .parse()
                .map_err(|_| ":lat takes the number shown on stream".to_owned())?,
            at: now,
        },
        "" => return Err(String::new()),
        other => return Err(format!("unknown command :{other} (try :help)")),
    };
    Ok(Palette::Command(cmd))
}
