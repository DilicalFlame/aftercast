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

/// A caption in the time of a video, and the words said in it.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Caption {
    /// The clip it is; none for one made from the words.
    pub id: Option<String>,
    pub start: f64,
    pub end: f64,
    pub text: String,
    /// From, to, the word.
    pub words: Vec<(f64, f64, String)>,
    /// Who says it, where that is shown by a colour.
    pub who: Option<u32>,
}

/// Writes the name of whoever speaks before the first caption of a turn.
pub fn named(all: &mut [Caption], people: &[ac_post::Person]) {
    let mut last = None;
    for c in all {
        if c.who.is_none() || c.who == last {
            continue;
        }
        last = c.who;
        let name = people.iter().find(|p| Some(p.n) == c.who);
        let Some(name) = name.map(|p| &p.name).filter(|n| !n.is_empty()) else {
            continue;
        };
        c.text = format!("{name}: {}", c.text);
        if let Some(w) = c.words.first_mut() {
            w.2 = format!("{name}: {}", w.2);
        }
    }
}

/// Captions as an `.srt` file has them.
pub fn captions_srt(all: &[Caption]) -> String {
    let cue = |c: &Caption| Cue {
        start: c.start,
        end: c.end,
        text: c.text.clone(),
    };
    srt(&all.iter().map(cue).collect::<Vec<_>>())
}

/// A caption the owner has as a clip, in seconds of the recording. Without a text of its own
/// it says what is said there.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Own {
    pub id: String,
    pub start: f64,
    pub end: f64,
    /// The stretch whose words it says, wherever it was moved.
    pub line: Option<[f64; 2]>,
    pub text: String,
}

/// Captions in output time (see `ac_post::subtitles`); a cut never shares a caption with
/// another. `at_once`: at most so many words in one. With `own` they are those, each where it
/// is seen.
pub fn captions(
    words: &[Word],
    cuts: &[Cut],
    at_once: Option<u8>,
    own: Option<&[Own]>,
) -> Vec<Caption> {
    let most = usize::from(at_once.unwrap_or(0).max(u8::from(at_once.is_some())));
    if let Some(own) = own {
        return of_clips(words, cuts, most, own);
    }
    let (mut cut_was, mut who_was, mut said, mut group) = (usize::MAX, (None, false), 0, 0);
    let mut before = false;
    let all = out_words(words, cuts);
    let timed: Vec<ac_post::subtitles::Timed> = (all.iter())
        .map(|(cut, start, end, w)| {
            // A sound is a caption of its own, or stands before what is said over it.
            let alone = w.sound && w.end - w.start > 0.1;
            let who = (w.who, alone);
            let other = (who != who_was && !before) || w.sound;
            if *cut != cut_was || other || (most > 0 && said == most) {
                (cut_was, said, group) = (*cut, 0, group + 1);
            }
            (who_was, before) = (who, w.sound && !alone);
            said += 1;
            ac_post::subtitles::Timed {
                group,
                start: *start,
                end: *end,
                text: &w.w,
            }
        })
        .collect();
    let in_it = |c: &Cue| {
        let of = all
            .iter()
            .filter(|w| w.1 >= c.start - 0.0005 && w.1 < c.end);
        of.map(|w| (w.1, w.2, w.3.w.clone())).collect()
    };
    (ac_post::subtitles::cues(&timed).into_iter())
        .map(|c| Caption {
            id: None,
            words: in_it(&c),
            who: (all
                .iter()
                .filter(|w| w.1 >= c.start - 0.0005 && w.1 < c.end))
            .find_map(|w| w.3.who),
            start: c.start,
            end: c.end,
            text: c.text,
        })
        .collect()
}

