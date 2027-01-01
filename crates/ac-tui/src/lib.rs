//! Terminal UI for live sessions (specs/02-cli-and-tui.md).
//!
//! The UI only reads [`View`] snapshots and sends [`Command`]s; the controller owns state.
//! Times are captured when a key is pressed, before any prompt opens.

mod browse;
mod ended;
mod home;
mod pager;
mod palette;

mod pick;
mod settings;
mod starting;
mod theme;

/// The terminal app, for `aftercast::cli_main`.
pub const SCREEN: Screen = Screen {
    run,
    pick: pick::pick,
    page: pager::run,
    browse: browse::browse,
};

use std::collections::VecDeque;
use std::io;
use std::sync::Arc;
use std::time::{Duration, Instant};

use ac_core::chat::{ChatKind, ChatMessage};
use ac_core::command::{Command, QuestionAction};
use ac_core::event::{By, Event, EventKind, OutputState, ServiceStatus, StreamStatus};
use ac_core::session_state::SessionState;
use ac_core::time::{Clock, Timestamp, chapter_ts, hms, vod_t};
use ac_template::Description;
use aftercast::Screen;
use aftercast::view::{Check, CheckState, External, KeysStatus, Then, View};
use chrono::Local;
use ratatui::DefaultTerminal;
use ratatui::Frame;
use ratatui::crossterm::event::{self, KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use ratatui::layout::{Alignment, Constraint, Flex, Layout, Rect};
use ratatui::style::{Color, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{
    Block, BorderType, Clear, List, ListItem, ListState, Padding, Paragraph, Wrap,
};
use tokio::sync::{mpsc, watch};

mod commands;
mod feed;
mod keys;
mod modals;
mod panes;

use commands::*;
use feed::*;

use theme::{
    ACCENT, ACCENT_DIM, FAINT, INFO, MUTED, OK, RAISED, SELECTED, TEXT, UserColors, WARN, hint,
    mix, pulse, spinner,
};

/// YouTube's description limit, for the README budget gauge.
const DESCRIPTION_LIMIT: usize = 5000;
/// How long a status-bar flash (hotkey press) lasts.
const FLASH: Duration = Duration::from_millis(700);
/// New chat lines carry a marker this long.
const FRESH_S: f64 = 4.0;
/// Opens the README on `r`, run with `--clean` (no user config).
const EDITOR: &str = "nvim";

/// A hotkey checkpoint without a title after this long is saved as "Checkpoint N".
const HOTKEY_TITLE_TIMEOUT_S: f64 = 600.0;

/// Runs the TUI until the user quits or finalizes. Blocking: call from a dedicated thread.
pub fn run(
    clock: Arc<Clock>,
    view: watch::Receiver<Arc<View>>,
    commands: mpsc::UnboundedSender<Command>,
    external: std::sync::mpsc::Receiver<External>,
) -> io::Result<Then> {
    let mut terminal = ratatui::init();
    let mut app = App::new(clock, view, commands);
    app.external = Some(external);
    let result = app.run(&mut terminal);
    ratatui::restore();
    result.map(|()| app.then)
}

/// A recording (`aftercast record`): no broadcast, no chat.
fn local(view: &View) -> bool {
    view.meta.is_recording()
}

/// Seconds into the video for wall time `t`: the recording (pauses left out) for a
/// recording, the VOD for a stream.
fn video_t(view: &View, t: Timestamp) -> Option<f64> {
    let anchors = &view.meta.anchors;
    if local(view) {
        ac_core::time::rec_t(&anchors.recordings, t)
    } else {
        anchors
            .yt_actual_start
            .map(|start| vod_t(t, start, anchors.vod_offset_ms))
    }
}

/// A recording's outline: `outline.md` next to the README, one planned chapter a line
/// (`#` lines are comments, list marks are dropped).
fn outline_path(view: &View) -> std::path::PathBuf {
    view.readme.with_file_name("outline.md")
}

fn outline(view: &View) -> Vec<String> {
    std::fs::read_to_string(outline_path(view))
        .unwrap_or_default()
        .lines()
        .map(|l| {
            l.trim()
                .trim_start_matches(['-', '*', '+'])
                .trim_start_matches(|c: char| c.is_ascii_digit())
                .trim_start_matches(['.', ')'])
                .trim()
        })
        // How long it is planned to take is for the app.
        .map(|l| match l.rsplit_once(" (") {
            Some((title, len)) if len.ends_with(" min)") => title,
            _ => l,
        })
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(str::to_owned)
        .collect()
}

/// A recording's Takes pane: (time in the recording, icon, color, text), oldest first.
fn takes(view: &View) -> Vec<(String, &'static str, Color, String)> {
    let long = view.rec_s >= 3600.0;
    let ts =
        |t: Timestamp| video_t(view, t).map_or_else(|| "--:--".into(), |s| chapter_ts(s, long));
    let s = &view.state;
    let mut all: Vec<(Timestamp, &'static str, Color, String)> = s
        .marks
        .iter()
        .map(|(t, label)| {
            (
                *t,
                "★",
                WARN,
                label.clone().unwrap_or_else(|| "good moment".into()),
            )
        })
        .chain(
            s.notes
                .iter()
                .map(|(t, text)| (*t, "✎", MUTED, text.clone())),
        )
        .chain(s.retakes.iter().map(|(from, to)| {
            let len = to.secs_since(*from);
            (*from, "✂", ACCENT, format!("bad take, {len:.0} s cut"))
        }))
        .collect();
    all.sort_by_key(|a| a.0);
    all.into_iter()
        .map(|(t, icon, color, text)| (ts(t), icon, color, text))
        .collect()
}

/// Below this (dBFS) the mic counts as silent.
const SILENT_DB: f32 = -50.0;

#[derive(Debug, Clone, PartialEq)]
enum Prompt {
    Checkpoint {
        by: By,
    },
    Mark,
    Note,
    Edit {
        cid: String,
    },
    Palette,
    /// `:end` with the end screen on: how many seconds it shows.
    EndScreen,
}

#[derive(Debug, Clone, PartialEq)]
enum Mode {
    Normal,
    /// Text input; `pressed_at` is when the key that opened it was pressed.
    Input {
        prompt: Prompt,
        text: String,
        pressed_at: Timestamp,
    },
    Preview {
        scroll: u16,
    },
    Help,
    Preflight,
    ConfirmQuit,
    /// Home, before a new session starts: choose the series (the row picked).
    SeriesPick(usize),
    ConfirmDelete {
        cid: String,
        title: String,
    },
    /// The stream ended: finalize, keep open, or post-process.
    Ended,
    /// A `!title` from the owner's chat waits for confirmation.
    ConfirmTitle(String),
    /// The settings page (`,`).
    Settings(settings::Page),
    /// `:stream stop` asks first: ending the broadcast cannot be undone.
    ConfirmStreamStop,
    /// `:end` with the end screen off.
    ConfirmEnd,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Pane {
    Chat,
    Questions,
    Chapters,
    Log,
}

impl Pane {
    const ORDER: [Pane; 4] = [Pane::Chat, Pane::Questions, Pane::Chapters, Pane::Log];

    fn step(self, delta: isize) -> Self {
        let i = Self::ORDER.iter().position(|p| *p == self).unwrap_or(0) as isize;
        Self::ORDER[(i + delta).rem_euclid(Self::ORDER.len() as isize) as usize]
    }

    /// The pane's number: pressing it focuses the pane.
    fn number(self) -> usize {
        Self::ORDER.iter().position(|p| *p == self).unwrap_or(0) + 1
    }

    fn from_key(c: char) -> Option<Self> {
        let n = c.to_digit(10)? as usize;
        Self::ORDER.get(n.checked_sub(1)?).copied()
    }
}

/// Inbox filter tabs (`[` / `]`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Filter {
    All,
    Questions,
    Supers,
    Members,
    /// Answered, thanked or dismissed this session, newest first.
    Done,
}

impl Filter {
    const ORDER: [Filter; 5] = [
        Filter::All,
        Filter::Questions,
        Filter::Supers,
        Filter::Members,
        Filter::Done,
    ];

    fn label(self) -> &'static str {
        match self {
            Filter::All => "All",
            Filter::Questions => "Questions",
            Filter::Supers => "Super Chats",
            Filter::Members => "Members",
            Filter::Done => "Done",
        }
    }

    fn keeps(self, q: &ac_core::session_state::Question) -> bool {
        use ac_core::session_state::QuestionState;
        let waiting = matches!(q.state, QuestionState::Open | QuestionState::Shown);
        match (self, q.support.as_ref().map(|s| s.kind)) {
            (Filter::Done, _) => !waiting,
            _ if !waiting => false,
            (Filter::All, _) | (Filter::Questions, None) => true,
            (Filter::Supers, Some(kind)) => kind != ChatKind::Membership,
            (Filter::Members, Some(kind)) => kind == ChatKind::Membership,
            _ => false,
        }
    }

    fn step(self, delta: isize) -> Self {
        let i = Self::ORDER.iter().position(|f| *f == self).unwrap_or(0) as isize;
        Self::ORDER[(i + delta).rem_euclid(Self::ORDER.len() as isize) as usize]
    }
}

/// Left column width, then the top pane's share of the left and of the right column.
type Split = [f64; 3];

/// Lazygit-style layout. The focused pane's column widens and the pane takes what its
/// neighbour does not need: the neighbour shrinks to its content, at most 28 % of the
/// column. In the other column the pane with less content gets just enough rows (at most
/// half) and the busier one the rest. `want` is each pane's content height with borders.
fn target_split(focus: Pane, body: Rect, want: [u16; 4]) -> Split {
    let width = match focus {
        Pane::Chat | Pane::Questions => 0.58,
        Pane::Chapters | Pane::Log => 0.40,
    };
    let h = f64::from(body.height.max(1));
    let need = |p: Pane| f64::from(want[p.number() - 1]) / h;
    let column = |top: Pane, bottom: Pane| {
        if focus == top {
            1.0 - need(bottom).min(0.28)
        } else if focus == bottom {
            need(top).min(0.28)
        } else if need(top) <= need(bottom) {
            need(top).min(0.5)
        } else {
            1.0 - need(bottom).min(0.5)
        }
    };
    [
        width,
        column(Pane::Chat, Pane::Questions),
        column(Pane::Chapters, Pane::Log),
    ]
}

/// Chat, Questions, Chapters and Log areas for `split`; every pane keeps at least one
/// line of content.
fn pane_areas(body: Rect, split: Split) -> [Rect; 4] {
    const MIN_W: u16 = 20;
    const MIN_H: u16 = 3;
    let share = |total: u16, frac: f64, min: u16| {
        let n = (total as f64 * frac).round() as u16;
        n.clamp(min.min(total / 2), total.saturating_sub(min).max(total / 2))
    };
    let w = share(body.width, split[0], MIN_W);
    let [left, right] = Layout::horizontal([Constraint::Length(w), Constraint::Min(0)]).areas(body);
    let column = |area: Rect, frac: f64| -> [Rect; 2] {
        let h = share(area.height, frac, MIN_H);
        Layout::vertical([Constraint::Length(h), Constraint::Min(0)]).areas(area)
    };
    let [chat, questions] = column(left, split[1]);
    let [chapters, log] = column(right, split[2]);
    [chat, questions, chapters, log]
}

struct App {
    clock: Arc<Clock>,
    /// What the end prompt asked for, once the TUI is gone.
    then: Then,
    /// Record was pressed on a recording's Home: the countdown started then.
    countdown: Option<Instant>,
    /// Since when the mic has been silent while recording.
    silent_since: Option<Instant>,
    /// The selected line of a recording's Outline.
    outline: ListState,
    view: watch::Receiver<Arc<View>>,
    commands: mpsc::UnboundedSender<Command>,
    mode: Mode,
    focus: Pane,
    chapters: ListState,
    questions: ListState,
    chat_feed: Feed,
    log_feed: Feed,
    /// The `!title` last answered, so a stale snapshot does not ask again.
    title_answered: Option<String>,
    message: Option<String>,
    end_prompted: bool,
    /// Start or Go Live was pressed at this moment: the dashboard opens by itself once the
    /// session has begun (Home is not where it returns to meanwhile).
    starting_at: Option<std::time::Instant>,
    exit: bool,
    external: Option<std::sync::mpsc::Receiver<External>>,
    /// Hotkey checkpoints waiting for their title prompt.
    pending: VecDeque<Timestamp>,
    /// `r` was pressed: open this README in Neovim before the next frame.
    edit_readme: Option<std::path::PathBuf>,
    /// Animation clock.
    started: Instant,
    /// The status bar flashes until then (hotkeys pressed in another app).
    flash_until: Option<Instant>,
    /// The notice on screen and when it appeared, so it can fade.
    notice: (String, Instant),
    users: UserColors,
    /// `tui.animations` as of the last frame.
    motion: bool,
    /// Go Live was just pressed: the Starting Soon banner is up at once, without waiting for
    /// the session to begin and OBS to switch scenes (until OBS shows it, or a few seconds).
    banner_hold: Option<Instant>,
    /// When the end prompt came up (the on-air time stops there when YouTube has not said).
    ended_at: Option<Timestamp>,
    /// The highlighted palette suggestion, and whether ↑/↓ chose it.
    pick: usize,
    picked: bool,
    /// Audio meters were asked of OBS (a page showing them is open).
    meters: bool,
    /// The palette or settings were opened from Home (and go back there).
    from_home: bool,
    /// Where the focus is on Home (card, item, tab, scene).
    home: home::Focus,
    /// Palette lines run before, oldest first (`<home>/state/history`), read on first use.
    history: Option<Vec<String>>,
    filter: Filter,
    /// Pane proportions as drawn: they glide towards `split_target`.
    split: Split,
    split_target: Split,
    last_frame: Instant,
}

impl App {
    fn new(
        clock: Arc<Clock>,
        view: watch::Receiver<Arc<View>>,
        commands: mpsc::UnboundedSender<Command>,
    ) -> Self {
        Self {
            clock,
            view,
            commands,
            mode: Mode::Preflight,
            focus: Pane::Chat,
            chapters: ListState::default(),
            questions: ListState::default(),
            chat_feed: Feed::default(),
            log_feed: Feed::default(),
            title_answered: None,
            message: None,
            end_prompted: false,
            starting_at: None,
            then: Then::Nothing,
            countdown: None,
            silent_since: None,
            outline: ListState::default(),
            exit: false,
            external: None,
            pending: VecDeque::new(),
            edit_readme: None,
            started: Instant::now(),
            flash_until: None,
            notice: (String::new(), Instant::now()),
            users: UserColors::default(),
            motion: true,
            banner_hold: None,
            ended_at: None,
            pick: 0,
            picked: false,
            meters: false,
            from_home: false,
            home: home::Focus::default(),
            history: None,
            filter: Filter::All,
            split: [0.45, 0.6, 0.5],
            split_target: [0.45, 0.6, 0.5],
            last_frame: Instant::now(),
        }
    }

    /// The Inbox as shown: [`queue`] through the current filter tab.
    fn inbox<'v>(&self, state: &'v SessionState) -> Vec<&'v ac_core::session_state::Question> {
        if self.filter == Filter::Done {
            let mut done: Vec<_> = state
                .questions
                .iter()
                .filter(|q| self.filter.keeps(q))
                .collect();
            done.sort_by_key(|q| std::cmp::Reverse(q.done_at));
            return done;
        }
        queue(state)
            .into_iter()
            .filter(|q| self.filter.keeps(q))
            .collect()
    }

    /// `u`: the selected item back to waiting in Done, else the last one handled.
    fn undo(&mut self, view: &View) {
        let target = match self.filter {
            Filter::Done => self.selected_item(view),
            _ => view
                .state
                .questions
                .iter()
                .filter(|q| q.done_at.is_some())
                .max_by_key(|q| q.done_at),
        };
        let Some(q) = target else {
            self.message = Some("nothing to undo".into());
            return;
        };
        let what = match q.support.as_ref().map(|s| s.kind) {
            None => "question",
            Some(ChatKind::Membership) => "membership",
            Some(_) => "Super Chat",
        };
        self.message = Some(format!("{}'s {what} is back in the Inbox", q.author));
        let qid = q.qid.clone();
        self.send(Command::Question {
            qid,
            action: QuestionAction::Reopen,
        });
    }

    /// A breathing 0..1..0 over `period`; still (1) with animations off.
    fn pulse(&self, period: Duration) -> f64 {
        if self.motion {
            pulse(self.tick(), period)
        } else {
            0.0
        }
    }

    /// A spinner frame; `…` with animations off.
    fn spin(&self) -> &'static str {
        if self.motion {
            spinner(self.tick())
        } else {
            "…"
        }
    }

    /// Time since start, the input of every animation.
    fn tick(&self) -> Duration {
        self.started.elapsed()
    }

    /// Moves the drawn split a step towards the target (eases out in about 150 ms,
    /// whatever the frame rate).
    fn animate_split(&mut self) {
        let dt = self.last_frame.elapsed().as_secs_f64();
        self.last_frame = Instant::now();
        let k = if self.motion {
            (dt * 20.0).min(1.0)
        } else {
            1.0
        };
        for (cur, goal) in self.split.iter_mut().zip(self.split_target) {
            *cur += (goal - *cur) * k;
            if (goal - *cur).abs() < 0.002 {
                *cur = goal;
            }
        }
    }

    /// The Starting Soon banner shows: OBS is on the starting scene, or Go Live was pressed a
    /// moment ago and OBS is about to be.
    fn banner_up(&self, view: &View) -> bool {
        !local(view) && on_starting(view)
            || self
                .banner_hold
                .is_some_and(|t| t.elapsed() < Duration::from_secs(6))
    }

    /// What the stream's end is still getting through, for the end prompt: OBS stopping the
    /// stream and closing the recording, YouTube ending the broadcast.
    fn ended_steps(&self, view: &View) -> Vec<ended::Step> {
        use OutputState as O;
        use ended::Step::{Done, Note, Working};
        let mut steps = vec![];
        match view.state.obs_stream {
            Some(O::Started | O::Reconnecting) => {
                steps.push(Working("OBS is stopping the stream".into()))
            }
            Some(_) => steps.push(Done("OBS stopped the stream".into())),
            None => {}
        }
        match view.state.obs_record {
            Some(O::Started | O::Resumed | O::Paused) => {
                steps.push(Working("OBS is closing the recording".into()));
            }
            Some(O::Stopped) => steps.push(Done("OBS saved the recording".into())),
            _ => {}
        }
        if let Some(yt) = &view.youtube {
            let waited = self
                .ended_at
                .map_or(0.0, |at| self.clock.now_ts().secs_since(at));
            steps.push(
                if view.meta.anchors.yt_actual_end.is_some() || yt.life_cycle == "complete" {
                    Done("YouTube ended the broadcast".into())
                } else if yt.auto_stop == Some(false) {
                    Note(
                        "YouTube keeps the broadcast open (auto stop is off): end it in Studio"
                            .into(),
                    )
                } else if waited > 60.0 {
                    Note("YouTube has not ended the broadcast yet".into())
                } else {
                    Working("YouTube is ending the broadcast".into())
                },
            );
        }
        steps
    }

    /// What the saved prompt lists for a recording: OBS closing the file, then each file
    /// with its size.
    fn saved_steps(&self, view: &View) -> Vec<ended::Step> {
        use ended::Step::{Done, Working};
        if matches!(
            view.state.obs_record,
            Some(OutputState::Started | OutputState::Resumed | OutputState::Paused)
        ) {
            return vec![Working("OBS is closing the recording".into())];
        }
        view.meta
            .anchors
            .recordings
            .iter()
            .map(|r| {
                let size = std::fs::metadata(&r.path)
                    .map(|m| format!("  {:.1} GB", m.len() as f64 / 1e9))
                    .unwrap_or_default();
                Done(format!("{}{size}", r.path))
            })
            .collect()
    }

    fn resizing(&self) -> bool {
        self.split != self.split_target
    }

    fn run(&mut self, terminal: &mut DefaultTerminal) -> io::Result<()> {
        while !self.exit {
            let view = self.view.borrow_and_update().clone();
            self.poll_external(&view);
            if on_starting(&view) {
                // OBS has the scene: from here it decides (leaving it hides the banner).
                self.banner_hold = None;
            }
            // Until the session starts, Home is where everything returns to.
            // (Start was just pressed: Home waits a few seconds for the session to begin; if it
            // cannot, Home stays with the reason.)
            let starting = self
                .starting_at
                .is_some_and(|t| t.elapsed() < Duration::from_secs(8));
            if view.begun && self.starting_at.take().is_some() && self.mode == Mode::Preflight {
                self.mode = Mode::Normal;
                self.focus = Pane::Chat;
            }
            if !view.begun && self.mode == Mode::Normal && !starting {
                self.mode = Mode::Preflight;
            }
            if view.state.ended && !self.end_prompted && self.mode == Mode::Normal {
                self.end_prompted = true;
                self.ended_at = Some(self.clock.now_ts());
                self.mode = Mode::Ended;
                // One bell, so the prompt is noticed from another window.
                let _ = io::Write::write_all(&mut io::stdout(), b"");
                let _ = io::Write::flush(&mut io::stdout());
            } else if !view.state.ended && self.end_prompted {
                // The stream restarted: drop the end modal, prompt again on the next end.
                self.end_prompted = false;
                if self.mode == Mode::Ended {
                    self.mode = Mode::Normal;
                }
            }
            if self.mode == Mode::Normal
                && let Some(title) = &view.pending_title
                && self.title_answered.as_ref() != Some(title)
            {
                self.mode = Mode::ConfirmTitle(title.clone());
            }
            if let Some(at) = self.countdown
                && at.elapsed().as_secs() >= u64::from(view.config.record.countdown_s)
            {
                self.countdown = None;
                self.send(Command::Begin);
                self.starting_at = Some(Instant::now());
                self.mode = Mode::Normal;
            }
            self.silence(&view);
            if let Some(path) = self.edit_readme.take() {
                self.edit(terminal, &path);
            }
            terminal.draw(|frame| self.draw(frame, &view))?;
            // 10 frames a second keeps the spinners and pulses smooth; ratatui only
            // writes the cells that changed.
            // While panes resize, draw at 60 frames a second.
            // OBS sends audio levels only while the Home page shows them.
            // A recording watches its mic all along: nobody else would notice it silent.
            let want = self.mode == Mode::Preflight
                || (local(&view) && view.begun && view.config.record.silent_mic_s > 0);
            if want != self.meters {
                self.meters = want;
                self.send(Command::Meters { on: want });
            }
            let frame = if self.resizing() {
                16
            } else if self.mode == Mode::Preflight {
                home::FRAME.as_millis() as u64
            } else if self.mode == Mode::Ended || self.countdown.is_some() {
                // The end prompt and the countdown animate: smooth.
                50
            } else {
                100
            };
            // What is pasted, or a key held down, comes as many at once: all of it, then a frame.
            let mut wait = Duration::from_millis(frame);
            while event::poll(wait)? {
                wait = Duration::ZERO;
                if let event::Event::Key(key) = event::read()?
                    && key.kind == KeyEventKind::Press
                {
                    let mode = std::mem::discriminant(&self.mode);
                    self.key(key, &view);
                    // Another thing on the screen: seen before more keys go to it.
                    if self.exit
                        || self.edit_readme.is_some()
                        || mode != std::mem::discriminant(&self.mode)
                    {
                        break;
                    }
                }
            }
        }
        Ok(())
    }

    /// While a recording runs (not paused, no break), notes how long the mic has been
    /// silent or muted; past `[record] silent_mic_s` the status bar says so (no bell: the
    /// recording would hear it).
    fn silence(&mut self, view: &View) {
        let secs = view.config.record.silent_mic_s;
        let rolling = matches!(
            view.state.obs_record,
            Some(OutputState::Started | OutputState::Resumed)
        );
        let watch = local(view) && secs > 0 && rolling && !view.state.brb && !view.state.privacy;
        let silent = watch
            && home::mic(&view.obs).is_none_or(|mic| {
                mic.muted
                    || view
                        .levels
                        .lock()
                        .ok()
                        .and_then(|l| l.get(&mic.name).copied())
                        .is_none_or(|db| db < SILENT_DB)
            });
        if !silent {
            self.silent_since = None;
        } else if self.silent_since.is_none() {
            self.silent_since = Some(Instant::now());
        }
    }

    /// The mic has been silent past `[record] silent_mic_s`.
    fn mic_silent(&self, view: &View) -> bool {
        self.silent_since
            .is_some_and(|t| t.elapsed().as_secs() >= u64::from(view.config.record.silent_mic_s))
    }

    /// Hands the terminal to Neovim (`--clean`: none of the user's config) on the README and
    /// takes it back when Neovim exits. Saving re-renders the description (the README is
    /// watched); nothing is pushed until `s`.
    fn edit(&mut self, terminal: &mut DefaultTerminal, path: &std::path::Path) {
        ratatui::restore();
        let status = std::process::Command::new(EDITOR)
            .arg("--clean")
            .arg(path)
            .status();
        *terminal = ratatui::init();
        let _ = terminal.clear();
        let outline = path.file_name().is_some_and(|n| n == "outline.md");
        self.message = Some(match status {
            Ok(s) if s.success() && outline => "outline saved".into(),
            Ok(s) if s.success() => "README closed; s previews and pushes the description".into(),
            Ok(s) => format!("{EDITOR} exited with {s}"),
            Err(e) => format!("could not start {EDITOR}: {e} (is Neovim installed and on PATH?)"),
        });
    }

    /// Queues hotkey checkpoints, opens their title prompt when the UI is free, and saves
    /// untitled ones after [`HOTKEY_TITLE_TIMEOUT_S`].
    fn poll_external(&mut self, view: &View) {
        while let Some(msg) = self.external.as_ref().and_then(|rx| rx.try_recv().ok()) {
            match msg {
                External::Checkpoint(t) => self.pending.push_back(t),
                External::Message(m) => self.message = Some(m),
            }
            self.flash_until = Some(Instant::now() + FLASH);
        }
        let hotkey = Prompt::Checkpoint { by: By::Hotkey };
        let now = self.clock.now_ts();
        let expired = |t: Timestamp| now.secs_since(t) >= HOTKEY_TITLE_TIMEOUT_S;
        if let Mode::Input {
            prompt,
            text,
            pressed_at,
        } = &self.mode
            && *prompt == hotkey
            && expired(*pressed_at)
        {
            let (text, pressed_at) = (text.trim().to_owned(), *pressed_at);
            self.mode = Mode::Normal;
            self.submit(hotkey.clone(), text, pressed_at, view);
        }
        while let Some(&t) = self.pending.front()
            && expired(t)
        {
            self.pending.pop_front();
            self.submit(hotkey.clone(), String::new(), t, view);
        }
        if self.mode == Mode::Normal
            && let Some(pressed_at) = self.pending.pop_front()
        {
            self.mode = Mode::Input {
                prompt: hotkey,
                text: String::new(),
                pressed_at,
            };
        }
    }

    fn send(&mut self, cmd: Command) {
        if self.commands.send(cmd).is_err() {
            self.exit = true; // the session has ended
        }
    }

    /// Carries out a parsed palette line.
    fn run_palette(&mut self, parsed: Result<Palette, String>, view: &View) {
        {
            match parsed {
                Ok(Palette::Command(cmd)) => {
                    let ends = matches!(cmd, Command::Quit | Command::Finalize);
                    self.send(cmd);
                    self.exit |= ends;
                }
                Ok(Palette::Help) => self.mode = Mode::Help,
                Ok(Palette::Preflight) => self.mode = Mode::Preflight,
                Ok(Palette::StopStream) => self.mode = Mode::ConfirmStreamStop,
                Ok(Palette::End) if view.config.stream.end_screen && !local(view) => {
                    self.mode = Mode::Input {
                        prompt: Prompt::EndScreen,
                        text: view
                            .config
                            .stream
                            .end_screen_s
                            .min(END_SCREEN_MAX_S)
                            .to_string(),
                        pressed_at: self.clock.now_ts(),
                    }
                }
                Ok(Palette::End) => self.mode = Mode::ConfirmEnd,
                Ok(Palette::Settings) => self.mode = Mode::Settings(settings::Page::default()),
                Ok(Palette::Set { key, value }) => {
                    self.set_setting(&key, value.as_deref(), false, view)
                }
                Ok(Palette::Reset { key }) => self.set_setting(&key, None, true, view),
                Err(message) => self.message = Some(message),
            }
        }
    }

    /// `<home>/state/history`; `None` (kept in memory only) without a home folder.
    fn history_path(view: &View) -> Option<std::path::PathBuf> {
        let home = view
            .config_path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())?;
        Some(home.join("state").join("history"))
    }

    /// Palette lines run before, oldest first.
    fn history(&mut self, view: &View) -> &[String] {
        self.history.get_or_insert_with(|| {
            Self::history_path(view)
                .and_then(|p| std::fs::read_to_string(p).ok())
                .unwrap_or_default()
                .lines()
                .filter(|l| !l.trim().is_empty())
                .map(str::to_owned)
                .collect()
        })
    }

    /// Adds a line to the history (once, as the newest) and saves the last 100.
    fn remember(&mut self, line: &str, view: &View) {
        let line = line.trim().to_owned();
        self.history(view);
        let history = self.history.get_or_insert_with(Vec::new);
        history.retain(|l| *l != line);
        history.push(line);
        let keep = history.len().saturating_sub(100);
        history.drain(..keep);
        let Some(path) = Self::history_path(view) else {
            return;
        };
        let text = history.join("\n") + "\n";
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if let Err(e) = std::fs::write(&path, text) {
            self.message = Some(format!("palette history: {e}"));
        }
    }

    fn finish(&mut self, cmd: Command) {
        self.send(cmd);
        self.exit = true;
    }
}

