//! `captions.srt` and `keys.ass` for a rendered item, in output time.

use std::fmt::Write;

use ac_capture::keys::KeyRecord;
use ac_core::config::Overlay;
use ac_post::Word;

use crate::{Corner, Cut, Highlight, KeysSkin, MUTE_ABOVE, Place, Skin, round_ms};

/// How long a shortcut chip stays, and how many stack up.
const CHIP_S: f64 = 1.2;
const CHIP_SLOTS: usize = 3;
/// The same chip again within this long after it ends extends it instead of stacking.
const REPEAT_S: f64 = 0.3;
/// Typing fades after this much idle time and starts over.
const IDLE_S: f64 = 1.5;
/// Typed characters shown.
const TYPED: usize = 24;

pub use ac_post::subtitles::{Cue, srt};

/// Words inside the cuts, in output time. Muted (fast) cuts have none. A word is in the cut
/// its middle is in, and only in that one: the times of a word are near the sound, so an edge
/// set by ear often falls a little inside the word it keeps.
fn out_words<'a>(words: &'a [Word], cuts: &[Cut]) -> Vec<(usize, f64, f64, &'a Word)> {
    let mut out = Vec::new();
    let mut off = 0.0;
    for (i, cut) in cuts.iter().enumerate() {
        if cut.speed <= MUTE_ABOVE && !crate::edit::waits(cut.speed) {
            for w in words.iter().filter(|w| {
                ((w.start + w.end) / 2.0 >= cut.start) && (w.start + w.end) / 2.0 < cut.end
            }) {
                let at =
                    |t: f64| round_ms(off + (t.clamp(cut.start, cut.end) - cut.start) / cut.speed);
                out.push((i, at(w.start), at(w.end), w));
            }
        }
        off += cut.out_len();
    }
    out
}

/// When each word is said in the video, and the word.
pub fn said(words: &[Word], cuts: &[Cut]) -> Vec<(f64, String)> {
    out_words(words, cuts)
        .into_iter()
        .map(|(_, start, _, w)| (start, w.w.clone()))
        .collect()
}

/// Captions in output time (see `ac_post::subtitles`); a cut never shares a caption with
/// another. `at_once`: at most so many words in one.
pub fn captions(words: &[Word], cuts: &[Cut], at_once: Option<u8>) -> Vec<Cue> {
    let most = usize::from(at_once.unwrap_or(0).max(u8::from(at_once.is_some())));
    let (mut cut_was, mut said, mut group) = (usize::MAX, 0, 0);
    let timed: Vec<ac_post::subtitles::Timed> = out_words(words, cuts)
        .into_iter()
        .map(|(cut, start, end, w)| {
            if cut != cut_was || (most > 0 && said == most) {
                (cut_was, said, group) = (cut, 0, group + 1);
            }
            said += 1;
            ac_post::subtitles::Timed {
                group,
                start,
                end,
                text: &w.w,
            }
        })
        .collect();
    ac_post::subtitles::cues(&timed)
}

