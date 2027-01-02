//! What may be wrong with a video before anybody else sees it: what its timeline says at once,
//! and what is seen and heard when it is made small and looked through once.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::*;
use crate::seq::{Media, Sequence, TrackKind};

/// Something that may be wrong, where, and a way to put it right.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Fault {
    /// The same for the same fault, whatever is cut before it.
    pub key: String,
    /// `black`, `still`, `silent`, `loud`, `flash`, `missing`, `empty`, `fast`, `edge`, `spell`
    /// or `secret`.
    pub kind: String,
    /// Seconds of the video, and of the recording.
    pub at: f64,
    pub end: f64,
    pub rec: [f64; 2],
    pub words: String,
    /// It asks before it is exported.
    pub serious: bool,
    /// `{label, cut | do | panel}`: what puts it right, for the page to send.
    #[serde(default, skip_serializing_if = "Value::is_null")]
    pub fix: Value,
}

/// What was seen of the video made small, and what the edit was then.
#[derive(Debug, Serialize, Deserialize)]
struct Seen {
    of: String,
    faults: Vec<Fault>,
}

const SEEN: &str = "check.json";
/// What the owner said is meant, by key.
const MEANT: &str = "meant.json";

/// The seconds of a video, one way and the other.
struct Clock {
    plan: Vec<edit::Seg>,
    recorded: f64,
}

impl Clock {
    fn of(ctx: &mut Ctx) -> Result<Self> {
        Ok(Self {
            plan: edit::plan_for(ctx)?,
            recorded: edit::duration(ctx)?,
        })
    }

    fn bench(&self) -> seq::ops::Bench<'_> {
        seq::ops::Bench {
            plan: &self.plan,
            recorded: self.recorded,
            source: &|_| None,
        }
    }

    /// A fault from `a` to `b`, seconds of the recording.
    fn rec(&self, kind: &str, [a, b]: [f64; 2], words: String) -> Fault {
        let edit = |t| round_ms(self.bench().edit(t));
        Fault {
            key: format!("{kind}:{a:.1}"),
            kind: kind.into(),
            at: edit(a),
            end: edit(b),
            rec: [round_ms(a), round_ms(b)],
            words,
            serious: false,
            fix: Value::Null,
        }
    }

    /// The same by seconds of the video.
    fn video(&self, kind: &str, [a, b]: [f64; 2], words: String) -> Fault {
        let rec = |e| self.bench().rec(e);
        // The very end of a stretch is that stretch's, not the next one's beginning.
        self.rec(kind, [rec(a), rec((b - 0.001).max(a))], words)
    }

    fn plays(&self, t: f64) -> bool {
        self.plan.iter().any(|s| t >= s.start && t < s.end)
    }
}

/// All there is to say of the video worked on, in order, without what is meant. `found`: the
/// files of its clips that are there. And whether it was looked through as it is now.
pub fn faults(ctx: &mut Ctx, found: &HashMap<String, Media>) -> Result<(Vec<Fault>, bool)> {
    let clock = Clock::of(ctx)?;
    let s = seq::load(&ctx.place)?;
    let mut all = of_timeline(&s, &clock, found);
    all.extend(of_words(ctx, &clock));
    all.extend(on_screen(ctx, &clock));
    let seen: Option<Seen> = read_json(&ctx.made(SEEN)).ok();
    let now = stamp(ctx, &s);
    let whole = seen.as_ref().is_some_and(|k| k.of == now);
    all.extend(seen.into_iter().flat_map(|k| k.faults));
    let meant: Vec<String> = read_json(&ctx.place.join("ai").join(MEANT)).unwrap_or_default();
    all.retain(|f| !meant.contains(&f.key));
    all.sort_by(|a, b| a.at.total_cmp(&b.at));
    Ok((all, whole))
}

/// What the picture and the sound of the video are made of.
fn stamp(ctx: &Ctx, s: &Sequence) -> String {
    let cuts = edit::load(&ctx.place).ok().map(|c| json!(c));
    let of = json!([s.plain(), cuts, ctx.master().ok().map(|m| m.duration_s)]);
    seq::hash(&of.to_string())
}

/// It is meant: not said again.
pub fn mean(ctx: &Ctx, key: &str) -> Result<()> {
    let path = ctx.place.join("ai").join(MEANT);
    let mut all: Vec<String> = read_json(&path).unwrap_or_default();
    if !all.iter().any(|k| k == key) {
        all.push(key.to_owned());
    }
    fs::create_dir_all(ctx.place.join("ai")).map_err(|e| e.to_string())?;
    write_json(&path, &all)
}