/// OBS shows the starting scene (the Starting Soon banner is up).
fn on_starting(view: &View) -> bool {
    view.state.scene.as_deref() == Some(view.config.obs.scenes.starting.as_str())
}

/// The inbox: supporters (Super Chats, stickers, memberships), then questions.
fn queue(state: &SessionState) -> Vec<&ac_core::session_state::Question> {
    use ac_core::session_state::QuestionState;
    let mut list: Vec<_> = state
        .questions
        .iter()
        .filter(|q| matches!(q.state, QuestionState::Open | QuestionState::Shown))
        .collect();
    // Supporters are pinned above the questions, each group in arrival order.
    list.sort_by_key(|q| q.support.is_none());
    list
}

fn chat_line(m: &ChatMessage, color: Color, fresh: bool) -> Line<'static> {
    // A colored bar marks lines that just arrived.
    let mut spans = vec![Span::styled(
        if fresh { "▎" } else { " " },
        Style::new().fg(color),
    )];
    let (badge, badge_color) = if m.is_owner {
        ("★ ", ACCENT)
    } else if m.is_moderator {
        ("⚑ ", INFO)
    } else if m.is_member {
        ("✦ ", OK)
    } else {
        ("", MUTED)
    };
    if !badge.is_empty() {
        spans.push(Span::styled(badge, Style::new().fg(badge_color)));
    }
    let name = if m.is_owner { ACCENT } else { color };
    spans.push(Span::styled(
        m.author_name.clone(),
        Style::new().fg(name).bold(),
    ));
    spans.push(Span::styled(": ", Style::new().fg(FAINT)));
    if let Some(amount) = &m.amount {
        spans.push(Span::styled(
            format!(" {amount} "),
            Style::new().fg(Color::Black).bg(WARN).bold(),
        ));
        spans.push(Span::raw(" "));
    }
    let text_style = match m.kind {
        ChatKind::Text if m.text.starts_with('!') => Style::new().fg(INFO),
        ChatKind::Text | ChatKind::Superchat | ChatKind::Supersticker => Style::new().fg(TEXT),
        _ => Style::new().fg(MUTED).italic(),
    };
    spans.push(Span::styled(m.text.clone(), text_style));
    Line::from(spans)
}