/// `captions.ass`: the captions as they are burned in, `at_once` words together, in the
/// look `(skin, highlight, place)`. Sizes are of a frame 288 high, as ffmpeg has them for an .srt. The editor's
/// preview draws the same looks: keep `.cap` in its `app.css` in step. `None` without words.
pub fn captions_ass(
    words: &[Word],
    cuts: &[Cut],
    font: &str,
    upright: bool,
    at_once: Option<u8>,
    (skin, highlight, place): (Skin, Option<Highlight>, Place),
) -> Option<String> {
    let cues = captions(words, cuts, at_once);
    if cues.is_empty() {
        return None;
    }
    // An upright frame is narrow: smaller letters, and clear of the phone's own buttons.
    let (small, big, up) = if upright { (10, 14, 66) } else { (16, 24, 28) };
    let (size, bold, boxed, colour, edge, margin) = match skin {
        Skin::Plain => (small, 0, false, "&H00FFFFFF", "&H00000000", 10),
        Skin::Box => (small, 0, true, "&H00FFFFFF", "&H90000000", 10),
        Skin::Big | Skin::Words => (big, 1, false, "&H00FFFFFF", "&H00000000", up),
        Skin::Yellow => (big, 1, false, "&H0000E6FF", "&H00000000", up),
    };
    // The edge grows with the letters, as the preview's does. Boxed is one box behind the
    // whole caption (libass's border style 4, its room the shadow's depth): style 3 gives
    // every line and every run of a colour a box of its own, which show where they overlap.
    let (border, outline, shadow) = if boxed {
        (4, 0.0, 3.0)
    } else {
        (1, f64::from(size) * 0.07, 0.0)
    };
    let align = match place {
        Place::Bottom => 2,
        Place::Middle => 5,
        Place::Top => 8,
    };
    // Yellow on yellow would not show.
    let lit = if skin == Skin::Yellow {
        "&HFFFFFF&"
    } else {
        "&H00E6FF&"
    };
    let on = highlight
        .or((skin == Skin::Words).then_some(Highlight::Colour))
        .map(|h| match h {
            Highlight::Colour => format!("{{\\c{lit}}}"),
            Highlight::Box => format!("{{\\c&H000000&\\3c{lit}\\3a&H00&\\bord3}}"),
            Highlight::Pop => "{\\fscx118\\fscy118}".to_owned(),
            Highlight::Underline => "{\\u1}".to_owned(),
        });
    let mut out = format!(
        "[Script Info]\nScriptType: v4.00+\nPlayResX: 384\nPlayResY: 288\nWrapStyle: 0\nScaledBorderAndShadow: yes\n\n\
         [V4+ Styles]\n\
         Format: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding\n\
         Style: Cap,{font},{size},{colour},{colour},{edge},{edge},{bold},0,0,0,100,100,0,0,{border},{outline:.2},{shadow},{align},16,16,{margin},1\n\n\
         [Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\n"
    );
    let mut line = |start: f64, end: f64, text: &str| {
        let _ = writeln!(
            out,
            "Dialogue: 0,{},{},Cap,,0,0,0,,{text}",
            ass_time(start),
            ass_time(end)
        );
    };
    let said = out_words(words, cuts);
    for cue in &cues {
        let Some(on) = &on else {
            line(cue.start, cue.end, &escape(&cue.text).replace('\n', "\\N"));
            continue;
        };
        // A line for each word of the caption, that word standing out.
        let ws: Vec<_> = said
            .iter()
            .filter(|w| w.1 >= cue.start - 0.0005 && w.1 < cue.end)
            .collect();
        for (i, w) in ws.iter().enumerate() {
            let text: Vec<String> = ws
                .iter()
                .enumerate()
                .map(|(j, x)| {
                    let word = escape(&x.3.w);
                    if j == i {
                        format!("{on}{word}{{\\r}}")
                    } else {
                        word
                    }
                })
                .collect();
            line(
                if i == 0 { cue.start } else { w.1 },
                ws.get(i + 1).map_or(cue.end, |n| n.1),
                &text.join(" "),
            );
        }
    }
    Some(out)
}

/// Thumbnail time: the most confidently heard word in the first 3 s, else 1 s in.
// ponytail: word confidence stands in for loudness; measure audio energy if thumbs pick
// dull frames.
pub fn thumb_time(words: &[Word], cuts: &[Cut], total: f64) -> f64 {
    out_words(words, cuts)
        .into_iter()
        .filter(|(_, start, _, _)| *start < 3.0)
        .max_by(|a, b| a.3.p.unwrap_or(0.0).total_cmp(&b.3.p.unwrap_or(0.0)))
        .map_or(1.0_f64.min(total / 2.0), |(_, s, e, _)| (s + e) / 2.0)
}

/// One line of the keys overlay, in output time. Slots count from the edge: the typing
/// line is slot 0, and shortcut chips take the slots next to the edge that are free.
#[derive(Debug, Clone, serde::Serialize)]
pub struct Line {
    pub start: f64,
    pub end: f64,
    pub style: &'static str,
    pub slot: usize,
    pub fade: bool,
    pub text: String,
}

