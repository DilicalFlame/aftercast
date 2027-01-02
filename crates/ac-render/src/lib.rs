//! Rendering (specs/12-ai-handoff-and-render.md): validates `ai/suggestions.json`, snaps its
//! ranges to word edges and pads them, and cuts each item from the master with ffmpeg,
//! with captions and a keystroke overlay.

pub mod check;
pub mod draw;
pub mod edit;
pub mod exchange;
pub mod find;
pub mod font;
pub mod languages;
pub mod listen;
pub mod media;
pub mod reading;
pub mod seq;
pub mod spell;
mod subs;

use std::collections::HashSet;
use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use ac_core::config::{self, Captions, KeysOverlay};
use ac_post::{Ctx, SegmentKind, Segments, Word, Words, overlap, read_json, tool, write_json};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

pub mod export;
mod make;
mod timeline;
mod upright;

use make::*;
pub use timeline::*;
pub use upright::*;

pub type Result<T> = std::result::Result<T, String>;

/// A short longer than this is an error, whatever `short_max_s` says.
const SHORT_HARD_MAX_S: f64 = 180.0;
/// How far a range edge moves to meet a word edge.
const SNAP_S: f64 = 0.3;
/// Share of dead air in an item that earns a warning.
const DEAD_WARN: f64 = 0.3;
/// Ranges faster than this are muted and get no captions.
pub const MUTE_ABOVE: f64 = 4.0;

const VIDEO: &str = "clip.mp4";
/// What an item of an audio-only master (a podcast, a voice-over) renders to.
const AUDIO: &str = "clip.m4a";
/// What an export makes on the way to its file.
const FILM: &str = "film.mkv";
/// The words to paste when the video is uploaded: title, description, tags.
const UPLOAD: &str = "upload.txt";
const OUTPUTS: [&str; 10] = [
    UPLOAD,
    "captions.ass",
    VIDEO,
    AUDIO,
    "keys.mov",
    "keys.ass",
    "captions.srt",
    "thumb.jpg",
    "meta.json",
    "render.log",
];

/// `ai/suggestions.json` (schemas/suggestions.schema.json).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Suggestions {
    pub schema_version: u32,
    pub session: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub generated_by: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub generated_at: Option<String>,
    pub items: Vec<Item>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Short,
    Clip,
    Topic,
    Compilation,
    /// The whole recording as the edit leaves it: see [`with_full`].
    Full,
}

impl Kind {
    pub fn name(self) -> &'static str {
        match self {
            Self::Short => "short",
            Self::Clip => "clip",
            Self::Topic => "topic",
            Self::Compilation => "compilation",
            Self::Full => "full",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Item {
    pub id: String,
    pub kind: Kind,
    pub title: String,
    pub slug: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hook: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
    pub ranges: Vec<Range>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub evidence: Vec<String>,
    #[serde(default = "yes")]
    pub keys_overlay: bool,
    #[serde(default = "yes")]
    pub captions: bool,
    /// How burned-in captions look; plain when none is named.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub caption_skin: Option<Skin>,
    /// How the word being said stands out in burned-in captions; not at all when none is named.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub caption_highlight: Option<Highlight>,
    /// Where burned-in captions sit; at the bottom when none is named.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub caption_place: Option<Place>,
    /// The most words a burned-in caption shows at once; as many as fit when none is named.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub caption_words: Option<u8>,
    /// Words of them that are larger than the rest, wherever they are said.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub caption_strong: Vec<String>,
    /// How captions say who speaks; not at all when none is named.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub caption_who: Option<CaptionWho>,
    /// The language captions are in, of those the words were put into; none: as it is said.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub caption_lang: Option<String>,
    /// Where burned-in captions were put by hand, their size and typeface.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub caption_tune: Option<subs::Tune>,
    /// The same for the keys pressed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub keys_tune: Option<subs::Tune>,
    /// How the keys pressed look; boxed when none is named.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub keys_skin: Option<KeysSkin>,
    /// The corner the keys pressed sit in; bottom left when none is named.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub keys_place: Option<Corner>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub confidence: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notes: Option<String>,
    /// Exported upright (1080x1920) for phones; none: as wide as the recording.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vertical: Option<Vertical>,
    /// The colours of the recording's picture in this one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub grade: Option<seq::Grade>,
    /// How far the owner is with it; none: found, and not looked at yet.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stage: Option<Stage>,
}

/// How far the work on a video is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Stage {
    Work,
    Ready,
}

/// How a wide picture becomes an upright one.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Vertical {
    /// Where the upright window sits across the picture: 0 at its left edge, 1 at its right.
    #[serde(default = "half")]
    pub x: f64,
    /// The whole picture, small, over a blurred fill of itself; `x` is not used.
    #[serde(default)]
    pub fit: bool,
    /// Parts of the picture placed in the upright frame, the first at the bottom of the
    /// stack; with any, `x` and `fit` are not used.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub layers: Vec<Layer>,
    /// The layers are kept but not used: `x` or `fit` frames it for now.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub plain: bool,
    /// The framing is kept but not used: the video is wide for now.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub off: bool,
}