fn sorted_checkpoints(state: &SessionState) -> Vec<&ac_core::session_state::Checkpoint> {
    let mut list: Vec<_> = state.checkpoints.iter().collect();
    list.sort_by_key(|c| c.pressed_at);
    list
}

/// A rounded pane frame titled with its number chip (press the number to focus it).
fn pane_block(pane: Pane, label: &str, extra: Vec<Span<'static>>, focused: bool) -> Block<'static> {
    let (number, name, border) = if focused {
        (
            // Sky blue, not the accent: the status bar above has red chips of its own, and
            // two reds on neighbouring rows run together.
            Style::new().fg(Color::Black).bg(INFO).bold(),
            Style::new().fg(TEXT).bold(),
            ACCENT,
        )
    } else {
        (
            Style::new().fg(MUTED).bg(RAISED),
            Style::new().fg(MUTED),
            crate::theme::BORDER,
        )
    };
    let mut title = vec![
        Span::styled(format!(" {} ", pane.number()), number),
        Span::styled(format!(" {label} "), name),
    ];
    title.extend(extra);
    Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(Style::new().fg(border))
        .title(Line::from(title))
}

fn modal_block(title: String) -> Block<'static> {
    Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(Style::new().fg(ACCENT))
        .title(Span::styled(title, Style::new().fg(TEXT).bold()))
        .padding(Padding::horizontal(1))
}

