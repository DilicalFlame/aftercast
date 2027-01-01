//! What aftercast knows about OBS's audio and sources, shared by the OBS service, the
//! controller and the TUI.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

/// Live audio peaks in dBFS per input, written by the controller as OBS reports them
/// (about 10 times a second, only while a page with meters asks) and read by the TUI each
/// frame. Shared rather than published, so meters never rebuild the whole view.
pub type Levels = Arc<Mutex<HashMap<String, f32>>>;

/// The recording as OBS last reported it (`aftercast record` asks every few seconds).
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize)]
pub struct RecStats {
    /// Free space where OBS records, in MB.
    pub disk_mb: f64,
    /// Frames OBS skipped (rendering and encoding), of the frames it made.
    pub dropped: u32,
    pub frames: u32,
    /// Size of the file being written.
    pub bytes: u64,
}

/// dBFS of a linear amplitude, floored at -60.
pub fn db(mul: f32) -> f32 {
    if mul <= 0.001 {
        -60.0
    } else {
        (20.0 * mul.log10()).max(-60.0)
    }
}

/// An input with audio: a mic, desktop audio, a media source.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Audio {
    pub name: String,
    /// OBS input kind, e.g. `wasapi_input_capture` for a mic.
    pub kind: String,
    pub muted: bool,
    pub volume_db: f64,
}

impl Audio {
    /// A microphone or line in (an audio *input* capture), not desktop audio or media.
    pub fn is_mic(&self) -> bool {
        self.kind.contains("input_capture")
    }
}

/// One source placed in a scene (a camera, a window capture, a nested scene).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Item {
    pub scene: String,
    pub source: String,
    pub id: i64,
    pub enabled: bool,
    /// Which aftercast overlay a Browser source shows (`keys` for `.../overlay/keys`).
    pub overlay: Option<String>,
    /// The kind of source (`dshow_input`), empty for a scene or a group.
    pub kind: String,
}

/// The overlay a Browser source's URL shows: `http://127.0.0.1:7878/overlay/keys?x` is `keys`.
pub fn overlay_name(url: &str) -> Option<String> {
    let rest = url.split_once("/overlay/")?.1;
    let name: String = rest.chars().take_while(char::is_ascii_lowercase).collect();
    let ends = rest[name.len()..]
        .chars()
        .next()
        .is_none_or(|c| "?#/".contains(c));
    // `assets` and `skins` are folders of the overlay server, not overlays.
    (ends && !name.is_empty() && name != "assets" && name != "skins").then_some(name)
}

#[cfg(test)]
mod overlay_name_tests {
    use super::overlay_name;

    #[test]
    fn reads_the_overlay_from_a_url() {
        assert_eq!(
            overlay_name("http://127.0.0.1:7878/overlay/keys").as_deref(),
            Some("keys")
        );
        assert_eq!(
            overlay_name("http://localhost:7878/overlay/status?x=1").as_deref(),
            Some("status")
        );
        assert_eq!(
            overlay_name("http://localhost:7878/overlay/assets/overlay.js"),
            None
        );
        assert_eq!(overlay_name("https://example.com/page"), None);
    }
}

/// The hardware behind a capture input: the mic's or camera's device name.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Device {
    /// The OBS input using it.
    pub input: String,
    /// A camera (video capture); otherwise a mic (audio input capture).
    pub video: bool,
    /// The device's name, as OBS lists it.
    pub name: String,
}

/// Scenes, audio and sources, as listed after connecting or a change in OBS.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Media {
    /// In OBS's order.
    pub scenes: Vec<String>,
    pub audio: Vec<Audio>,
    pub items: Vec<Item>,
    /// Mics and cameras with their device names.
    pub devices: Vec<Device>,
    /// OBS Virtual Camera runs: the overlay editor shows the program scene through it.
    pub camera: bool,
    pub transitions: Transitions,
    /// OBS's studio mode: what is changed in the scene that is on waits until it is put on
    /// again.
    pub studio: bool,
    pub collections: Collections,
}

/// OBS's scene collections: each has scenes and sources of its own.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Collections {
    pub all: Vec<String>,
    pub current: String,
}