fn of_timeline(s: &Sequence, clock: &Clock, found: &HashMap<String, Media>) -> Vec<Fault> {
    let mut out = Vec::new();
    for c in &s.clips {
        let Some(t) = s.tracks.iter().find(|t| t.id == c.track && !t.off) else {
            continue;
        };
        let span = [c.start, c.end];
        let named = |kind: &str, words: String| Fault {
            key: format!("{kind}:{}", c.id),
            ..clock.rec(kind, span, words)
        };
        if (c.file.is_some() || c.asset.is_some()) && !found.contains_key(&c.id) {
            let name = (c.file.as_deref()).and_then(|f| Path::new(f).file_name());
            let name = name.map_or("A file of the library".into(), |n| n.to_string_lossy());
            out.push(Fault {
                serious: true,
                fix: json!({ "label": "Choose another", "swap": c.id }),
                ..named("missing", format!("{name} is not there any more"))
            });
        }
        let text = c.text.trim();
        if t.kind == TrackKind::Words && text.is_empty() && c.line.is_none() {
            out.push(Fault {
                fix: json!({ "label": "Take it away", "do": { "do": "remove", "ids": [c.id] } }),
                ..named("empty", "A caption says nothing".into())
            });
        }
        if t.kind == TrackKind::Video
            && !text.is_empty()
            && let Some([x, y, w, h]) = c.place
            && (x < -0.002 || y < -0.002 || x + w > 1.002 || y + h.max(0.02) > 1.002)
        {
            let inside = |at: f64, len: f64| at.clamp(0.0, (1.0 - len).max(0.0));
            let w = w.min(1.0);
            let to = [inside(x, w), inside(y, h.max(0.1)), w, h].map(round_ms);
            let set = json!({ "do": "set", "id": c.id, "set": { "place": to } });
            out.push(Fault {
                serious: true,
                fix: json!({ "label": "Bring it in", "do": set }),
                ..named("edge", format!("\"{}\" goes over the edge", short(text)))
            });
        }
    }
    out
}

fn short(text: &str) -> String {
    let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    match line.char_indices().nth(40) {
        Some((i, _)) => format!("{}...", line[..i].trim_end()),
        None => line,
    }
}

/// Captions nobody can read in time, and words that look misspelled.
fn of_words(ctx: &Ctx, clock: &Clock) -> Vec<Fault> {
    let mut out = Vec::new();
    let full = ctx.film().unwrap_or(FULL);
    let shown = checked(ctx, full).is_ok_and(|c| c.item.captions);
    if shown {
        let quick = reading::captions(ctx).unwrap_or_default();
        for c in quick.iter().filter(|c| c.level == 2) {
            let words = format!("\"{}\" is too quick to read", short(&c.text));
            out.push(Fault {
                fix: json!({ "label": "Look at it", "panel": "review" }),
                ..clock.rec("fast", [c.at, c.end], words)
            });
        }
    }
    let Ok(lines) = read_json::<edit::Chunks>(&ctx.derived("chunks.json")) else {
        return out;
    };
    let found = spell::view(&ctx.dir, &lines.chunks);
    for f in found["found"].as_array().into_iter().flatten() {
        let (Some(t), Some(w)) = (f["s"].as_f64(), f["word"].as_str()) else {
            continue;
        };
        if clock.plays(t) && f["to"].is_null() {
            out.push(Fault {
                fix: json!({ "label": "Spelling", "panel": "spelling" }),
                ..clock.rec("spell", [t, t + 0.5], format!("\"{w}\" may be misspelled"))
            });
        }
    }
    out
}

/// What a viewer should not read: keys and passwords that were found on the screen after the
/// recording, and addresses.
fn on_screen(ctx: &Ctx, clock: &Clock) -> Vec<Fault> {
    let mut out: Vec<Fault> = Vec::new();
    let hits: Vec<Value> = read_json(&ctx.derived("secrets.json")).unwrap_or_default();
    let mut say = |t: f64, to: f64, words: &str, serious: bool| {
        // The same one for a while is one.
        if !clock.plays(t) || out.iter().any(|f| t < f.rec[1] + 15.0 && t >= f.rec[0]) {
            return;
        }
        out.push(Fault {
            serious,
            fix: json!({ "label": "Cut it", "cut": [t, to] }),
            ..clock.rec("secret", [t, to], words.into())
        });
    };
    for h in hits
        .iter()
        .filter(|h| matches!(h["source"].as_str(), Some("ocr" | "shell")))
    {
        let t = h["t"].as_f64().unwrap_or_default();
        say(t, t + 5.0, "A key or a password may be on the screen", true);
    }
    let frames: Value = read_json(&ctx.derived("frames.json")).unwrap_or_default();
    for f in frames["frames"].as_array().into_iter().flatten() {
        let t = f["t"].as_f64().unwrap_or_default();
        if f["ocr"].as_str().is_some_and(address) {
            say(
                t,
                t + 5.0,
                "An e-mail address can be read on the screen",
                false,
            );
        }
    }
    out
}

