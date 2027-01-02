//! What was said as captions, in the time of a video, and how they look burned into it.

use super::*;

/// Words inside the cuts, in output time. Muted (fast) cuts have none. A word is in the cut
/// its middle is in, and only in that one: the times of a word are near the sound, so an edge
/// set by ear often falls a little inside the word it keeps.
pub(super) fn out_words<'a>(words: &'a [Word], cuts: &[Cut]) -> Vec<(usize, f64, f64, &'a Word)> {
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