/// A look for burned-in captions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Skin {
    /// White with a thin outline, small, at the bottom.
    Plain,
    /// On a dark box.
    Box,
    /// Large and bold with a heavy outline, higher up: for shorts.
    Big,
    /// As big, in yellow.
    Yellow,
    /// As big with the word being said in yellow: the old name of big with a highlight.
    Words,
    /// One word at a time, very large, in the middle.
    One,
}

impl Skin {
    /// Where captions of this look sit when nobody said where.
    pub fn place(self) -> Place {
        match self {
            Self::One => Place::Middle,
            _ => Place::Bottom,
        }
    }
}

/// How the word being said stands out in a caption.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Highlight {
    /// In another colour.
    Colour,
    /// Dark on a bright box.
    Box,
    /// Larger than the rest.
    Pop,
    Underline,
    /// It jumps as it is said.
    Bounce,
    /// It fills from left to right, and stays so.
    Sweep,
    /// On a bright box that goes along with the voice.
    Slide,
}

/// How captions say who speaks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CaptionWho {
    /// The name, where somebody else begins.
    Names,
    /// Each in a colour of their own.
    Colours,
}

/// Where captions sit in the frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Place {
    Top,
    Middle,
    #[default]
    Bottom,
}

/// How the keys pressed look.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum KeysSkin {
    /// On boxes, shortcuts in the accent colour.
    #[default]
    Boxed,
    /// Outlined letters, no boxes.
    Plain,
    /// As boxed, larger.
    Big,
}

/// The corner or edge the keys pressed sit at.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Corner {
    #[default]
    BottomLeft,
    Bottom,
    BottomRight,
    TopLeft,
    Top,
    TopRight,
    Left,
    Middle,
    Right,
}

/// What is burned over a video, in its own time, for the editor to show on its preview.
#[derive(Debug, Serialize)]
pub struct Burned {
    /// `[start, end, text, who]` of every caption: who speaks where each has a colour.
    pub captions: Vec<(f64, f64, String, Option<u32>)>,
    /// `[start, text, end]` of every word, for the looks that light up the word being said.
    pub words: Vec<(f64, String, f64)>,
    pub keys: Vec<subs::Line>,
    /// The typeface of captions nobody gave another one.
    pub font: String,
}

/// The captions and keys of a checked video, as an export would burn them in.
pub fn burned(ctx: &Ctx, c: &Checked, tl: &Timeline) -> Burned {
    let all = tl.captions(c, c.item.at_once());
    let words = all.iter().flat_map(|q| &q.words);
    let words = words.map(|w| (w.0, w.2.clone(), w.1)).collect();
    let captions = (all.iter())
        .map(|q| (q.start, q.end, q.text.clone(), q.who))
        .collect();
    let mut keys: Vec<(f64, ac_capture::keys::KeyRecord)> = ac_post::keys(ctx)
        .into_iter()
        .filter_map(|k| Some((ctx.rec(k.t)?, k)))
        .collect();
    keys.sort_by(|a, b| a.0.total_cmp(&b.0));
    Burned {
        captions,
        words,
        keys: subs::keys_lines(&keys, &c.cuts),
        font: ctx.config.overlay.font_sans.clone(),
    }
}