/// The captions that are clips: what of each is seen, and its words, those said or its own
/// shared out over its time.
fn of_clips(words: &[Word], cuts: &[Cut], most: usize, own: &[Own]) -> Vec<Caption> {
    let mut out: Vec<Caption> = Vec::new();
    for o in own {
        let Some((start, end)) = seen(cuts, o.start, o.end) else {
            continue;
        };
        let [from, to] = o.line.unwrap_or([o.start, o.end]);
        let inside: Vec<Word> = (words.iter())
            .filter(|w| (from..to).contains(&((w.start + w.end) / 2.0)))
            .cloned()
            .collect();
        let all = out_words(&inside, cuts);
        // What it is about was cut out: it goes with it.
        if all.is_empty() && (!inside.is_empty() || o.text.trim().is_empty()) {
            continue;
        }
        let near = |t: f64| (start - 0.3..=end + 0.3).contains(&t);
        let said: Vec<(f64, f64, String)> = match o.text.trim() {
            "" if all.iter().all(|w| near(w.1)) => all
                .iter()
                .map(|w| (w.1.max(start), w.2.min(end), w.3.w.trim().to_owned()))
                .collect(),
            "" => {
                let text: Vec<&str> = all.iter().map(|w| w.3.w.trim()).collect();
                shared(&text.join(" "), start, end)
            }
            text => shared(text, start, end),
        };
        let parts = if most > 0 { most } else { said.len().max(1) };
        let parts: Vec<&[(f64, f64, String)]> = said.chunks(parts).collect();
        for (i, part) in parts.iter().enumerate() {
            let text: Vec<&str> = part.iter().map(|w| w.2.as_str()).collect();
            out.push(Caption {
                id: Some(o.id.clone()),
                start: if i == 0 { start } else { part[0].0 },
                end: parts.get(i + 1).map_or(end, |n| n[0].0),
                text: match o.text.trim() {
                    own if !own.is_empty() && parts.len() == 1 => own.to_owned(),
                    _ => text.join(" "),
                },
                words: part.to_vec(),
                who: inside.first().and_then(|w| w.who),
            });
        }
    }
    out.sort_by(|a, b| a.start.total_cmp(&b.start));
    // One at a time: the next one takes the place of the last.
    for i in 1..out.len() {
        out[i - 1].end = out[i - 1].end.min(out[i].start);
    }
    out.retain(|c| c.end - c.start > 0.005);
    out
}

/// Where a stretch of the recording is in a video, from its first moment there to its last.
fn seen(cuts: &[Cut], from: f64, to: f64) -> Option<(f64, f64)> {
    let (mut off, mut found) = (0.0, None::<(f64, f64)>);
    for c in cuts {
        let (a, b) = (from.max(c.start), to.min(c.end));
        if b - a > 0.005 && c.speed <= MUTE_ABOVE {
            let at = |t: f64| round_ms(off + (t - c.start) / c.speed);
            found = Some((found.map_or(at(a), |f| f.0), at(b)));
        }
        off += c.out_len();
    }
    found.filter(|f| f.1 - f.0 > 0.02)
}

/// Words nobody has said, over a stretch: a longer one takes longer.
pub(crate) fn shared(text: &str, start: f64, end: f64) -> Vec<(f64, f64, String)> {
    let words: Vec<&str> = text.split_whitespace().collect();
    let long = |w: &str| letters(w).max(1) as f64 + 1.0;
    let all: f64 = words.iter().map(|w| long(w)).sum();
    let mut at = start;
    let of = |w: &&str| {
        let from = at;
        at += (end - start) * long(w) / all;
        (round_ms(from), round_ms(at), (*w).to_owned())
    };
    words.iter().map(of).collect()
}

/// How many letters are read in `text`: in a script that puts its vowels on the letters, such
/// as Hindi's, a syllable is one.
pub fn letters(text: &str) -> usize {
    // What is put on a letter, and the virama with the letter it joins.
    let mark = |c: char| {
        matches!(u32::from(c),
            0x300..=0x36f | 0x200c..=0x200d | 0xfe00..=0xfe0f
            // Signs of the scripts of India, each block alike.
            | 0x900..=0xd7f if matches!(u32::from(c) % 0x80, 0x00..=0x03 | 0x3c | 0x3e..=0x4d | 0x51..=0x57 | 0x62..=0x63)
            || (0x300..=0x36f).contains(&u32::from(c)) || (0x200c..=0x200d).contains(&u32::from(c)) || (0xfe00..=0xfe0f).contains(&u32::from(c)))
    };
    let (mut n, mut joined) = (0, false);
    for c in text.chars().filter(|c| !c.is_control()) {
        let virama = (0x900..=0xd7f).contains(&u32::from(c)) && u32::from(c) % 0x80 == 0x4d;
        if !mark(c) && !joined {
            n += 1;
        }
        joined = virama;
    }
    n
}