fn selected_style(focused: bool) -> Style {
    if focused {
        Style::new().bg(SELECTED).fg(TEXT).bold()
    } else {
        Style::new().bg(RAISED)
    }
}

fn readme_line(view: &View) -> Line<'static> {
    let mut parts = vec![Span::styled(" README ", Style::new().fg(MUTED))];
    match (&view.render_error, &view.description) {
        (Some(error), _) => parts.push(Span::styled(
            format!("✖ {error}"),
            Style::new().fg(ACCENT).bold(),
        )),
        (None, Some(d)) => {
            let chars = d.chars();
            let (bar, color) = gauge(chars, DESCRIPTION_LIMIT, 10);
            parts.push(Span::styled(bar, Style::new().fg(color)));
            parts.push(Span::styled(
                format!(
                    " {} / {} chars",
                    thousands(chars as i64),
                    thousands(DESCRIPTION_LIMIT as i64)
                ),
                Style::new().fg(TEXT),
            ));
        }
        (None, None) => parts.push(Span::styled("not rendered", Style::new().fg(FAINT))),
    }
    let published = if ac_template::chapters::block(&view.chapters).is_empty() {
        0
    } else {
        view.chapters.len()
    };
    let sep = || Span::styled(" · ", Style::new().fg(FAINT));
    parts.push(sep());
    parts.push(Span::styled(
        format!("{published} chapters"),
        Style::new().fg(MUTED),
    ));
    if let Some((t, trigger)) = view.state.last_push {
        let at = t.datetime().with_timezone(&Local).format("%H:%M");
        parts.push(sep());
        parts.push(Span::styled(
            format!("last push {at} ({trigger:?})").to_lowercase(),
            Style::new().fg(MUTED),
        ));
    }
    Line::from(parts)
}