/// The captions file an export of this video would write.
pub fn captions_srt(tl: &Timeline, c: &Checked) -> String {
    subs::captions_srt(&tl.captions(c, None))
}

/// The captions of a video in every language there is, as files have them.
pub fn in_languages(tl: &Timeline, c: &Checked) -> std::collections::BTreeMap<String, String> {
    let of = |(code, words): (&String, &Vec<Word>)| {
        let all = subs::captions(words, &c.cuts, None, None);
        (!all.is_empty()).then(|| (code.clone(), subs::captions_srt(&all)))
    };
    tl.langs.iter().filter_map(of).collect()
}

impl Item {
    /// The most words a burned-in caption has.
    pub fn at_once(&self) -> Option<u8> {
        match self.caption_skin {
            Some(Skin::One) => Some(1),
            _ => self.caption_words,
        }
    }

    /// How it is framed upright, when it is.
    pub fn upright(&self) -> Option<&Vertical> {
        self.vertical.as_ref().filter(|v| !v.off)
    }

    /// How stretch `i` is framed upright, and the layers it is framed with: its own when it
    /// has them, else the video's that show in it (all but those picked for other stretches).
    /// With none of them showing it is the plain frame.
    pub fn framing(&self, i: usize) -> Option<(Vertical, Vec<Layer>)> {
        let v = self.upright()?;
        let Some(r) = self.ranges.get(i).filter(|r| r.layers.is_empty()) else {
            let own = self.ranges.get(i).map_or(Vec::new(), |r| r.layers.clone());
            return Some((v.clone(), own));
        };
        let shown: Vec<Layer> = v
            .layers
            .iter()
            .filter(|l| !l.picked || r.with.contains(&l.id))
            .cloned()
            .collect();
        let plain = v.plain || (shown.is_empty() && !v.layers.is_empty());
        Some((Vertical { plain, ..v.clone() }, shown))
    }
}

/// An item after validation: its cuts, warnings, and errors (an item with errors is not
/// rendered).
#[derive(Debug, Clone)]
pub struct Checked {
    pub item: Item,
    pub cuts: Vec<Cut>,
    pub warnings: Vec<String>,
    pub errors: Vec<String>,
}

impl Checked {
    pub fn out_len(&self) -> f64 {
        self.cuts.iter().map(Cut::out_len).sum()
    }
}