/// The lines of the keys overlay for these cuts. `keys` are master times, sorted.
pub fn keys_lines(keys: &[(f64, KeyRecord)], cuts: &[Cut]) -> Vec<Line> {
    let mut lines: Vec<Line> = Vec::new();
    let mut off = 0.0;
    for cut in cuts {
        let end = off + cut.out_len();
        let inside: Vec<(f64, &KeyRecord)> = keys
            .iter()
            .filter(|(t, _)| *t >= cut.start && *t < cut.end)
            .map(|(t, k)| (off + (t - cut.start) / cut.speed, k))
            .collect();
        let from = lines.len();
        typing(&inside, end, &mut lines);
        chips(&inside, end, &mut lines, from);
        off = end;
    }
    lines
}

/// `keys.ass`: shortcuts as chips stacked from a corner, typing as one line of the last
/// characters at that corner. `keys` are master times, sorted. `None` when nothing was
/// typed in the cuts.
pub fn keys_ass(
    keys: &[(f64, KeyRecord)],
    cuts: &[Cut],
    theme: &Overlay,
    (w, h): (u32, u32),
    skin: KeysSkin,
    place: Corner,
) -> Option<String> {
    let lines = keys_lines(keys, cuts);
    if lines.is_empty() {
        return None;
    }
    let larger = if skin == KeysSkin::Big { 1.4 } else { 1.0 };
    let size = (f64::from(h) * 0.045 * larger).round().max(8.0);
    let pad = (size * 0.3).round();
    let margin_l = (f64::from(w) * 0.025).round();
    let margin_v = (f64::from(h) * 0.04).round();
    let row = (size * 1.7).round();
    let (fg, bg, accent) = (color(&theme.fg), color(&theme.bg), color(&theme.accent));
    let font = &theme.font_mono;
    let align = match place {
        Corner::BottomLeft => 1,
        Corner::Bottom => 2,
        Corner::BottomRight => 3,
        Corner::TopLeft => 7,
        Corner::Top => 8,
        Corner::TopRight => 9,
        Corner::Left => 4,
        Corner::Middle => 5,
        Corner::Right => 6,
    };
    // Half way up, a line has no margin to stand on: each is put at its own spot, the
    // typing line in the middle and the shortcuts above it.
    let spot = match place {
        Corner::Left => Some(margin_l),
        Corner::Middle => Some(f64::from(w) / 2.0),
        Corner::Right => Some(f64::from(w) - margin_l),
        _ => None,
    };
    // Boxed: letters on a box, a shortcut's box in the accent. Plain: outlined letters, a
    // shortcut's in the accent.
    let (typing, chip) = if skin == KeysSkin::Plain {
        let edge = (size * 0.09).round().max(1.0);
        (
            format!("{fg},{fg},&H00000000,&H00000000,1,0,0,0,100,100,0,0,1,{edge},0"),
            format!("{accent},{accent},&H00000000,&H00000000,1,0,0,0,100,100,0,0,1,{edge},0"),
        )
    } else {
        (
            format!("{fg},{fg},{bg},{bg},0,0,0,0,100,100,0,0,3,{pad},0"),
            format!("{fg},{fg},{accent},{accent},1,0,0,0,100,100,0,0,3,{pad},0"),
        )
    };
    let mut out = format!(
        "[Script Info]\nScriptType: v4.00+\nPlayResX: {w}\nPlayResY: {h}\nWrapStyle: 2\nScaledBorderAndShadow: yes\n\n\
         [V4+ Styles]\n\
         Format: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding\n\
         Style: Typing,{font},{size},{typing},{align},{margin_l},{margin_l},{margin_v},1\n\
         Style: Chip,{font},{size},{chip},{align},{margin_l},{margin_l},{margin_v},1\n\n\
         [Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\n"
    );
    for l in &lines {
        let v = margin_v + row * (l.slot as f64);
        let fade = if l.fade { "{\\fad(0,250)}" } else { "" };
        let at = spot.map_or(String::new(), |x| {
            format!(
                "{{\\pos({x},{})}}",
                f64::from(h) / 2.0 - row * (l.slot as f64)
            )
        });
        let _ = writeln!(
            out,
            "Dialogue: 0,{},{},{},,0,0,{v},,{at}{fade}{}",
            ass_time(l.start),
            ass_time(l.end),
            l.style,
            escape(&l.text)
        );
    }
    Some(out)
}

/// What was done by hand to burned-in text on the picture: its middle moved, its size, its
/// typeface.
#[derive(Debug, Clone, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Tune {
    /// Its middle, as fractions of the frame.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at: Option<[f64; 2]>,
    /// Against its usual size.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scale: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub font: Option<String>,
}

