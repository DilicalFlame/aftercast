//! The Home page (`0`, and where a session starts).
//!
//! The header holds the episode and, top right, the decision (Start or Resume, Quit). Below
//! it, cards you act on (rounded borders: Checks, Mixer, Sources) and, in the tabs layout,
//! information that is only read (no border: Status, Devices, Session). Tab moves between cards, j/k inside one,
//! Ctrl+j/k (or Ctrl+arrows) between scenes.
//!
//! A new session is a draft here: nothing lasting or public happens until it is started,
//! and quitting before that keeps nothing.

mod draw;
mod panels;

pub(crate) use draw::*;
pub(crate) use panels::*;

use std::time::Duration;

use ac_core::command::{Command, OutputAction};
use ac_core::config::HomeLayout;
use ac_core::event::{OutputState, ServiceStatus, StreamStatus};
use ac_core::obs::{Audio, Media};
use ac_core::time::{Timestamp, hms};
use ratatui::Frame;
use ratatui::layout::{Alignment, Constraint, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Clear, Padding, Paragraph};

use crate::theme::{ACCENT, BORDER, FAINT, INFO, MUTED, OK, RAISED, SELECTED, TEXT, WARN};
use crate::{Check, CheckState, KeysStatus, View};

/// Something on Home that j/k can reach and Enter acts on.
#[derive(Debug, Clone, PartialEq)]
pub enum Item {
    /// A check aftercast can fix with this key (R, S, M).
    Fix(char),
    /// An audio input: Enter mutes or unmutes, h/l change the volume.
    Audio(String),
    /// A source in a scene: Enter shows or hides it.
    Source { scene: String, source: String },
}

/// A part of Home that takes the focus: Checks, Mixer, Sources. (Start and Quit have keys
/// of their own, so they never need the focus.)
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Card {
    Checks,
    Mixer,
    Sources,
}

/// Where the focus is on Home: a card, an item in it, the open tab (`tabs`) and the scene
/// the Mixer and Sources show (`None`: the scene on air).
#[derive(Debug, Clone, PartialEq)]
pub struct Focus {
    pub card: Card,
    pub pick: usize,
    pub tab: usize,
    pub scene: Option<String>,
}

impl Default for Focus {
    fn default() -> Self {
        Self {
            card: Card::Checks,
            pick: 0,
            tab: 0,
            scene: None,
        }
    }
}

/// The tabs of the `tabs` layout.
pub const TABS: [&str; 3] = ["Checks", "Mixer", "Sources"];

/// The cards Tab moves between, in order.
pub fn cards(view: &View, tab: usize) -> Vec<Card> {
    match (view.config.tui.home_layout, tab) {
        (HomeLayout::Columns, _) => vec![Card::Checks, Card::Sources, Card::Mixer],
        (HomeLayout::Tabs, 0) => vec![Card::Checks],
        (HomeLayout::Tabs, 1) => vec![Card::Mixer],
        (HomeLayout::Tabs, _) => vec![Card::Sources],
    }
}

/// The number key that jumps to `card` (columns layout; tabs are numbered instead).
pub fn number(view: &View, card: Card) -> Option<usize> {
    cards(view, 0)
        .iter()
        .position(|c| *c == card)
        .map(|n| n + 1)
}

/// The scene the Mixer and Sources show: the chosen one if OBS still has it, else the
/// scene on air, else the first.
pub fn scene(view: &View, chosen: Option<&str>) -> String {
    let scenes = &view.obs.scenes;
    chosen
        .filter(|c| scenes.iter().any(|s| s == c))
        .map(str::to_owned)
        .or_else(|| view.state.scene.clone())
        .or_else(|| scenes.first().cloned())
        .unwrap_or_default()
}

/// What j/k reach in `card`.
pub fn items(view: &View, card: Card, scene: &str) -> Vec<Item> {
    match card {
        Card::Checks => sorted_checks(view)
            .into_iter()
            .filter_map(|c| fix_key(c).map(Item::Fix))
            .collect(),
        Card::Mixer => scene_audio(view, scene)
            .into_iter()
            .map(|a| Item::Audio(a.name.clone()))
            .collect(),
        Card::Sources => view
            .obs
            .sources_in(scene)
            .map(|i| Item::Source {
                scene: scene.to_owned(),
                source: i.source.clone(),
            })
            .collect(),
    }
}

