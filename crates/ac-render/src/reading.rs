//! How quickly each caption has to be read, and what would make it easier.

use ac_post::Ctx;
use serde::Serialize;

use crate::seq::ops::Said;
use crate::{Cut, FULL, Result, Timeline, checked, subs};

/// A caption as it is read.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Read {
    /// The clip it is; none while the captions are made from the words.
    pub id: Option<String>,
    /// Where it is, in seconds of the recording.
    pub at: f64,
    pub end: f64,
    pub text: String,
    /// How long it is seen.
    pub seconds: f64,
    /// Letters a second; syllables where a script puts its vowels on the letters.
    pub pace: f64,
    /// 0 easy, 1 quick, 2 too quick.
    pub level: u8,
    /// How long it would have to stay to be easy, when it has that room before the next one.
    pub hold: Option<f64>,
}

/// Letters a second from which on a caption is quick to read, and too quick.
pub fn limits(reading: f64) -> [f64; 2] {
    let quick = reading.clamp(5.0, 60.0);
    [quick, quick * 4.0 / 3.0]
}

/// How quick a caption of so many letters a second is, by the limits of the series.
pub fn level(pace: f64, limits: [f64; 2]) -> u8 {
    u8::from(pace >= limits[0]) + u8::from(pace >= limits[1])
}

/// The letters a second of a text seen so long, and how quick that is.
pub fn of(text: &str, seconds: f64, limits: [f64; 2]) -> (f64, u8) {
    let pace = subs::pace(text, seconds);
    ((pace * 10.0).round() / 10.0, level(pace, limits))
}

/// The captions of the video that is worked on, in order.
pub fn captions(ctx: &Ctx) -> Result<Vec<Read>> {
    let c = checked(ctx, ctx.film().unwrap_or(FULL))?;
    let all = Timeline::load(ctx)?.captions(&c, None);
    Ok(read(&all, &c.cuts, limits(ctx.config.post.reading)))
}

fn read(all: &[subs::Caption], cuts: &[Cut], limits: [f64; 2]) -> Vec<Read> {
    let length: f64 = cuts.iter().map(Cut::out_len).sum();
    (all.iter().enumerate())
        .map(|(i, c)| {
            let seconds = c.end - c.start;
            let (pace, level) = of(&c.text, seconds, limits);
            // A little over, or what is worked out with it is quick again.
            let easy = subs::letters(&c.text) as f64 / (limits[0] - 0.5).max(1.0);
            let next = all.get(i + 1).map_or(length, |n| n.start);
            Read {
                id: c.id.clone(),
                at: recorded(cuts, c.start),
                end: recorded(cuts, c.end),
                text: c.text.clone(),
                seconds,
                pace,
                level,
                hold: (level > 0 && c.start + easy <= next).then_some(easy),
            }
        })
        .collect()
}

/// A second of the video as one of the recording.
pub(crate) fn recorded(cuts: &[Cut], t: f64) -> f64 {
    let mut off = 0.0;
    for c in cuts {
        if t < off + c.out_len() {
            return c.start + (t - off).max(0.0) * c.speed;
        }
        off += c.out_len();
    }
    cuts.last().map_or(t, |c| c.end)
}

/// What is said as captions to put on a track: those of the video as it is, and of what was
/// cut out too, which is then there when it is put back.
pub fn said(ctx: &Ctx) -> Result<Vec<Said>> {
    let c = checked(ctx, ctx.film().unwrap_or(FULL))?;
    let tl = Timeline::load(ctx)?;
    Ok(lines(&tl.words, &c.cuts, tl.duration))
}

/// The words of a language, each where it would be said.
pub fn said_in(ctx: &Ctx, code: &str) -> Result<Vec<Said>> {
    let words = crate::languages::words(ctx).remove(code);
    let words = words.ok_or_else(|| format!("The words are not in {code} yet"))?;
    let said = |w: ac_post::Word| Said {
        start: w.start,
        end: w.end,
        line: [w.start, w.end],
        text: w.w,
    };
    Ok(words.into_iter().map(said).collect())
}