/// An .ass of [`captions_ass`] or [`keys_ass`] as `t` has it. Lines stacked by their margin
/// stay stacked round the place.
pub fn tuned(ass: &str, t: &Tune) -> String {
    let number = |name: &str, or: f64| {
        ass.lines()
            .find_map(|l| l.strip_prefix(name)?.trim().parse::<f64>().ok())
            .unwrap_or(or)
    };
    let (w, h) = (number("PlayResX:", 384.0), number("PlayResY:", 288.0));
    let margins: Vec<f64> = ass
        .lines()
        .filter_map(|l| l.strip_prefix("Dialogue:")?.split(',').nth(7)?.parse().ok())
        .collect();
    let lowest = margins.iter().copied().fold(f64::MAX, f64::min);
    let mut out = String::new();
    for line in ass.lines() {
        if let Some(style) = line.strip_prefix("Style: ") {
            let mut f: Vec<String> = style.split(',').map(str::to_owned).collect();
            if f.len() > 2 {
                if let Some(font) = t.font.as_deref().filter(|n| !n.contains([',', '\n', '\r'])) {
                    font.clone_into(&mut f[1]);
                }
                if let (Some(k), Ok(size)) = (t.scale, f[2].parse::<f64>()) {
                    f[2] = format!("{:.1}", size * k.clamp(0.2, 5.0));
                }
            }
            let _ = writeln!(out, "Style: {}", f.join(","));
        } else if let (Some([x, y]), Some(event)) = (t.at, line.strip_prefix("Dialogue:")) {
            let mut f: Vec<&str> = event.splitn(10, ',').collect();
            if f.len() < 10 {
                let _ = writeln!(out, "{line}");
                continue;
            }
            let up = f[7].parse::<f64>().map_or(0.0, |v| v - lowest) * t.scale.unwrap_or(1.0);
            let text = format!("{{\\an5\\pos({:.0},{:.0})}}{}", x * w, y * h - up, f[9]);
            f[9] = &text;
            let _ = writeln!(out, "Dialogue:{}", f.join(","));
        } else {
            let _ = writeln!(out, "{line}");
        }
    }
    out
}

/// A key or a modifier as a sign, where there is one known at a glance.
fn sign(part: &str) -> &str {
    match part {
        "Ctrl" => "⌃",
        "Alt" => "⌥",
        "Shift" => "⇧",
        "Win" => "⊞",
        "Backspace" => "⌫",
        "Del" => "⌦",
        "Enter" => "⏎",
        "Tab" => "⇥",
        "Esc" => "⎋",
        "Space" => "␣",
        "Caps" => "⇪",
        "PgUp" => "⇞",
        "PgDn" => "⇟",
        "Home" => "⇱",
        "End" => "⇲",
        other => other,
    }
}

/// Shortcut chips, each in the free slot nearest the edge: from slot 0, or from slot 1
/// while something is typed (`lines[from..]` are the typing lines of this cut). Three show
/// at once; a fourth pushes out the oldest.
// ponytail: a chip held past its time (auto-repeat) can run into typing that begins under
// it; move such a chip up a slot if that is ever seen.
fn chips(keys: &[(f64, &KeyRecord)], cut_end: f64, lines: &mut Vec<Line>, from: usize) {
    let typed: Vec<(f64, f64)> = lines[from..].iter().map(|l| (l.start, l.end)).collect();
    let mut slots: [Option<usize>; CHIP_SLOTS + 1] = [None; CHIP_SLOTS + 1];
    let mut last: Option<usize> = None;
    for (t, k) in keys {
        let Some(chip) = k.chip() else { continue };
        let text = chip.split('+').map(sign).collect::<Vec<_>>().join(" ");
        // A held key (auto-repeat) or the same key again right away: one chip that stays.
        if let Some(i) = last.filter(|&i| lines[i].text == text && lines[i].end + REPEAT_S >= *t) {
            lines[i].end = (t + CHIP_S).min(cut_end);
            continue;
        }
        let base = usize::from(typed.iter().any(|(s, e)| *s < t + CHIP_S && *e > *t));
        let end = |s: &Option<usize>, lines: &[Line]| s.map_or(0.0, |i| lines[i].end);
        let slot = (base..base + CHIP_SLOTS)
            .find(|&n| end(&slots[n], lines) <= *t)
            .unwrap_or_else(|| {
                let slot = (base..base + CHIP_SLOTS)
                    .min_by(|a, b| end(&slots[*a], lines).total_cmp(&end(&slots[*b], lines)))
                    .expect("three slots");
                if let Some(i) = slots[slot] {
                    lines[i].end = *t;
                }
                slot
            });
        slots[slot] = Some(lines.len());
        last = Some(lines.len());
        lines.push(Line {
            start: *t,
            end: (t + CHIP_S).min(cut_end),
            style: "Chip",
            slot,
            fade: false,
            text,
        });
    }
}