/// The audio a scene uses: OBS's global devices (desktop audio, mics) and the scene's
/// own sources that have audio. Mics first.
pub fn scene_audio<'a>(view: &'a View, scene: &str) -> Vec<&'a Audio> {
    let obs = &view.obs;
    let mut audio: Vec<&Audio> = obs
        .audio
        .iter()
        .filter(|a| {
            let placed = obs.items.iter().any(|i| i.source == a.name);
            !placed
                || obs
                    .items
                    .iter()
                    .any(|i| i.scene == scene && i.source == a.name)
        })
        .collect();
    audio.sort_by_key(|a| !a.is_mic());
    audio
}

/// Go Live replaces Start while the broadcast is upcoming: it also starts OBS recording and
/// streaming and takes the broadcast live. (A rehearse has no upcoming state before it starts.)
pub fn go_live(view: &View) -> bool {
    !view.begun && view.state.stream == Some(StreamStatus::Upcoming)
}

/// What `Enter` on an item asks, as a command for the session.
pub fn command(item: &Item, view: &View) -> Option<Command> {
    Some(match item {
        Item::Fix('R') => Command::Record {
            action: OutputAction::Start,
        },
        Item::Fix('S') => Command::Stream { on: true },
        Item::Fix(_) => Command::Mute {
            input: mic(&view.obs)?.name.clone(),
            on: Some(false),
        },
        Item::Audio(name) => Command::Mute {
            input: name.clone(),
            on: None,
        },
        Item::Source { scene, source } => Command::Source {
            source: source.clone(),
            scene: Some(scene.clone()),
            visible: None,
        },
    })
}

/// What Enter does on `item`, in as few words as possible.
pub fn what(item: &Item, view: &View) -> String {
    match item {
        Item::Fix('R') => "record".into(),
        Item::Fix('S') => "stream".into(),
        Item::Fix(_) => "unmute".into(),
        Item::Audio(name) => match view.obs.audio(name) {
            Some(a) if a.muted => "unmute".into(),
            _ => "mute".into(),
        },
        Item::Source { scene, source } => match view.obs.item(scene, source) {
            Some(i) if i.enabled => "hide".into(),
            _ => "show".into(),
        },
    }
}

/// The key Home offers for a check that is not fine, if aftercast can fix it.
pub fn fix_key(check: &Check) -> Option<char> {
    if check.state == CheckState::Ok || check.fix.is_empty() {
        return None;
    }
    match check.label.as_str() {
        "OBS recording" => Some('R'),
        "OBS streaming" => Some('S'),
        "Mic live" if check.state == CheckState::Fail => Some('M'),
        _ => None,
    }
}

/// The microphone `M` acts on: the first audio input capture.
pub fn mic(obs: &Media) -> Option<&Audio> {
    obs.audio.iter().find(|a| a.is_mic())
}

/// What needs you first, then what is still checking, then what is fine.
fn sorted_checks(view: &View) -> Vec<&Check> {
    let mut checks: Vec<&Check> = view.preflight.iter().collect();
    checks.sort_by_key(|c| match c.state {
        CheckState::Fail => 0,
        CheckState::Pending => 1,
        CheckState::Ok => 2,
    });
    checks
}

/// The shortest start of each scene's name (at least 3 characters) that no other scene's
/// name starts with, for tabs where every scene must fit.
pub fn short_names(scenes: &[String]) -> Vec<String> {
    scenes
        .iter()
        .map(|name| {
            let chars: Vec<char> = name.chars().collect();
            (3.min(chars.len())..=chars.len())
                .map(|n| chars[..n].iter().collect::<String>())
                .find(|prefix| {
                    let p = prefix.to_lowercase();
                    scenes
                        .iter()
                        .filter(|other| *other != name)
                        .all(|other| !other.to_lowercase().starts_with(&p))
                })
                .unwrap_or_else(|| name.clone())
        })
        .collect()
}

/// What every part of Home needs to draw itself.
struct Ctx<'a> {
    view: &'a View,
    focus: &'a Focus,
    spin: &'static str,
    now: Timestamp,
    /// The scene the Mixer and Sources show.
    scene: String,
}

impl Ctx<'_> {}

#[cfg(test)]
mod tests;