/// Whether a text has an e-mail address in it.
fn address(text: &str) -> bool {
    text.split_whitespace().any(|w| {
        let w = w.trim_matches(|c: char| !c.is_alphanumeric());
        w.split_once('@').is_some_and(|(name, at)| {
            let end = at.rsplit_once('.').map_or("", |x| x.1);
            !name.is_empty() && end.len() >= 2 && end.chars().all(|c| c.is_ascii_alphabetic())
        })
    })
}

/// The preset the video is made small by, to look through.
pub(crate) const SMALL: &str = "name = \"check\"\nfile = \"mkv\"\npicture = \"h264\"\n\
    quality = 30\nsize = 360\nsound = \"flac\"\n";
/// The same where there is no picture.
pub(crate) const HEARD: &str = "name = \"check\"\nfile = \"flac\"\nsound = \"flac\"\n";

const PICTURE: &str = "[0:v]split=3[a][b][c];\
    [a]blackdetect=d=0.7:pix_th=0.08:pic_th=0.99[x];\
    [b]freezedetect=n=-50dB:d=10[y];\
    [c]photosensitivity=bypass=1,\
    metadata=print:key=lavfi.photosensitivity.badness:file=flash.txt[z];";
const SOUND: &str = "[0:a]asplit[d][e];\
    [d]silencedetect=noise=-50dB:d=3[u];\
    [e]ebur128=metadata=1:framelog=quiet,ametadata=print:key=lavfi.r128.M:file=loud.txt[w]";

/// Looks through `film`, the video of this place made by [`SMALL`], and keeps what it finds.
pub fn watch(ctx: &mut Ctx, film: &Path) -> Result<()> {
    let clock = Clock::of(ctx)?;
    let s = seq::load(&ctx.place)?;
    let of = stamp(ctx, &s);
    let length = clock.bench().length(&s);
    let dir = film.parent().unwrap_or(&ctx.dir).to_owned();
    ctx.begin_task("check", ctx.derived("logs/check.log"));
    let pictured = film.extension().is_some_and(|e| e == "mkv");
    let (seen, outs): (&str, &[&str]) = match pictured {
        true => (PICTURE, &["[x]", "[y]", "[z]", "[u]", "[w]"]),
        false => ("", &["[u]", "[w]"]),
    };
    let name = film.file_name().unwrap_or_default();
    let mut args: Vec<OsString> = ["-i".into(), name.into(), "-filter_complex".into()].into();
    args.push(format!("{seen}{SOUND}").into());
    for out in outs {
        args.extend(["-map", *out, "-f", "null", "-"].map(OsString::from));
    }
    let said = tool::ffmpeg_in(ctx, Some(&dir), args, length);
    ctx.end();
    let said = said?;
    let text = |name: &str| fs::read_to_string(dir.join(name)).unwrap_or_default();
    let faults = heard_and_seen(&said, &text("flash.txt"), &text("loud.txt"), length, |t| {
        // A picture on the timeline is meant to stand still.
        let pictures = |c: &&seq::Clip| {
            let t = s.tracks.iter().find(|t| t.id == c.track);
            t.is_some_and(|t| t.kind == TrackKind::Video) && c.text.is_empty()
        };
        let b = clock.bench();
        let on = s.clips.iter().filter(pictures);
        on.into_iter()
            .any(|c| t >= b.edit(c.start) && t < b.edit(c.end))
    });
    let faults = faults.into_iter().map(|(kind, span, words, serious)| {
        let f = clock.video(kind, span, words);
        // What is silent or dark goes; what is loud or flashes, the owner works on.
        let cut = matches!(kind, "black" | "still" | "silent") && f.rec[1] <= clock.recorded;
        Fault {
            serious,
            fix: match cut {
                true => json!({ "label": "Cut it", "cut": f.rec }),
                false => serde_json::Value::Null,
            },
            ..f
        }
    });
    let seen = Seen {
        of,
        faults: faults.collect(),
    };
    write_json(&ctx.made(SEEN), &seen)
}