#[derive(Clone, Copy)]
enum Edit {
    Char(char),
    Back,
    /// Ctrl+Backspace: delete the last word.
    Word,
}

/// Typed characters as one line of the last [`TYPED`], cleared by Enter or idle time.
fn typing(keys: &[(f64, &KeyRecord)], cut_end: f64, lines: &mut Vec<Line>) {
    let typed: Vec<(f64, Edit)> = keys
        .iter()
        .filter_map(|(t, k)| {
            let edit = match (k.combo().as_deref(), k.ch.as_deref()) {
                (Some("Ctrl+Backspace"), _) => Edit::Word,
                (Some(_), _) => return None,
                (None, Some(ch)) => Edit::Char(ch.chars().next()?),
                (None, None) if k.k == "Backspace" => Edit::Back,
                (None, None) => return None,
            };
            Some((*t, edit))
        })
        .collect();
    let mut text: Vec<char> = Vec::new();
    for (i, &(t, edit)) in typed.iter().enumerate() {
        if i > 0 && t - typed[i - 1].0 > IDLE_S {
            text.clear();
        }
        match edit {
            Edit::Char('\n' | '\r') => text.clear(),
            Edit::Char('\t') => text.push(' '),
            Edit::Char(c) => text.push(c),
            Edit::Back => {
                text.pop();
            }
            Edit::Word => {
                while text.last() == Some(&' ') {
                    text.pop();
                }
                while text.last().is_some_and(|c| *c != ' ') {
                    text.pop();
                }
            }
        }
        let next = typed.get(i + 1).map(|n| n.0).filter(|n| *n <= t + IDLE_S);
        let (end, fade) = match next {
            Some(n) => (n.min(cut_end), false),
            None => ((t + IDLE_S).min(cut_end), true),
        };
        if !text.is_empty() && end > t {
            let shown: String = text[text.len().saturating_sub(TYPED)..].iter().collect();
            lines.push(Line {
                start: t,
                end,
                style: "Typing",
                slot: 0,
                fade,
                text: shown,
            });
        }
    }
}

fn ass_time(t: f64) -> String {
    let cs = (t.max(0.0) * 100.0).round() as u64;
    format!(
        "{}:{:02}:{:02}.{:02}",
        cs / 360_000,
        cs / 6000 % 60,
        cs / 100 % 60,
        cs % 100
    )
}

/// Literal text for an ASS line: braces escaped; a backslash gets a zero-width space after
/// it so `\n`, `\N` and `\h` stay as typed.
fn escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '{' => out.push_str("\\{"),
            '}' => out.push_str("\\}"),
            '\\' => out.push_str("\\\u{200B}"),
            c => out.push(c),
        }
    }
    out
}