/// Validates every item (specs/12, "Validation").
pub fn check(s: &Suggestions, session: &str, tl: &Timeline, cfg: &config::Render) -> Vec<Checked> {
    let mut ids = HashSet::new();
    let mut slugs = HashSet::new();
    s.items
        .iter()
        .map(|item| {
            let mut errors = Vec::new();
            let mut warnings = Vec::new();
            if !ids.insert(item.id.as_str()) {
                errors.push(format!("duplicate id {}", item.id));
            }
            if !slugs.insert(item.slug.as_str()) {
                errors.push(format!("duplicate slug {}", item.slug));
            }
            if item.id.is_empty()
                || item.id.len() > 8
                || !item.id.chars().all(|c| c.is_ascii_alphanumeric())
            {
                errors.push("id must be 1 to 8 letters or digits".into());
            }
            let slug_ok = item.slug.len() <= 60
                && item.slug.split('-').all(|p| {
                    !p.is_empty()
                        && p.chars()
                            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
                });
            if !slug_ok {
                errors.push(format!(
                    "slug {:?} must be lowercase words joined by '-' (max 60)",
                    item.slug
                ));
            }
            if item.title.chars().count() > 100 {
                errors.push("title is longer than 100 characters".into());
            }
            if item.ranges.is_empty() {
                errors.push("no ranges".into());
            }
            let mut cuts = Vec::new();
            for (i, r) in item.ranges.iter().enumerate() {
                let n = i + 1;
                if let Some(other) = r.session.as_deref().filter(|o| *o != session) {
                    // ponytail: one session per render; open the other session's master when
                    // cross-session compilations are needed.
                    errors.push(format!(
                        "range {n}: other sessions ({other}) are not supported yet"
                    ));
                    continue;
                }
                // Only where an edit made the stretch is a wait one.
                let waits = r.exact_start && r.exact_end && edit::waits(r.speed);
                if !(0.5..=16.0).contains(&r.speed) && !waits {
                    errors.push(format!("range {n}: speed {} is outside 0.5 to 16", r.speed));
                }
                let ends = tl.ends.get(&item.id).copied().unwrap_or(tl.duration);
                if !(r.start >= 0.0 && r.start < r.end && r.end <= ends + 0.001) {
                    errors.push(format!(
                        "range {n}: {:.3} to {:.3} is not a range inside the master (0 to {:.3})",
                        r.start, r.end, ends
                    ));
                    continue;
                }
                if overlap(&tl.redacted, r.start, r.end) > 0.0 {
                    errors.push(format!(
                        "range {n}: {:.3} to {:.3} overlaps a redacted segment",
                        r.start, r.end
                    ));
                    continue;
                }
                cuts.push(tl.cut(r, cfg));
            }
            // Back-to-back ranges: padding would repeat footage, so they meet halfway.
            for i in 1..cuts.len() {
                let (prev, next) = (cuts[i - 1].suggested[1], cuts[i].suggested[0]);
                if cuts[i - 1].end > cuts[i].start && prev <= next {
                    let mid = round_ms((prev + next) / 2.0);
                    cuts[i - 1].end = mid;
                    cuts[i].start = mid;
                }
            }
            let total: f64 = cuts.iter().map(|c| c.end - c.start).sum();
            let dead: f64 = cuts.iter().map(|c| overlap(&tl.dead, c.start, c.end)).sum();
            if total > 0.0 && dead / total > DEAD_WARN {
                warnings.push(format!("{:.0}% of it is dead air", dead / total * 100.0));
            }
            let checked = Checked {
                item: item.clone(),
                cuts,
                warnings,
                errors,
            };
            let out = checked.out_len();
            let mut checked = checked;
            if item.kind == Kind::Short {
                if out > SHORT_HARD_MAX_S {
                    checked
                        .errors
                        .push(format!("short is {out:.1} s, over {SHORT_HARD_MAX_S} s"));
                } else if out > f64::from(cfg.short_max_s) {
                    checked.warnings.push(format!(
                        "short is {out:.1} s, over short_max_s ({})",
                        cfg.short_max_s
                    ));
                }
            }
            checked
        })
        .collect()
}

pub struct Options {
    /// Only these ids; empty = all.
    pub ids: Vec<String>,
    pub dry_run: bool,
    pub force: bool,
    pub keys: KeysOverlay,
    pub captions: Captions,
    /// What the videos are made with, by the video that has its own timeline; "" is the
    /// project's, for all the others.
    pub made: std::collections::HashMap<String, Made>,
    /// The file wanted, and the part of the video; none: an MP4 of all of it by the settings.
    pub export: Option<export::Plan>,
}