type Raw = (&'static str, [f64; 2], String, bool);

/// What ffmpeg said of a film `length` long, as faults by its own seconds. `held`: whether a
/// picture of the timeline is shown there.
fn heard_and_seen(
    said: &str,
    flash: &str,
    loud: &str,
    length: f64,
    held: impl Fn(f64) -> bool,
) -> Vec<Raw> {
    let mut out: Vec<Raw> = Vec::new();
    let after = |l: &str, key: &str| -> Option<f64> {
        let rest = l.split_once(key)?.1.trim_start();
        rest.split(|c: char| c.is_whitespace()).next()?.parse().ok()
    };
    let secs = |[a, b]: [f64; 2]| format!("{:.0} seconds", (b - a).max(1.0));
    let (mut still, mut quiet) = (None, None);
    let ends = |s: [f64; 2]| {
        let still = format!("The picture stands still for {}", secs(s));
        ("still", s, still, false)
    };
    let silent = |s: [f64; 2]| {
        let words = format!("Nothing is heard for {}", secs(s));
        ("silent", s, words, s[1] - s[0] > 10.0)
    };
    for l in said.lines() {
        if let (Some(a), Some(b)) = (after(l, "black_start:"), after(l, "black_end:")) {
            // A fade at the beginning or the end is not one.
            let fade = b - a < 2.0 && (a < 0.1 || b > length - 0.2);
            if !fade {
                let words = format!("The picture is black for {}", secs([a, b]));
                out.push(("black", [a, b], words, b - a > 1.0));
            }
        } else if let Some(t) = after(l, "freeze_start:") {
            still = Some(t);
        } else if let (Some(a), Some(b)) = (still, after(l, "freeze_end:")) {
            out.push(ends([a, b]));
            still = None;
        } else if let Some(t) = after(l, "silence_start:") {
            quiet = Some(t);
        } else if let (Some(a), Some(b)) = (quiet, after(l, "silence_end:")) {
            out.push(silent([a, b]));
            quiet = None;
        }
    }
    out.extend(still.map(|a| ends([a, length])));
    out.extend(
        quiet
            .filter(|a| length - a > 3.0)
            .map(|a| silent([a, length])),
    );
    let black: Vec<[f64; 2]> = out.iter().filter(|f| f.0 == "black").map(|f| f.1).collect();
    let dark = |t: f64| black.iter().any(|b| t >= b[0] - 0.1 && t < b[1]);
    out.retain(|f| f.0 != "still" || !(held((f.1[0] + f.1[1]) / 2.0) || dark(f.1[0])));

    // Frames by frames: the time, then its number.
    let numbers = |text: &str| -> Vec<(f64, f64)> {
        let mut at = 0.0;
        let mut out = Vec::new();
        for l in text.lines() {
            match after(l, "pts_time:") {
                Some(t) => at = t,
                None => out.extend(
                    l.split_once('=')
                        .and_then(|x| Some((at, x.1.parse().ok()?))),
                ),
            }
        }
        out
    };
    let runs = |all: &[(f64, f64)], over: &dyn Fn(f64) -> bool, gap: f64| {
        let mut runs: Vec<[f64; 2]> = Vec::new();
        for (t, _) in all.iter().filter(|x| over(x.1)) {
            match runs.last_mut().filter(|r| t - r[1] < gap) {
                Some(r) => r[1] = *t,
                None => runs.push([*t, *t]),
            }
        }
        runs
    };
    // 1 is where ffmpeg would act: a hard cut. Three flashes a second are about 9.
    for r in runs(&numbers(flash), &|v| v > 6.0, 1.0) {
        if r[1] - r[0] >= 0.3 {
            let words = "It flashes: that can hurt some viewers".to_owned();
            out.push(("flash", r, words, true));
        }
    }
    let loud = numbers(loud); // of the last 0.4 seconds, each tenth
    let mut heard: Vec<f64> = loud.iter().map(|x| x.1).filter(|v| *v > -45.0).collect();
    heard.sort_by(f64::total_cmp);
    if let Some(usual) = heard.get(heard.len() / 2).copied() {
        for r in runs(&loud, &|v| v > usual + 8.0 && v > -24.0, 1.0) {
            let from = (r[0] - 0.3).max(0.0);
            if r[1] - from < 1.0 {
                continue; // a clap, a laugh
            }
            let words = "This is much louder than the rest".to_owned();
            out.push(("loud", [from, r[1]], words, false));
        }
    }
    out
}

#[cfg(test)]
mod tests;