/// `#RRGGBB` as an ASS colour (`&HAABBGGRR`, opaque); white if unparsable.
fn color(hex: &str) -> String {
    let hex = hex.trim_start_matches('#');
    let byte = |i: usize| {
        hex.get(i..i + 2)
            .and_then(|b| u8::from_str_radix(b, 16).ok())
    };
    match (hex.len(), byte(0), byte(2), byte(4)) {
        (6, Some(r), Some(g), Some(b)) => format!("&H00{b:02X}{g:02X}{r:02X}"),
        _ => "&H00FFFFFF".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ac_core::time::Timestamp;

    fn cut(start: f64, end: f64, speed: f64) -> Cut {
        Cut {
            start,
            end,
            speed,
            suggested: [start, end],
            label: None,
        }
    }

    fn word(w: &str, start: f64) -> Word {
        Word {
            w: w.into(),
            start,
            end: start + 0.3,
            p: Some(0.5),
        }
    }

    fn key(k: &str, ch: Option<&str>, mods: &[&str]) -> KeyRecord {
        KeyRecord {
            t: Timestamp::now(),
            k: k.into(),
            mods: mods.iter().map(|m| m.to_string()).collect(),
            app: "Code.exe".into(),
            ch: ch.map(String::from),
        }
    }

    #[test]
    fn burned_text_is_moved_sized_and_set_in_another_face() {
        let ass = "PlayResX: 400\nPlayResY: 200\nStyle: Cap,Inter,20,x\nDialogue: 0,a,b,Cap,,0,0,30,,hi, there\n\
                   Dialogue: 0,a,b,Cap,,0,0,50,,up\n";
        let t = Tune {
            at: Some([0.5, 0.25]),
            scale: Some(2.0),
            font: Some("Impact".into()),
        };
        let out = tuned(ass, &t);
        assert!(out.contains("Style: Cap,Impact,40.0,x"), "{out}");
        assert!(out.contains(",30,,{\\an5\\pos(200,50)}hi, there"), "{out}");
        assert!(out.contains("\\pos(200,10)}up"), "{out}");
    }

    #[test]
    fn captions_shift_into_output_time_and_split_on_gaps_and_cuts() {
        let words = [
            word("one", 10.0),
            word("two", 10.5),
            word("three", 13.0),
            word("four", 21.0),
            word("fast", 31.0),
        ];
        let cuts = [
            cut(9.0, 15.0, 1.0),
            cut(20.0, 22.0, 2.0),
            cut(30.0, 40.0, 8.0),
        ];
        let cues = captions(&words, &cuts, None);
        let texts: Vec<&str> = cues.iter().map(|c| c.text.as_str()).collect();
        // Word by word: a line for each word of a caption, that word lit.
        let look = (Skin::Big, Some(Highlight::Colour), Place::Top);
        let ass = captions_ass(&words, &cuts, "Inter", false, None, look).unwrap();
        assert!(ass.contains(",1,1.68,0,8,16,16,28,1\n"), "{ass}");
        // Boxed: one box behind the whole caption, not one for each line and colour.
        let boxed = (Skin::Box, Some(Highlight::Colour), Place::Bottom);
        let boxed = captions_ass(&words, &cuts, "Inter", false, None, boxed).unwrap();
        assert!(boxed.contains(",4,0.00,3,2,16,16,10,1\n"), "{boxed}");
        // No word stands out: a line for each caption.
        let plain = captions_ass(
            &words,
            &cuts,
            "Inter",
            false,
            None,
            (Skin::Plain, None, Place::Bottom),
        )
        .unwrap();
        assert_eq!(plain.matches("Dialogue").count(), 3);
        let lit: Vec<&str> = ass.lines().filter(|l| l.starts_with("Dialogue")).collect();
        assert_eq!(lit.len(), 4);
        assert!(lit[0].ends_with("{\\c&H00E6FF&}one{\\r} two"));
        assert!(
            lit[1].starts_with("Dialogue: 0,0:00:01.50,0:00:02.00,Cap")
                && lit[1].ends_with("one {\\c&H00E6FF&}two{\\r}")
        );
        // A 2.2 s gap splits; the 8x cut is muted, so no captions.
        assert_eq!(texts, ["one two", "three", "four"]);
        let single = captions(&words, &cuts, Some(1));
        assert_eq!(single.len(), 4, "a word at a time: {single:?}");
        // A short caption stays up 1 s.
        assert_eq!((cues[0].start, cues[0].end), (1.0, 2.0));
        // 21.0 is 1 s into a 2x cut that starts at output 6.0.
        assert_eq!(cues[2].start, 6.5);
        assert_eq!(
            srt(&cues[..1]),
            "1\n00:00:01,000 --> 00:00:02,000\none two\n\n"
        );
    }

    #[test]
    fn a_word_an_edge_falls_in_is_in_the_cut_its_middle_is_in() {
        // "one" is said 10.0 to 10.3 by the transcript; the stretch was trimmed to end at 10.2.
        let words = [word("second", 9.5), word("one", 10.0), word("ran", 10.5)];
        let said = said(&words, &[cut(9.0, 10.2, 1.0), cut(20.0, 21.0, 1.0)]);
        assert_eq!(said.len(), 2, "{said:?}");
        assert_eq!(said[1].1, "one");
        // The word after it has its middle in what was cut: it is in no stretch.
        let both = super::said(&words, &[cut(9.0, 10.2, 1.0), cut(10.2, 11.0, 1.0)]);
        assert_eq!(both.len(), 3, "each word once: {both:?}");
    }

    #[test]
    fn keys_overlay_has_chips_and_escaped_typing() {
        let keys = vec![
            (1.0, key("KeyS", None, &["Ctrl"])),
            (1.1, key("KeyP", None, &["Ctrl", "Shift"])),
            (1.2, key("KeyF", None, &["Ctrl"])),
            (1.3, key("KeyG", None, &["Ctrl"])),
            (2.0, key("KeyA", Some("{"), &[])),
            (2.1, key("KeyB", Some("\\"), &[])),
            (2.2, key("KeyN", Some("n"), &[])),
            (2.3, key("Backspace", None, &[])),
        ];
        let ass = keys_ass(
            &keys,
            &[cut(0.0, 10.0, 1.0)],
            &Overlay::default(),
            (1920, 1080),
            KeysSkin::Boxed,
            Corner::BottomLeft,
        )
        .unwrap();
        assert!(ass.contains("PlayResX: 1920"));
        assert!(ass.contains(",Chip,,0,0,") && ass.contains("⌃ ⇧ P"));
        // The fourth chip pushes out the first (Ctrl S ends at 1.3).
        assert!(
            ass.contains("Dialogue: 0,0:00:01.00,0:00:01.30,Chip"),
            "{ass}"
        );
        assert!(ass.contains("\\{\\\u{200B}n"), "{ass}");
        // Backspace removes the n; the last line fades.
        assert!(
            ass.contains(
                "Dialogue: 0,0:00:02.30,0:00:03.80,Typing,,0,0,43,,{\\fad(0,250)}\\{\\\u{200B}"
            ),
            "{ass}"
        );
        assert!(
            keys_ass(
                &keys,
                &[cut(5.0, 10.0, 1.0)],
                &Overlay::default(),
                (1920, 1080),
                KeysSkin::Boxed,
                Corner::BottomLeft,
            )
            .is_none()
        );
    }

    #[test]
    fn held_arrow_is_one_chip_and_enter_shows() {
        let mut keys: Vec<(f64, KeyRecord)> = (0..10)
            .map(|i| (1.0 + i as f64 * 0.1, key("RightArrow", None, &[])))
            .collect();
        keys.push((
            3.0,
            key(
                "Return",
                Some(
                    "
",
                ),
                &[],
            ),
        ));
        let ass = keys_ass(
            &keys,
            &[cut(0.0, 10.0, 1.0)],
            &Overlay::default(),
            (1920, 1080),
            KeysSkin::Boxed,
            Corner::BottomLeft,
        )
        .unwrap();
        assert_eq!(ass.matches(",Chip,,").count(), 2, "{ass}");
        // The held arrow lasts until 1.2 s after the last repeat; Enter is its own chip.
        assert!(
            ass.contains("Dialogue: 0,0:00:01.00,0:00:03.10,Chip,"),
            "{ass}"
        );
        assert!(ass.lines().any(|l| l.ends_with(",,→")), "{ass}");
        assert!(
            ass.contains("Dialogue: 0,0:00:03.00,0:00:04.20,Chip,"),
            "{ass}"
        );
        // Nothing is typed, so the arrow sits at the edge and Enter in the slot above it.
        assert!(
            ass.lines().any(|l| l.ends_with(",Chip,,0,0,43,,→")),
            "{ass}"
        );
        assert!(
            ass.lines().any(|l| l.ends_with(",Chip,,0,0,126,,⏎")),
            "{ass}"
        );
    }

    #[test]
    fn colors_are_bgr() {
        assert_eq!(color("#FF5555"), "&H005555FF");
        assert_eq!(color("nope"), "&H00FFFFFF");
    }
}