/// `▰▰▰▱▱` filled to `used / limit`: green, amber past 80 %, red past the limit.
fn gauge(used: usize, limit: usize, cells: usize) -> (String, Color) {
    let filled = (used * cells).div_ceil(limit.max(1)).min(cells);
    let bar = "▰".repeat(filled) + &"▱".repeat(cells - filled);
    let color = match used * 100 / limit.max(1) {
        0..=80 => OK,
        81..=100 => WARN,
        _ => ACCENT,
    };
    (bar, color)
}

/// `▁▃▅█` style bars scaled to the largest value.
fn sparkline(values: &[u32]) -> String {
    const BARS: [char; 8] = ['▁', '▂', '▃', '▄', '▅', '▆', '▇', '█'];
    let max = values.iter().copied().max().unwrap_or(0).max(1);
    values
        .iter()
        .map(|v| BARS[(*v as usize * (BARS.len() - 1)).div_ceil(max as usize)])
        .collect()
}

/// One-line event description; `true` marks routine events shown dimmed.
fn summary(e: &Event) -> (String, bool) {
    match &e.kind {
        EventKind::Checkpoint { title, .. } => (format!("checkpoint {title:?}"), false),
        EventKind::CheckpointEdit { title, .. } => (format!("chapter renamed to {title:?}"), false),
        EventKind::CheckpointDelete { .. } => ("chapter deleted".into(), false),
        EventKind::Mark { label: Some(l), .. } => (format!("mark {l:?}"), false),
        EventKind::Mark { label: None, .. } => ("mark".into(), false),
        EventKind::Note { .. } => ("note".into(), false),
        EventKind::Retake { from, to, .. } => {
            (format!("retake, {:.0} s cut", to.secs_since(*from)), false)
        }
        EventKind::QuestSet { title, .. } => (format!("quest {title:?}"), false),
        EventKind::DescRendered {
            ok: true,
            chars,
            chapters,
            ..
        } => (
            format!("desc rendered ({chars} chars, {chapters} chapters)"),
            true,
        ),
        EventKind::DescRendered { error, .. } => (
            format!("render error: {}", error.as_deref().unwrap_or("?")),
            false,
        ),
        EventKind::DescPushed { chars, trigger } => {
            (format!("desc pushed ({chars} chars, {trigger:?})"), false)
        }
        EventKind::DescPushFailed { error, .. } => (
            format!("push failed: {}", error.as_deref().unwrap_or("?")),
            false,
        ),
        EventKind::QuotaSpent { method, units, .. } => (format!("quota -{units} {method}"), true),
        EventKind::StreamStatus { status, .. } => {
            (format!("stream {status:?}").to_lowercase(), false)
        }
        EventKind::StreamEnded { .. } => ("stream ended".into(), false),
        EventKind::ObsScene { to, .. } => (format!("scene {to:?}"), true),
        EventKind::ObsStream { state } => (format!("OBS stream {state:?}").to_lowercase(), false),
        EventKind::ObsRecord {
            state,
            path: Some(p),
        } => (format!("recording {state:?} {p}").to_lowercase(), false),
        EventKind::ObsRecord { state, .. } => {
            (format!("recording {state:?}").to_lowercase(), false)
        }
        EventKind::BrbStart { .. } => ("BRB on".into(), false),
        EventKind::BrbEnd {} => ("BRB off".into(), false),
        EventKind::PrivacyStart { .. } => ("privacy on".into(), false),
        EventKind::PrivacyEnd {} => ("privacy off".into(), false),
        EventKind::ServiceState { service, state } => {
            (format!("{service} {state:?}").to_lowercase(), true)
        }
        EventKind::BotCmd {
            cmd, args, author, ..
        } => (
            format!("{author}: !{cmd} {args}").trim_end().to_owned(),
            true,
        ),
        EventKind::BotReply { mode, text, .. } => {
            (format!("bot ({mode:?}): {text}").to_lowercase(), true)
        }
        EventKind::QuestionAdd {
            author,
            support: Some(s),
            ..
        } => match s.kind {
            ChatKind::Membership => (format!("membership: {author}"), false),
            _ => (format!("Super Chat {} from {author}", s.label), false),
        },
        EventKind::QuestionAdd { author, .. } => (format!("question from {author}"), false),
        EventKind::QuestionShow { .. } => ("question on stream".into(), false),
        EventKind::QuestionAnswered { .. } => ("question answered".into(), false),
        EventKind::QuestionDismiss { .. } => ("question dismissed".into(), true),
        EventKind::QuestionReopen { .. } => ("back in the Inbox".into(), false),
        EventKind::LatencyMeasured { latency_s, samples } => (
            format!("latency {latency_s:.1} s ({samples} samples)"),
            false,
        ),
        EventKind::TitlePushed { title } => (format!("title set to {title:?}"), false),
        EventKind::CaptureState { keys, reason } => (
            match reason {
                Some(r) => format!("keys {keys:?}: {r}"),
                None => format!("keys {keys:?}"),
            }
            .to_lowercase(),
            false,
        ),
        EventKind::CaptureSecretDropped { source } => (
            format!("secret dropped from {source:?} capture").to_lowercase(),
            false,
        ),
        EventKind::ShellCmd { cmd, .. } => (format!("$ {cmd}"), true),
        EventKind::ServiceError { service, error, .. } => (
            format!("{service} error: {}", error.as_deref().unwrap_or("?")),
            false,
        ),
        _ => {
            let json = serde_json::to_value(e).unwrap_or_default();
            (json["type"].as_str().unwrap_or("event").to_owned(), true)
        }
    }
}

