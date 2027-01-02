//! The stretches of a video and where each second of them lies in the recording.

use super::*;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Range {
    pub start: f64,
    pub end: f64,
    #[serde(default = "one")]
    pub speed: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    /// This stretch's own layers in an upright video, in place of the video's.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub layers: Vec<Layer>,
    /// The ids of the video's picked layers that show in this stretch.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub with: Vec<u32>,
    /// Its start was set by ear: used as it is, not moved to a word's edge nor padded.
    #[serde(default, skip_serializing_if = "is_false")]
    pub exact_start: bool,
    /// The same for its end.
    #[serde(default, skip_serializing_if = "is_false")]
    pub exact_end: bool,
}

pub(super) fn is_false(b: &bool) -> bool {
    !b
}

pub(super) fn yes() -> bool {
    true
}

pub(super) fn one() -> f64 {
    1.0
}

/// A range after snapping and padding, in master seconds.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Cut {
    pub start: f64,
    pub end: f64,
    pub speed: f64,
    /// The range as suggested.
    pub suggested: [f64; 2],
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
}

impl Cut {
    /// Length in the output.
    pub fn out_len(&self) -> f64 {
        (self.end - self.start) / self.speed
    }
}

/// What the renderer needs to know about the session's timeline.
pub struct Timeline {
    pub duration: f64,
    pub fps: f64,
    /// Every transcribed word, by start time.
    pub words: Vec<Word>,
    pub redacted: Vec<(f64, f64)>,
    pub dead: Vec<(f64, f64)>,
    /// Where each video with a timeline of its own can end at the latest.
    pub ends: std::collections::HashMap<String, f64>,
    /// The captions that are clips, by the video whose timeline they are on, `full` for the
    /// project's own. A video is not in it where they are made from the words.
    pub own: std::collections::HashMap<String, Vec<subs::Own>>,
    /// Who speaks, by the number a word has.
    pub people: Vec<ac_post::Person>,
    /// The words in the other languages there are, by their codes.
    pub langs: std::collections::BTreeMap<String, Vec<Word>>,
}

/// What the tracks for words hold, of every timeline that has one: of several the first that is
/// on, and nothing where none is.
fn own_captions(ctx: &Ctx) -> std::collections::HashMap<String, Vec<subs::Own>> {
    let all = seq::films::ids(&ctx.dir).into_iter();
    let all = all.map(|id| (seq::films::place(&ctx.dir, &id), id));
    let all = std::iter::once((ctx.dir.clone(), FULL.to_owned())).chain(all);
    all.filter_map(|(place, id)| Some((id, seq::load(&place).ok()?.captions()?)))
        .collect()
}

impl Timeline {
    pub fn load(ctx: &Ctx) -> Result<Self> {
        let master = ctx.master()?;
        let path = ctx.derived("segments.json");
        // A project with its lines may have none: nothing was found in it to leave out.
        let none = !path.exists() && ctx.derived("chunks.json").exists();
        let segments: Segments = match none {
            true => serde_json::from_str(r#"{"totals":{},"segments":[]}"#).expect("a list"),
            false => read_json(&path).map_err(|e| format!("{e} (run aftercast post first)"))?,
        };
        let of = |kind| {
            segments
                .segments
                .iter()
                .filter(|s| s.kind == kind)
                .map(|s| (s.start, s.end))
                .collect()
        };
        let said = read_json::<Words>(&ctx.derived("words.json")).ok();
        let people = said.as_ref().map_or(Vec::new(), |w| w.people.clone());
        let mut words: Vec<Word> = (said.into_iter().flat_map(|w| w.segments))
            .flat_map(|s| {
                let of = move |w| Word {
                    who: s.who,
                    sound: s.sound,
                    ..w
                };
                s.words.into_iter().map(of)
            })
            .collect();
        words.sort_by(|a, b| a.start.total_cmp(&b.start));
        Ok(Self {
            duration: master.duration_s + added_end(ctx),
            fps: master.fps,
            words,
            redacted: of(SegmentKind::Redacted),
            dead: of(SegmentKind::Dead),
            ends: ends(ctx, master.duration_s),
            own: own_captions(ctx),
            people,
            langs: languages::words(ctx),
        })
    }

    /// The captions of a video, at most `at_once` words in each: its own clips, or those of the
    /// whole video, else made from the words.
    pub fn captions(&self, c: &Checked, at_once: Option<u8>) -> Vec<subs::Caption> {
        let own = self.own.get(&c.item.id).or_else(|| self.own.get(FULL));
        // In another language they are its words, whatever clips there are.
        let other = (c.item.caption_lang.as_ref()).and_then(|code| self.langs.get(code));
        let mut all = match other {
            Some(words) => subs::captions(words, &c.cuts, at_once, None),
            None => subs::captions(&self.words, &c.cuts, at_once, own.map(Vec::as_slice)),
        };
        if c.item.caption_who == Some(CaptionWho::Names) {
            subs::named(&mut all, &self.people);
        }
        if c.item.caption_who != Some(CaptionWho::Colours) {
            all.iter_mut().for_each(|c| c.who = None);
        }
        all
    }

    /// Snaps `r` to the nearest word edges within [`SNAP_S`], then pads it. Padding stops
    /// at the master's ends and at redacted segments.
    pub(super) fn cut(&self, r: &Range, cfg: &config::Render) -> Cut {
        let snap = |t: f64, edge: fn(&Word) -> f64| {
            self.words
                .iter()
                .map(edge)
                .filter(|e| (e - t).abs() <= SNAP_S)
                .min_by(|a, b| (a - t).abs().total_cmp(&(b - t).abs()))
                .unwrap_or(t)
        };
        let start = snap(r.start, |w| w.start);
        let end = snap(r.end, |w| w.end);
        let lo = self
            .redacted
            .iter()
            .map(|&(_, e)| e)
            .filter(|&e| e <= start)
            .fold(0.0, f64::max);
        let hi = self
            .redacted
            .iter()
            .map(|&(s, _)| s)
            .filter(|&s| s >= end)
            .fold(self.duration, f64::min);
        // The padding is breath around the words, never a piece of the word before or
        // after: one cut out of the middle of a sentence stays out.
        let lo = self
            .words
            .iter()
            .map(|w| w.end)
            .filter(|&e| e <= start + 0.001)
            .fold(lo, f64::max);
        let hi = self
            .words
            .iter()
            .map(|w| w.start)
            .filter(|&s| s >= end - 0.001)
            .fold(hi, f64::min);
        // An edge set by ear is where the sound was heard to end: a word's times are only
        // near it.
        let from = if r.exact_start {
            r.start
        } else {
            (start - f64::from(cfg.pad_start_ms) / 1000.0).max(lo)
        };
        let to = if r.exact_end {
            r.end
        } else {
            (end + f64::from(cfg.pad_end_ms) / 1000.0).min(hi)
        };
        Cut {
            start: round_ms(from),
            end: round_ms(to),
            speed: r.speed,
            suggested: [r.start, r.end],
            label: r.label.clone(),
        }
    }
}

pub(crate) fn round_ms(s: f64) -> f64 {
    (s * 1000.0).round() / 1000.0
}