/// How OBS goes from one scene to the next.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Transitions {
    pub all: Vec<Transition>,
    /// The one every scene without its own comes on with, and how long it takes.
    pub current: String,
    pub ms: u32,
    /// Scenes that come on with their own.
    pub own: std::collections::BTreeMap<String, OwnTransition>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Transition {
    pub name: String,
    pub kind: String,
    /// It has a length of its own (a cut, a stinger).
    pub fixed: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct OwnTransition {
    pub name: String,
    pub ms: Option<u32>,
}

/// A change to the scenes themselves, or to how they come on.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "do", rename_all = "snake_case")]
pub enum SceneEdit {
    New {
        name: String,
    },
    /// All of `scene` in a new one: its sources are shared, their places its own.
    Copy {
        scene: String,
        name: String,
    },
    Rename {
        scene: String,
        name: String,
    },
    /// `instead` takes over what the scene is for (the break, privacy, ...).
    Remove {
        scene: String,
        #[serde(default)]
        instead: Option<String>,
    },
    /// The transition of `scene`, or with none of every scene without its own. For a scene, no
    /// `name` gives it back to that of all.
    Transition {
        #[serde(default)]
        scene: Option<String>,
        #[serde(default)]
        name: Option<String>,
        #[serde(default)]
        ms: Option<u32>,
    },
}

impl Media {
    /// The audio input called `name` (case-insensitive).
    pub fn audio(&self, name: &str) -> Option<&Audio> {
        self.audio
            .iter()
            .find(|a| a.name.eq_ignore_ascii_case(name))
    }

    /// The item for `source` in `scene` (case-insensitive).
    pub fn item(&self, scene: &str, source: &str) -> Option<&Item> {
        self.items
            .iter()
            .find(|i| i.scene.eq_ignore_ascii_case(scene) && i.source.eq_ignore_ascii_case(source))
    }

    /// Sources placed in `scene`, in OBS's order.
    pub fn sources_in<'a>(&'a self, scene: &'a str) -> impl Iterator<Item = &'a Item> + 'a {
        self.items.iter().filter(move |i| i.scene == scene)
    }
}

/// Whether the facecam is hidden for the pointer: hides at once when the pointer arrives,
/// returns only once it has been away for a while.
#[derive(Debug, Default)]
pub struct Hover {
    hidden: bool,
    left_at: Option<Instant>,
}

impl Hover {
    pub fn hidden(&self) -> bool {
        self.hidden
    }

    /// Feeds whether the pointer is over the camera; `Some(true)` says hide now,
    /// `Some(false)` says show again.
    pub fn step(&mut self, over: bool, now: Instant, back_after: Duration) -> Option<bool> {
        if over {
            self.left_at = None;
            return (!self.hidden).then(|| {
                self.hidden = true;
                true
            });
        }
        if !self.hidden {
            return None;
        }
        let left = *self.left_at.get_or_insert(now);
        (now.duration_since(left) >= back_after).then(|| {
            self.hidden = false;
            self.left_at = None;
            false
        })
    }
}

#[cfg(test)]
mod hover_tests {
    use super::*;

    #[test]
    fn hides_at_once_and_returns_after_the_delay() {
        let t0 = Instant::now();
        let ms = Duration::from_millis;
        let mut h = Hover::default();
        assert_eq!(h.step(false, t0, ms(600)), None);
        assert_eq!(h.step(true, t0, ms(600)), Some(true));
        assert_eq!(h.step(true, t0 + ms(100), ms(600)), None);
        assert_eq!(h.step(false, t0 + ms(200), ms(600)), None);
        // Back over it before the delay: stays hidden, the wait starts over.
        assert_eq!(h.step(true, t0 + ms(500), ms(600)), None);
        assert_eq!(h.step(false, t0 + ms(600), ms(600)), None);
        assert_eq!(h.step(false, t0 + ms(1100), ms(600)), None);
        assert_eq!(h.step(false, t0 + ms(1200), ms(600)), Some(false));
        assert!(!h.hidden());
    }
}

/// Where an item shows on the canvas as OBS reports it: its alignment point `pos`, its
/// `size` and OBS's alignment bits (1 left, 2 right, 4 top, 8 bottom, none is centered).
/// Returns left, top, width, height.
pub fn placed(pos: (f32, f32), size: (f32, f32), align: u8) -> [f32; 4] {
    let at = |lo: u8, hi: u8| match (align & lo != 0, align & hi != 0) {
        (true, false) => 0.0,
        (false, true) => 1.0,
        _ => 0.5,
    };
    let (x, y) = (pos.0 - size.0 * at(1, 2), pos.1 - size.1 * at(4, 8));
    // A flipped (mirrored) item has a negative size: it spreads the other way from its point.
    let (x, w) = if size.0 < 0.0 {
        (x + size.0, -size.0)
    } else {
        (x, size.0)
    };
    let (y, h) = if size.1 < 0.0 {
        (y + size.1, -size.1)
    } else {
        (y, size.1)
    };
    [x, y, w, h]
}

#[cfg(test)]
mod placed_tests {
    use super::placed;