/// Icon and color for an event log line.
fn event_icon(e: &Event) -> (&'static str, Color) {
    match &e.kind {
        EventKind::Checkpoint { .. }
        | EventKind::CheckpointEdit { .. }
        | EventKind::CheckpointDelete { .. } => ("◆", ACCENT),
        EventKind::Mark { .. } => ("★", WARN),
        EventKind::Note { .. } => ("✎", MUTED),
        EventKind::Retake { .. } => ("✂", ACCENT),
        EventKind::QuestSet { .. } => ("⚑", INFO),
        EventKind::DescRendered { ok: true, .. } => ("↻", FAINT),
        EventKind::DescPushed { .. } | EventKind::TitlePushed { .. } => ("⇡", OK),
        EventKind::DescRendered { .. }
        | EventKind::DescPushFailed { .. }
        | EventKind::ServiceError { .. } => ("✖", ACCENT),
        EventKind::StreamStatus { .. }
        | EventKind::StreamEnded { .. }
        | EventKind::ObsStream { .. }
        | EventKind::ObsRecord { .. } => ("●", INFO),
        EventKind::BrbStart { .. }
        | EventKind::BrbEnd {}
        | EventKind::PrivacyStart { .. }
        | EventKind::PrivacyEnd {} => ("◐", WARN),
        EventKind::QuestionAdd {
            support: Some(_), ..
        } => ("◈", WARN),
        EventKind::QuestionAdd { .. }
        | EventKind::QuestionShow { .. }
        | EventKind::QuestionAnswered { .. }
        | EventKind::QuestionDismiss { .. } => ("?", INFO),
        EventKind::QuestionReopen { .. } => ("↺", INFO),
        EventKind::LatencyMeasured { .. } => ("◷", INFO),
        EventKind::CaptureSecretDropped { .. } => ("⚿", WARN),
        EventKind::BotCmd { .. } | EventKind::BotReply { .. } => ("›", MUTED),
        EventKind::ShellCmd { .. } => ("$", FAINT),
        _ => ("·", FAINT),
    }
}

fn centered(area: Rect, width: u16, height: u16) -> Rect {
    let [row] = Layout::vertical([Constraint::Length(height.min(area.height))])
        .flex(Flex::Center)
        .areas(area);
    let [cell] = Layout::horizontal([Constraint::Length(width.min(area.width))])
        .flex(Flex::Center)
        .areas(row);
    cell
}

/// `9310` as `9,310`.
fn thousands(n: i64) -> String {
    let digits = n.unsigned_abs().to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    if n < 0 { format!("-{out}") } else { out }
}

#[cfg(test)]
mod tests;
