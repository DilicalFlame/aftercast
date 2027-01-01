//! The terminal app is a program of its own, `aftercast-tui`: this command line with
//! `ac-tui` in it, installed or left out as its owner likes. What needs it is handed over to
//! it, or to the desktop app when it is not here.

use std::io::{self, IsTerminal};
use std::path::PathBuf;
use std::process::Command as Program;
use std::sync::{Arc, OnceLock, mpsc};

use ac_core::command::Command as Ask;
use ac_core::time::Clock;
use ac_core::{Home, exit};
use tokio::sync::mpsc::UnboundedSender;
use tokio::sync::watch;

use crate::browse::Backend;
use crate::cli::{Cli, Command, TemplateAction};
use crate::error::{AppError, Result};
use crate::links;
use crate::view::{External, Then, View};

type Run = fn(
    Arc<Clock>,
    watch::Receiver<Arc<View>>,
    UnboundedSender<Ask>,
    mpsc::Receiver<External>,
) -> io::Result<Then>;
type Pick = fn(&str, &[(String, String)]) -> io::Result<Option<usize>>;

/// What the terminal app draws.
pub struct Screen {
    /// A live session, until the user quits it. Blocking.
    pub run: Run,
    /// A list to choose from: the prompt, and (name, detail) of each.
    pub pick: Pick,
    /// A title and a long text to read.
    pub page: fn(&str, &str) -> io::Result<()>,
    /// The library browser, with its first prompt.
    pub browse: fn(&mut dyn Backend, &str) -> io::Result<()>,
}

static SCREEN: OnceLock<Screen> = OnceLock::new();

pub(crate) fn set(screen: Screen) {
    let _ = SCREEN.set(screen);
}

/// The terminal app, when this program has it.
pub(crate) fn here() -> Option<&'static Screen> {
    SCREEN.get()
}

pub(crate) fn need() -> Result<&'static Screen> {
    here().ok_or_else(|| {
        AppError::Usage(
            "this needs the terminal app, which is not installed: open the Aftercast installer \
             again and tick it, or use the desktop app (`aftercast open live`)"
                .into(),
        )
    })
}

#[derive(Debug, PartialEq)]
enum Wants {
    Nothing,
    /// The terminal app, or else this place of the desktop app.
    Place(String),
    /// The terminal app and nothing else: the desktop app cannot be told all of it.
    Terminal,
    /// The terminal app if it is here; it goes without.
    Nicer,
}

fn wants(cli: &Cli, terminal: bool) -> Wants {
    let told = cli.link.is_some()
        || cli.series.is_some()
        || cli.mock.is_some()
        || cli.config.is_some()
        || cli.allow_ended;
    let place = match &cli.command {
        None => "home".to_owned(),
        Some(Command::Rehearse) => "rehearse".into(),
        Some(Command::Record) => "record".into(),
        // Says itself that it needs a terminal.
        Some(Command::Browse { .. }) if !terminal => return Wants::Nothing,
        Some(Command::Browse { query }) => {
            let mut q = reqwest::Url::parse("aftercast://sessions").expect("a link");
            q.query_pairs_mut().append_pair("q", &query.join(" "));
            format!("sessions?{}", q.query().unwrap_or_default())
        }
        Some(Command::Template {
            action: TemplateAction::Preview { no_pager, .. },
        }) if terminal && !no_pager => return Wants::Nicer,
        _ => return Wants::Nothing,
    };
    if cli.no_tui || cli.serve {
        Wants::Nothing
    } else if told {
        Wants::Terminal
    } else {
        Wants::Place(place)
    }
}

/// The terminal app beside this program.
fn beside() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let tui = exe.with_file_name(format!("aftercast-tui{}", std::env::consts::EXE_SUFFIX));
    tui.is_file().then_some(tui)
}

/// Lets the terminal app run this command line, or opens the desktop app, when this program
/// cannot do it itself. The exit code when that is done.
pub(crate) fn hand_over(home: &Home, cli: &Cli) -> Result<Option<u8>> {
    if here().is_some() {
        return Ok(None);
    }
    let wants = wants(cli, io::stdout().is_terminal());
    if wants == Wants::Nothing {
        return Ok(None);
    }
    if let Some(tui) = beside() {
        let status = Program::new(tui)
            .args(std::env::args_os().skip(1))
            .status()?;
        return Ok(Some(status.code().map_or(exit::GENERIC, |c| c as u8)));
    }
    match wants {
        Wants::Place(place) => {
            println!("{}", links::open(home, &place).map_err(AppError::Usage)?);
            Ok(Some(exit::OK))
        }
        Wants::Terminal => need().map(|_| None),
        Wants::Nicer | Wants::Nothing => Ok(None),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::Parser;

    #[test]
    fn only_what_is_drawn_in_the_terminal_is_handed_over() {
        // Clap needs more room than a test's thread has in a debug build.
        let asked = |line: &'static str, terminal| {
            std::thread::Builder::new()
                .stack_size(16 << 20)
                .spawn(move || wants(&Cli::parse_from(line.split(' ')), terminal))
                .unwrap()
                .join()
                .unwrap()
        };
        let place = |p: &str| Wants::Place(p.into());
        for (line, want) in [
            ("aftercast", place("home")),
            ("aftercast record", place("record")),
            ("aftercast rehearse", place("rehearse")),
            ("aftercast browse a & b", place("sessions?q=a+%26+b")),
            ("aftercast abcdefghijk", Wants::Terminal),
            ("aftercast --series idd record", Wants::Terminal),
            ("aftercast --no-tui rehearse", Wants::Nothing),
            ("aftercast --serve record", Wants::Nothing),
            ("aftercast doctor", Wants::Nothing),
            ("aftercast template preview", Wants::Nicer),
            ("aftercast template preview --no-pager", Wants::Nothing),
        ] {
            assert_eq!(asked(line, true), want, "{line}");
            if let Wants::Place(p) = want {
                assert!(links::place(&p).is_some(), "{p}");
            }
        }
        assert_eq!(asked("aftercast browse x", false), Wants::Nothing);
        assert_eq!(asked("aftercast template preview", false), Wants::Nothing);
    }
}