/// Letters a second of a caption.
pub fn pace(text: &str, seconds: f64) -> f64 {
    letters(text.trim()) as f64 / seconds.max(0.1)
}

/// The colours of who speaks after the first, who has the look's own. As the page has them.
const PEOPLE: [&str; 5] = ["BBB0FF", "AAE09C", "FFA6C3", "5EB1FF", "CFD86F"];

/// `captions.ass`: the captions as they are burned in, in the look `(skin, highlight, place)`,
/// the `strong` words larger than the rest. Sizes are of a frame 288 high, as ffmpeg has them for an .srt. The editor's
/// preview draws the same looks: keep `.cap` in its `app.css` in step. `None` without words.
pub fn captions_ass(
    captions: &[Caption],
    font: &str,
    upright: bool,
    (skin, highlight, place): (Skin, Option<Highlight>, Option<Place>),
    strong: &[String],
) -> Option<String> {
    if captions.is_empty() {
        return None;
    }
    // An upright frame is narrow: smaller letters, and clear of the phone's own buttons.
    let (small, big, one, up) = match upright {
        true => (10, 14, 26, 66),
        false => (16, 24, 44, 28),
    };
    let (size, bold, boxed, colour, edge, margin) = match skin {
        Skin::Plain => (small, 0, false, "&H00FFFFFF", "&H00000000", 10),
        Skin::Box => (small, 0, true, "&H00FFFFFF", "&H90000000", 10),
        Skin::Big | Skin::Words => (big, 1, false, "&H00FFFFFF", "&H00000000", up),
        Skin::Yellow => (big, 1, false, "&H0000E6FF", "&H00000000", up),
        Skin::One => (one, 1, false, "&H00FFFFFF", "&H00000000", up),
    };
    // The edge grows with the letters, as the preview's does. Boxed is one box behind the
    // whole caption (libass's border style 4, its room the shadow's depth): style 3 gives
    // every line and every run of a colour a box of its own, which show where they overlap.
    let (border, outline, shadow) = if boxed {
        (4, 0.0, 3.0)
    } else {
        (1, f64::from(size) * 0.07, 0.0)
    };
    let align = match place.unwrap_or(skin.place()) {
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
    let lights = highlight.or((skin == Skin::Words).then_some(Highlight::Colour));
    // Of a word: before it while it is said, and before the one that was said last.
    let (on, off) = match lights {
        None => (String::new(), String::new()),
        Some(Highlight::Colour) => (format!("{{\\c{lit}}}"), String::new()),
        Some(Highlight::Box) => (
            format!("{{\\c&H000000&\\3c{lit}\\3a&H00&\\bord3}}"),
            String::new(),
        ),
        Some(Highlight::Pop) => ("{\\fscx118\\fscy118}".to_owned(), String::new()),
        Some(Highlight::Underline) => ("{\\u1}".to_owned(), String::new()),
        Some(Highlight::Bounce) => (
            "{\\t(0,70,\\fscx126\\fscy126)\\t(70,170,\\fscx108\\fscy108)}".to_owned(),
            String::new(),
        ),
        // One box goes as the next comes, so that it moves on with the voice.
        Some(Highlight::Slide) => (
            format!("{{\\t(0,120,\\c&H000000&\\3c{lit}\\bord3)}}"),
            format!("{{\\c&H000000&\\3c{lit}\\bord3\\t(0,120,\\c{{base}}\\3c&H000000&\\bord1)}}"),
        ),
        // Filled from left to right as it is said: one line for all of it, below.
        Some(Highlight::Sweep) => (String::new(), String::new()),
    };
    // A style for each person, so that a word that stood out falls back to the right colour.
    let others = PEOPLE.iter().map(|c| format!("&H00{c}"));
    let colours: Vec<String> = std::iter::once(colour.to_owned()).chain(others).collect();
    let spoken = |c: &Caption| c.who.map_or(0, |n| (n.max(1) as usize - 1) % colours.len());
    let styles: String = (colours.iter().enumerate())
        .filter(|(i, _)| *i == 0 || captions.iter().any(|c| spoken(c) == *i))
        .map(|(i, c)| {
            let n = if i == 0 { String::new() } else { (i + 1).to_string() };
            format!("Style: Cap{n},{font},{size},{c},{c},{edge},{edge},{bold},0,0,0,100,100,0,0,{border},{outline:.2},{shadow},{align},16,16,{margin},1\n")
        })
        .collect();
    let mut out = format!(
        "[Script Info]\nScriptType: v4.00+\nPlayResX: 384\nPlayResY: 288\nWrapStyle: 0\nScaledBorderAndShadow: yes\n\n\
         [V4+ Styles]\n\
         Format: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding\n\
         {styles}\n\
         [Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\n"
    );
    let mut line = |who: usize, start: f64, end: f64, text: &str| {
        let n = if who == 0 {
            String::new()
        } else {
            (who + 1).to_string()
        };
        let _ = writeln!(
            out,
            "Dialogue: 0,{},{},Cap{n},,0,0,0,,{text}",
            ass_time(start),
            ass_time(end)
        );
    };
    let big = |w: &str| {
        strong
            .iter()
            .any(|s| ac_post::bare(w).eq_ignore_ascii_case(s))
    };
    let word = |w: &str, tag: &str| {
        let grown = if big(w) {
            "{\\fscx130\\fscy130\\b1}"
        } else {
            ""
        };
        match tag.is_empty() && grown.is_empty() {
            true => escape(w),
            false => format!("{grown}{tag}{}{{\\r}}", escape(w)),
        }
    };
    for cue in captions {
        let who = spoken(cue);
        let base = colours[who].replace("&H00", "&H") + "&";
        let strong = cue.words.iter().any(|w| big(&w.2));
        let plain = lights.is_none() && !strong;
        if plain || cue.words.is_empty() {
            line(
                who,
                cue.start,
                cue.end,
                &escape(&cue.text).replace('\n', "\\N"),
            );
            continue;
        }
        if lights == Some(Highlight::Sweep) {
            let mut at = cue.start;
            let fill = |w: &(f64, f64, String)| {
                let wait = ((w.0 - at).max(0.0) * 100.0).round();
                let long = ((w.1 - w.0.max(at)).max(0.0) * 100.0).round();
                at = w.1.max(at);
                let grown = if big(&w.2) {
                    "\\fscx130\\fscy130"
                } else {
                    "\\fscx100\\fscy100"
                };
                format!("{{\\k{wait}\\kf{long}{grown}}}{}", escape(&w.2))
            };
            let text: Vec<String> = cue.words.iter().map(fill).collect();
            line(
                who,
                cue.start,
                cue.end,
                &format!("{{\\1c{lit}\\2c{base}}}{}", text.join(" ")),
            );
            continue;
        }
        if lights.is_none() {
            let text: Vec<String> = cue.words.iter().map(|w| word(&w.2, "")).collect();
            line(who, cue.start, cue.end, &text.join(" "));
            continue;
        }
        // A line for each word of the caption, that word standing out.
        let off = off.replace("{base}", &base);
        for (i, w) in cue.words.iter().enumerate() {
            let tag = |j: usize| match j {
                _ if j == i => on.as_str(),
                _ if j + 1 == i => off.as_str(),
                _ => "",
            };
            let all = cue.words.iter().enumerate();
            let text: Vec<String> = all.map(|(j, x)| word(&x.2, tag(j))).collect();
            line(
                who,
                if i == 0 { cue.start } else { w.0 },
                cue.words.get(i + 1).map_or(cue.end, |n| n.0),
                &text.join(" "),
            );
        }
    }
    Some(out)
}