    #[test]
    fn the_alignment_point_decides_the_corner() {
        assert_eq!(
            placed((1360.0, 680.0), (560.0, 315.0), 5),
            [1360.0, 680.0, 560.0, 315.0]
        );
        assert_eq!(
            placed((960.0, 540.0), (200.0, 100.0), 0),
            [860.0, 490.0, 200.0, 100.0]
        );
        assert_eq!(
            placed((1920.0, 1080.0), (400.0, 300.0), 10),
            [1520.0, 780.0, 400.0, 300.0]
        );
        // A mirrored camera (negative width) still gives a box with a positive size.
        assert_eq!(
            placed((2892.0, 941.0), (-800.0, 600.0), 5),
            [2092.0, 941.0, 800.0, 600.0]
        );
        assert_eq!(
            placed((1000.0, 500.0), (-200.0, -100.0), 0),
            [900.0, 450.0, 200.0, 100.0]
        );
    }
}

/// One source in a scene as the editor shows and edits it (an OBS scene item).
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct ItemDetail {
    pub id: i64,
    pub source: String,
    /// The input kind (`dshow_input`, `monitor_capture`, ...), `scene` or `group`.
    pub kind: String,
    pub enabled: bool,
    pub locked: bool,
    /// Place in the stack: 0 is the backmost.
    pub index: u32,
    /// Where the alignment point is, on OBS's canvas.
    pub x: f32,
    pub y: f32,
    /// The size on the canvas (the source's size times its scale).
    pub width: f32,
    pub height: f32,
    pub scale_x: f32,
    pub scale_y: f32,
    pub rotation: f32,
    pub source_w: f32,
    pub source_h: f32,
    /// OBS's alignment bits: 1 left, 2 right, 4 top, 8 bottom, none centered.
    pub alignment: u8,
    /// Fitted into a bounding box (then `bounds_w` and `bounds_h` are the size).
    pub bounds: bool,
    pub bounds_w: f32,
    pub bounds_h: f32,
    /// Left, right, top, bottom, in source pixels.
    pub crop: [u32; 4],
    /// How it mixes with what is behind it: `normal`, `additive`, `subtract`, `screen`,
    /// `multiply`, `lighten` or `darken`.
    pub blend: String,
}

/// The sources of the scene the editor is watching, and OBS's canvas size.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct SceneDetail {
    pub scene: String,
    pub canvas: [f32; 2],
    pub items: Vec<ItemDetail>,
    /// The kinds of source this OBS can add (`dshow_input`, `monitor_capture`, ...).
    pub input_kinds: Vec<String>,
}

/// A change to a scene item: only what is set is changed.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ItemEdit {
    pub x: Option<f32>,
    pub y: Option<f32>,
    pub scale_x: Option<f32>,
    pub scale_y: Option<f32>,
    pub rotation: Option<f32>,
    pub bounds_w: Option<f32>,
    pub bounds_h: Option<f32>,
    pub crop: Option<[u32; 4]>,
    /// As [`ItemDetail::blend`].
    pub blend: Option<String>,
    pub enabled: Option<bool>,
    pub locked: Option<bool>,
    pub index: Option<u32>,
    /// With `name`: the source's current name (the rename is of the source, shared by scenes).
    pub source: String,
    pub name: Option<String>,
    pub remove: bool,
    pub duplicate: bool,
    /// With `duplicate`: the scene the copy goes into, else the same one.
    pub to: Option<String>,
}

/// A filter on a source: its settings and the settings its kind starts with.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct FilterDetail {
    pub name: String,
    pub kind: String,
    pub enabled: bool,
    /// 0 is the first applied.
    pub index: u32,
    pub settings: serde_json::Value,
    pub defaults: serde_json::Value,
}

/// A source's own settings and filters, as the editor shows them.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct SourceDetail {
    pub source: String,
    pub kind: String,
    pub settings: serde_json::Value,
    /// The settings the kind starts with (they name every setting there is).
    pub defaults: serde_json::Value,
    /// For settings that pick from a list (a camera, a monitor, a window): name and value.
    pub choices: std::collections::BTreeMap<String, Vec<(String, serde_json::Value)>>,
    pub filters: Vec<FilterDetail>,
    /// Every filter kind OBS can add.
    pub filter_kinds: Vec<String>,
}

/// A change to a source or one of its filters: only what is set is changed.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SourceEdit {
    /// Settings laid over the source's own.
    pub settings: Option<serde_json::Value>,
    /// The filter the rest is about (a new one's name with `add_filter`).
    pub filter: String,
    pub filter_enabled: Option<bool>,
    pub filter_index: Option<u32>,
    pub filter_settings: Option<serde_json::Value>,
    pub filter_rename: Option<String>,
    pub filter_remove: bool,
    /// Adds a filter of this kind, named `filter`.
    pub add_filter: Option<String>,
}