fn lines(words: &[ac_post::Word], cuts: &[Cut], duration: f64) -> Vec<Said> {
    let kept: Vec<[f64; 2]> = cuts.iter().map(|c| [c.start, c.end]).collect();
    let gone = crate::edit::less(&[[0.0, duration]], &crate::edit::merge(kept));
    let gone: Vec<Cut> = (gone.into_iter())
        .map(|[start, end]| Cut {
            start,
            end,
            speed: 1.0,
            suggested: [start, end],
            label: None,
        })
        .collect();
    let of = |cuts: &[Cut]| {
        // Its last moment is in it: the one after may be past a cut.
        let end = |t: f64| recorded(cuts, t - 0.001) + 0.001;
        let all = subs::captions(words, cuts, None, None).into_iter();
        all.filter_map(|c| {
            let line = [recorded(cuts, c.words.first()?.0), end(c.words.last()?.1)];
            Some(Said {
                start: recorded(cuts, c.start),
                end: end(c.end),
                line,
                text: c.text,
            })
        })
        .collect::<Vec<_>>()
    };
    let mut all = [of(cuts), of(&gone)].concat();
    all.sort_by(|a, b| a.start.total_cmp(&b.start));
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn letters_a_second_have_three_colours_and_hindi_counts_by_syllable() {
        let limits = limits(15.0);
        let of = |n: usize| level(subs::pace(&"a".repeat(n), 1.0), limits);
        assert_eq!([of(12), of(17), of(26)], [0, 1, 2]);
        // Na, mas with a joined ta, and the sign of e: three syllables.
        assert_eq!(subs::letters("नमस्ते"), 3);
        assert_eq!(subs::letters("हिन्दी में"), 4);
        assert_eq!(subs::letters("cafe\u{301}"), 4);
    }

    #[test]
    fn captions_on_a_track_are_the_ones_from_the_words_until_one_is_changed() {
        let word = |w: &str, start: f64| ac_post::Word {
            w: w.into(),
            start,
            end: start + 0.3,
            p: None,
            ..Default::default()
        };
        let words: Vec<_> = (0..24)
            .map(|i| word(["so", "that", "is", "it."][i % 4], 1.0 + i as f64 * 0.9))
            .collect();
        let cut = |start, end| Cut {
            start,
            end,
            speed: 1.0,
            suggested: [start, end],
            label: None,
        };
        let cuts = [cut(0.5, 6.0), cut(10.0, 30.0)];
        let plain = subs::captions(&words, &cuts, None, None);
        let said = lines(&words, &cuts, 30.0);
        assert!(said.len() > plain.len(), "what was cut out has some too");
        let mut own: Vec<subs::Own> = (said.iter().enumerate())
            .map(|(i, l)| subs::Own {
                id: i.to_string(),
                start: l.start,
                end: l.end,
                line: Some(l.line),
                text: String::new(),
            })
            .collect();
        let bare = |all: Vec<subs::Caption>| -> Vec<_> {
            let of = |c: subs::Caption| (c.start, c.end, c.text, c.words);
            all.into_iter().map(of).collect()
        };
        let got = subs::captions(&words, &cuts, None, Some(&own));
        assert_eq!(bare(got.clone()), bare(plain.clone()));
        let few = subs::captions(&words, &cuts, Some(2), Some(&own));
        assert!(few.iter().all(|c| c.words.len() <= 2));

        // A sentence cut out: its caption goes, and the later ones move with it.
        let n = got
            .iter()
            .position(|c| c.start > 5.5)
            .expect("one after the cut");
        let (x, y) = (recorded(&cuts, got[n].start), recorded(&cuts, got[n].end));
        let less = [cuts[0].clone(), cut(10.0, x.max(10.0)), cut(y, 30.0)];
        let after = subs::captions(&words, &less, None, Some(&own));
        let texts = |all: &[subs::Caption]| all.iter().map(|c| c.text.clone()).collect::<Vec<_>>();
        let mut want = texts(&got);
        want.remove(n);
        assert_eq!(texts(&after), want);
        let by = got[n + 1].start - after[n].start;
        assert!((by - (y - x)).abs() < 0.01, "{by}");

        // Its own words stand there in place of what is said, for as long.
        own[0].text = "Other words".into();
        let got = subs::captions(&words, &cuts, None, Some(&own));
        assert_eq!(
            (&*got[0].text, got[0].start, got[0].end),
            ("Other words", plain[0].start, plain[0].end)
        );
    }

    #[test]
    fn one_that_is_too_quick_can_stay_when_there_is_room() {
        let c = |start: f64, end: f64, n: usize| subs::Caption {
            who: None,
            id: None,
            start,
            end,
            text: "a".repeat(n),
            words: Vec::new(),
        };
        let cut = |start, end| Cut {
            start,
            end,
            speed: 1.0,
            suggested: [start, end],
            label: None,
        };
        let cuts = [cut(0.0, 2.0), cut(10.0, 20.0)];
        let got = read(
            &[c(0.0, 1.0, 30), c(1.5, 2.5, 30), c(8.0, 9.0, 5)],
            &cuts,
            [15.0, 20.0],
        );
        assert_eq!(got[0].hold, None, "the next one comes too soon");
        let hold = got[1].hold.expect("there is room");
        assert_eq!(level(subs::pace(&got[1].text, hold), [15.0, 20.0]), 0);
        assert_eq!((got[1].at, got[1].end), (1.5, 10.5), "over the cut");
    }
}