#[derive(Clone, Default)]
pub struct Made {
    /// What the timeline's clips play, by clip id: laid over a video cut from a recording
    /// with its own picture.
    pub media: std::collections::HashMap<String, seq::Media>,
    /// The made video in the stretches the chosen videos cut from, in place of the whole
    /// of it (see [`seq::slices`]).
    pub slices: Option<seq::Slices>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Outcome {
    /// `--dry-run`: valid, not rendered.
    Valid,
    Rendered {
        duration_s: f64,
    },
    UpToDate,
    Failed(String),
}

/// `upload.txt`: what is typed in where the video is uploaded, each under its name, to copy
/// from. Notes and the reasons it was picked are the owner's own and stay out.
fn upload_text(item: &Item) -> String {
    let tags: Vec<&str> = item.tags.iter().map(|t| t.trim()).collect();
    let hashtags: Vec<String> = tags
        .iter()
        .map(|t| format!("#{}", t.replace([' ', '-'], "")))
        .collect();
    let parts = [
        ("Title", item.title.trim().to_owned()),
        ("Hook", item.hook.as_deref().unwrap_or("").trim().to_owned()),
        (
            "Description",
            item.description.as_deref().unwrap_or("").trim().to_owned(),
        ),
        ("Tags", tags.join(", ")),
        ("Hashtags", hashtags.join(" ")),
    ];
    parts
        .iter()
        .filter(|(_, text)| !text.is_empty())
        .map(|(name, text)| {
            format!(
                "{name}
{text}
"
            )
        })
        .collect::<Vec<_>>()
        .join(
            "
",
        )
}

/// `meta.json` of a rendered item.
#[derive(Debug, Serialize, Deserialize)]
pub struct Meta {
    pub item: Item,
    pub ranges: Vec<Cut>,
    pub outputs: Vec<String>,
    pub input_hash: String,
    pub keys_overlay: String,
    pub captions: String,
    pub commands: Vec<String>,
    pub expected_duration_s: f64,
    pub duration_s: f64,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub warnings: Vec<String>,
    /// The timeline that was laid over it (see [`seq::added`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timeline: Option<String>,
    /// What was asked of it; none: made by the settings.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub export: Option<export::Ask>,
    /// What packed the picture, as ffmpeg calls it.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub encoder: String,
}

/// Validates the suggestions and renders the selected items. A failing item does not stop
/// the others.
/// Stretches framed with layers of their own, as videos were once kept, become the video's
/// layers picked for those stretches: one list of layers, each in every stretch or in those
/// that name it. What each stretch shows stays as it was.
pub fn one_framing(list: &mut Suggestions) {
    for item in &mut list.items {
        let Some(v) = item.vertical.as_mut() else {
            continue;
        };
        if item.ranges.iter().all(|r| r.layers.is_empty()) {
            continue;
        }
        let bare = |l: &Layer| Layer {
            id: 0,
            picked: false,
            ..l.clone()
        };
        let mut next = v.layers.iter().map(|l| l.id).max().unwrap_or(0);
        // The video's own layers were in the stretches without layers of their own.
        for l in v.layers.iter_mut().filter(|l| !l.picked) {
            next += 1;
            (l.id, l.picked) = (next, true);
            for r in item.ranges.iter_mut().filter(|r| r.layers.is_empty()) {
                r.with.push(l.id);
            }
        }
        for r in item.ranges.iter_mut().filter(|r| !r.layers.is_empty()) {
            r.with.clear();
            for own in std::mem::take(&mut r.layers) {
                // The same as one the video has: that one, in this stretch too.
                let same = v.layers.iter().find(|l| bare(l) == bare(&own));
                let id = same.map(|l| l.id).unwrap_or_else(|| {
                    next += 1;
                    // Beside its namesake: a layer keeps its height in the stack.
                    let at = v.layers.iter().rposition(|l| l.name == own.name);
                    v.layers.insert(
                        at.map_or(v.layers.len(), |a| a + 1),
                        Layer {
                            id: next,
                            picked: true,
                            ..own
                        },
                    );
                    next
                });
                r.with.push(id);
            }
        }
        // No stretch names it any more.
        v.layers
            .retain(|l| !l.picked || item.ranges.iter().any(|r| r.with.contains(&l.id)));
        // In every stretch after all: no need to be picked.
        for l in &mut v.layers {
            if item.ranges.iter().all(|r| r.with.contains(&l.id)) {
                l.picked = false;
                for r in &mut item.ranges {
                    r.with.retain(|id| *id != l.id);
                }
            }
        }
    }
}

/// What a video made from the timeline goes on for past the recording's end.
fn added_end(ctx: &Ctx) -> f64 {
    let sound_only = ctx.master().is_ok_and(|m| m.width == 0);
    if sound_only {
        seq::load(&ctx.dir).map_or(0.0, |s| s.tail)
    } else {
        0.0
    }
}

/// Where each video with a timeline of its own can end at the latest.
fn ends(ctx: &Ctx, recorded: f64) -> std::collections::HashMap<String, f64> {
    let tail = |id: &str| Some(seq::load(&seq::films::place(&ctx.dir, id)).ok()?.tail);
    (seq::films::ids(&ctx.dir).into_iter())
        .filter_map(|id| Some((tail(&id)? + recorded, id)))
        .map(|(end, id)| (id, end))
        .collect()
}

/// The id of the full video.
pub const FULL: &str = "full";

/// The stretches the edit keeps of the recording, to the hundredth of a second: the ranges
/// of the full video. None before the project has lines.
pub fn full_plan(ctx: &Ctx) -> Option<Vec<edit::Seg>> {
    plan_at(ctx, &ctx.dir)
}

/// The same of the timeline at `place`.
pub fn plan_at(ctx: &Ctx, place: &Path) -> Option<Vec<edit::Seg>> {
    let cuts = edit::load(place).ok()?;
    // A video's own says what plays without the lines too: they only tell its pauses.
    let lines = read_json::<edit::Chunks>(&ctx.derived("chunks.json")).map(|c| c.chunks);
    let lines = match lines {
        // Not listened to yet. Where it was, and nothing is said, it plays as it is.
        Err(_) if !seq::films::own(place) && !ctx.derived("words.json").exists() => return None,
        lines => lines.unwrap_or_default(),
    };
    let hundredth = |t: f64| (t * 100.0).round() / 100.0;
    let length = edit::duration(ctx).ok()?;
    let mut plan = edit::plan(&cuts, &lines, length);
    for s in &mut plan {
        // Rounded, but never past the recording's end (507.7376 is not 507.74).
        (s.start, s.end) = (hundredth(s.start), hundredth(s.end).min(length));
    }
    plan.retain(|s| s.end - s.start >= 0.01);
    let tail = match seq::films::own(place) {
        true => seq::load(place).ok()?.tail,
        false => added_end(ctx),
    };
    Some(seq::with_tail(plan, hundredth(length), tail))
}

/// Puts the full video first in `list`: the recording as the edit leaves it, every stretch
/// the edit keeps a range taken as it is. Its looks and text are its own and stay as they
/// were kept; its ranges are always the edit's, so a cut in one is a cut in the other.
// ponytail: the edit's loudness is not in a video's export yet, only in the edit's own; carry it
// into `graph` when the full video is exported for good.
///
/// The stretches of a video with a timeline of its own are that one's, the same way.
pub fn with_full(ctx: &Ctx, list: &mut Suggestions) {
    for id in seq::films::ids(&ctx.dir) {
        if let Some(item) = list.items.iter_mut().find(|i| i.id == id)
            && let Some(plan) = plan_at(ctx, &seq::films::place(&ctx.dir, &id))
        {
            item.ranges = ranges(&plan, &item.ranges);
        }
    }
    let Some(plan) = full_plan(ctx) else { return };
    let was = list
        .items
        .iter()
        .position(|i| i.kind == Kind::Full)
        .map(|i| list.items.remove(i));
    let old = was.as_ref().map(|i| i.ranges.clone()).unwrap_or_default();
    let mut item = was.unwrap_or_else(|| {
        let title = ctx.session.meta.title_at_start.clone().unwrap_or_default();
        serde_json::from_value(serde_json::json!({
            "id": FULL, "kind": "full", "slug": FULL, "ranges": [],
            "title": if title.trim().is_empty() { "Full video" } else { title.trim() },
        }))
        .expect("an item")
    });
    item.ranges = ranges(&plan, &old);
    list.items.insert(0, item);
}

/// A plan as the stretches of a video, those of `old` keeping how they are framed.
fn ranges(plan: &[edit::Seg], old: &[Range]) -> Vec<Range> {
    plan.iter()
        .map(|s| {
            let mid = (s.start + s.end) / 2.0;
            let was = old.iter().find(|r| mid >= r.start && mid < r.end);
            Range {
                start: s.start,
                end: s.end,
                speed: s.speed,
                session: None,
                label: None,
                // A stretch framed on its own stays so while the edit still keeps its middle.
                layers: was.map(|r| r.layers.clone()).unwrap_or_default(),
                with: was.map(|r| r.with.clone()).unwrap_or_default(),
                exact_start: true,
                exact_end: true,
            }
        })
        .collect()
}

/// The videos as `ai/suggestions.json` has them, the full one and those with a timeline of their
/// own brought up to date, each checked.
fn listed(ctx: &Ctx) -> Result<(Vec<Checked>, Timeline)> {
    // Where no video was ever listed there is the full one all the same.
    let list = match ctx.dir.join(LIST) {
        path if path.exists() => read_json(&path)?,
        _ => Suggestions {
            schema_version: 1,
            session: ctx.session.name(),
            generated_by: None,
            generated_at: None,
            items: Vec::new(),
        },
    };
    these(ctx, list)
}

/// Where the videos are listed.
pub(crate) const LIST: &str = "ai/suggestions.json";

fn these(ctx: &Ctx, mut list: Suggestions) -> Result<(Vec<Checked>, Timeline)> {
    let path = ctx.dir.join(LIST);
    with_full(ctx, &mut list);
    one_framing(&mut list);
    if list.schema_version != 1 {
        return Err(format!(
            "{}: schema_version {} (expected 1)",
            path.display(),
            list.schema_version
        ));
    }
    let tl = Timeline::load(ctx)?;
    let all = check(&list, &ctx.session.name(), &tl, &ctx.config.render);
    Ok((all, tl))
}

/// Video `id`, checked; refused with what is wrong with it.
pub fn checked(ctx: &Ctx, id: &str) -> Result<Checked> {
    let all = listed(ctx)?.0;
    let c = all.into_iter().find(|c| c.item.id == id);
    let c = c.ok_or_else(|| match id {
        FULL => "The recording is not listened to yet: `aftercast post` does that".to_owned(),
        _ => format!("There is no video {id}"),
    })?;
    match c.errors.is_empty() {
        true => Ok(c),
        false => Err(c.errors.join("; ")),
    }
}

pub fn run(ctx: &mut Ctx, opts: &Options) -> Result<Vec<(Checked, Outcome)>> {
    if opts.export.is_none() && !ctx.dir.join(LIST).exists() {
        read_json::<Suggestions>(&ctx.dir.join(LIST))?; // says that it is missing
    }
    let (mut all, tl) = listed(ctx)?;
    if opts.export.is_none() && !ctx.derived("chunks.json").exists() {
        all.retain(|c| c.item.kind != Kind::Full); // only there to be asked for by name
    }
    if let Some(id) = (opts.ids.iter()).find(|id| !all.iter().any(|c| &c.item.id == *id)) {
        return Err(format!("no item {id} in ai/suggestions.json"));
    }
    let mut report = Vec::new();
    for checked in all {
        if !opts.ids.is_empty() && !opts.ids.contains(&checked.item.id) {
            continue;
        }
        let outcome = if !checked.errors.is_empty() {
            Outcome::Failed(checked.errors.join("; "))
        } else if opts.dry_run {
            Outcome::Valid
        } else {
            let place = place_of(ctx, &checked.item.id);
            ctx.at(place, |ctx| render(ctx, &checked, &tl, opts))
                .unwrap_or_else(Outcome::Failed)
        };
        report.push((checked, outcome));
    }
    Ok(report)
}

/// The ids of all videos, the full one's too.
pub fn listed_ids(ctx: &Ctx) -> Result<Vec<String>> {
    Ok(listed(ctx)?.0.into_iter().map(|c| c.item.id).collect())
}

/// The timeline video `id` is made with: its own when it has one, else the project's.
pub fn place_of(ctx: &Ctx, id: &str) -> PathBuf {
    let own = seq::films::place(&ctx.dir, id);
    if own.is_file() { own } else { ctx.dir.clone() }
}

/// The seconds of the recording the videos `ids` (empty: all) are cut from.
pub fn cuts(ctx: &mut Ctx, ids: &[String], plan: Option<&export::Plan>) -> Result<Vec<(f64, f64)>> {
    let all = listed(ctx)?.0;
    // Only the part an export is of.
    let part = |c: Checked| match plan {
        Some(p) => p.within(&c).unwrap_or(c),
        None => c,
    };
    Ok(all
        .into_iter()
        .filter(|c| c.errors.is_empty() && (ids.is_empty() || ids.contains(&c.item.id)))
        .map(part)
        .flat_map(|c| c.cuts.into_iter().map(|k| (k.start, k.end)))
        .collect())
}

/// What is in a folder of an export: what was written beside it, and the file.
pub fn exported_in(dir: &Path) -> Option<(Meta, PathBuf)> {
    let meta: Meta = read_json(&dir.join("meta.json")).ok()?;
    let file = dir.join(meta.outputs.first()?);
    file.exists().then_some((meta, file))
}

/// What was exported of a video last, from its folder and those of the presets in it: what was
/// written beside it, and the file. `whole`: not a part of it, a picture or its tracks.
pub fn exported(dir: &Path, whole: bool) -> Option<(Meta, PathBuf)> {
    let under = fs::read_dir(dir).into_iter().flatten().flatten();
    let under = under.map(|e| e.path()).filter(|p| p.is_dir());
    let of = |dir: PathBuf| {
        let path = dir.join("meta.json");
        let meta: Meta = read_json(&path).ok()?;
        let file = dir.join(meta.outputs.first()?);
        let part = (meta.export.as_ref())
            .is_some_and(|e| e.from.is_some() || e.to.is_some() || e.tracks || e.frame);
        let when = fs::metadata(path).and_then(|m| m.modified()).ok();
        (file.exists() && !(whole && part)).then_some((when, meta, file))
    };
    let all = std::iter::once(dir.to_owned()).chain(under).filter_map(of);
    let (_, meta, file) = all.max_by_key(|x| x.0)?;
    Some((meta, file))
}

/// `out/<kind>s/<id>_<slug>/` of an item.
pub fn out_dir(session_dir: &Path, item: &Item) -> PathBuf {
    session_dir
        .join("out")
        .join(format!("{}s", item.kind.name()))
        .join(format!("{}_{}", item.id, item.slug))
}

fn ffmpeg(
    ctx: &mut Ctx,
    dir: &Path,
    args: &[String],
    total: f64,
    commands: &mut Vec<String>,
) -> Result<()> {
    // The filters go in a file: layers that move make a graph longer than a command line may
    // be on Windows (32 767 characters), and then ffmpeg is not even started.
    // ponytail: `-/filter_complex` needs ffmpeg 7 or later; `-filter_complex_script` is the
    // way for older ones, if those must be supported.
    let mut args = args.to_vec();
    if let Some(i) = args.iter().position(|a| a == "-filter_complex") {
        write(&dir.join("graph.txt"), &args[i + 1])?;
        args[i] = "-/filter_complex".into();
        args[i + 1] = "graph.txt".into();
    }
    let args = &args[..];
    let mut cmd = Command::new("ffmpeg");
    cmd.args(args);
    commands.push(tool::command_line(&cmd));
    let args: Vec<OsString> = args.iter().map(OsString::from).collect();
    tool::ffmpeg_in(ctx, Some(dir), args, total).map(drop)
}

fn write(path: &Path, text: &str) -> Result<()> {
    fs::write(path, text).map_err(|e| format!("{}: {e}", path.display()))
}

#[cfg(test)]
mod tests;
