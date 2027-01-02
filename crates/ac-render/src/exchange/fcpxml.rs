//! Final Cut's XML, which DaVinci Resolve reads too: what was recorded is the story, and the
//! tracks are joined to it, pictures above and sounds below.

use super::*;
use std::fmt::Write as _;

pub(super) fn write(folder: &Path, film: &mut Film) -> Result<PathBuf> {
    cannot(film, false, false, false);
    for p in film.lanes.iter().flat_map(|l| &l.parts) {
        let Some(c) = p.clip.as_ref().filter(|c| c.pan != 0.0) else {
            continue;
        };
        let what = format!("{}: its place between the speakers", called(c));
        film.lost.push((Some(p.edit[0]), what));
    }
    let path = folder.join(format!("{}.fcpxml", film.name));
    put(&path, &xml(film))?;
    Ok(path)
}

fn safe(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace(['\n', '\r'], " ")
}

/// Frames as the seconds Final Cut counts in: whole parts of a second.
fn time(frames: i64, r: Rate) -> String {
    match frames {
        0 => "0s".into(),
        n => format!("{}/{}s", n * i64::from(r.den), r.num),
    }
}

/// A stretch of the story: where it is, and its own clock.
struct Base {
    at: i64,
    len: i64,
    clock: i64,
    open: String,
    close: &'static str,
    inside: String,
}

pub(super) fn xml(film: &Film) -> String {
    let t = |frames: i64| time(frames, film.rate);
    let (w, h) = film.size;
    let mut out = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!DOCTYPE fcpxml>\n<fcpxml version=\"1.9\">\n<resources>\n",
    );
    let _ = writeln!(
        out,
        "<format id=\"r1\" frameDuration=\"{}/{}s\" width=\"{w}\" height=\"{h}\"/>",
        film.rate.den, film.rate.num
    );
    for (i, f) in film.files.iter().enumerate() {
        let seen = f.size.0 > 0;
        if seen {
            let rate = match f.rate {
                Some(r) => format!("frameDuration=\"{}/{}s\"", r.den, r.num),
                None => "name=\"FFVideoFormatRateUndefined\"".into(),
            };
            let (w, h) = f.size;
            let _ = writeln!(
                out,
                "<format id=\"f{i}\" {rate} width=\"{w}\" height=\"{h}\"/>"
            );
        }
        let long = match f.still {
            true => "0s".to_owned(),
            false => t(film.rate.frames(f.seconds)),
        };
        let _ = writeln!(
            out,
            "<asset id=\"a{i}\" name=\"{}\" start=\"0s\" duration=\"{long}\"{}{}>\
             <media-rep kind=\"original-media\" src=\"{}\"/></asset>",
            safe(&f.name),
            if seen {
                format!(" hasVideo=\"1\" format=\"f{i}\"")
            } else {
                String::new()
            },
            if f.sound {
                " hasAudio=\"1\" audioSources=\"1\" audioChannels=\"2\""
            } else {
                ""
            },
            safe(&super::otio::link(&f.path)),
        );
    }
    out.push_str("</resources>\n");

    // What was recorded, and holes where it is not.
    let first = (film.lanes.first()).filter(|l| !l.sound && l.track.is_none());
    let mut story: Vec<Base> = Vec::new();
    let mut at = 0;
    let hole = |at: i64, len: i64| Base {
        at,
        len,
        clock: 0,
        open: format!(
            "<gap name=\"Gap\" offset=\"{}\" start=\"0s\" duration=\"{}\">",
            t(at),
            t(len)
        ),
        close: "</gap>",
        inside: String::new(),
    };
    for p in first.iter().flat_map(|l| &l.parts) {
        if p.at > at {
            story.push(hole(at, p.at - at));
        }
        let (open, clock, close) = piece(film, p, p.at, None, false);
        story.push(Base {
            at: p.at,
            len: p.len,
            clock,
            open,
            close,
            inside: String::new(),
        });
        at = p.end();
    }
    if at < film.len || story.is_empty() {
        story.push(hole(at, (film.len - at).max(1)));
    }
    let mut join = |at: i64, make: &dyn Fn(i64) -> String| {
        let n = (story.iter().rposition(|b| b.at <= at)).unwrap_or(0);
        let b = &mut story[n];
        let text = make(b.clock + at - b.at);
        b.inside.push_str(&text);
    };

    let (mut above, mut below) = (0, 0);
    for l in film.lanes.iter().skip(usize::from(first.is_some())) {
        if l.sound {
            let parts = crossed(&l.parts);
            below -= 1;
            let first = below;
            let mut other = false;
            for (i, p) in parts.iter().enumerate() {
                // Two that cross lie on two lanes.
                other = i > 0 && parts[i - 1].end() > p.at && !other;
                let lane = first - i64::from(other);
                below = below.min(lane);
                join(p.at, &|o| {
                    let (open, _, close) = piece(film, p, o, Some(lane), true);
                    format!("{open}{close}\n")
                });
            }
            continue;
        }
        above += 1;
        let mut i = 0;
        while i < l.parts.len() {
            let from = i;
            i += 1;
            while i < l.parts.len()
                && l.parts[i].into.is_some()
                && l.parts[i].at == l.parts[i - 1].end()
            {
                i += 1;
            }
            let run = &l.parts[from..i];
            let begin = run[0].at;
            let plain = run.len() == 1 && run[0].into.is_none() && run[0].out.is_none();
            join(begin, &|o| {
                if plain {
                    let (open, _, close) = piece(film, &run[0], o, Some(above), false);
                    return format!("{open}{close}\n");
                }
                let mut s = format!("<spine lane=\"{above}\" offset=\"{}\">\n", t(o));
                let way = |at: i64, len: i64| {
                    format!(
                        "<transition name=\"Cross Dissolve\" offset=\"{}\" duration=\"{}\"/>\n",
                        t(at),
                        t(len)
                    )
                };
                for p in run {
                    if let Some([a, b]) = p.into {
                        s += &way(p.at - begin - a, a + b);
                    }
                    let (open, _, close) = piece(film, p, p.at - begin, None, false);
                    s += &format!("{open}{close}\n");
                    if let Some([a, _]) = p.out {
                        s += &way(p.end() - begin - a, a);
                    }
                }
                s + "</spine>\n"
            });
        }
    }
    // After all that is joined to it, as the format wants it.
    for m in &film.marks {
        join(m.at.min(film.len - 1), &|o| {
            format!(
                "<marker start=\"{}\" duration=\"{}\" value=\"{}\"/>\n",
                t(o),
                t(m.len.max(1)),
                safe(if m.words.is_empty() {
                    "Marker"
                } else {
                    &m.words
                })
            )
        });
    }
    let name = safe(&film.name);
    let _ = writeln!(
        out,
        "<library><event name=\"{name}\"><project name=\"{name}\">\n\
         <sequence format=\"r1\" duration=\"{}\" tcStart=\"0s\" tcFormat=\"NDF\">\n<spine>",
        t(film.len)
    );
    for b in &story {
        debug_assert!(b.len > 0);
        let _ = writeln!(out, "{}{}{}", b.open, b.inside, b.close);
    }
    out.push_str("</spine>\n</sequence>\n</project></event></library>\n</fcpxml>\n");
    out
}

/// Sounds that cross as Final Cut has them: each as long as it is heard, fading over the other.
fn crossed(parts: &[Part]) -> Vec<Part> {
    let mut out: Vec<Part> = Vec::new();
    for p in parts {
        let mut p = p.clone();
        if let Some([a, b]) = p.into {
            if let Some(l) = out.last_mut() {
                l.len += b;
                l.fade[1] = a + b;
            }
            p.at -= a;
            p.len += a;
            p.from -= (a as f64 * p.speed).round() as i64;
            p.fade[0] = a + b;
        }
        out.push(p);
    }
    out
}

/// A part, `offset` on the clock of what it lies in: how it opens, its own clock where it
/// begins, and how it closes.
fn piece(
    film: &Film,
    p: &Part,
    offset: i64,
    lane: Option<i64>,
    sound: bool,
) -> (String, i64, &'static str) {
    let t = |frames: i64| time(frames, film.rate);
    let f = &film.files[p.file];
    let on = lane.map_or(String::new(), |l| format!(" lane=\"{l}\""));
    let clock = match p.speed {
        0.0 => 0,
        _ if f.still => 0,
        s => (p.from as f64 / s).round() as i64,
    };
    let what = format!(
        " ref=\"a{}\"{on} name=\"{}\" offset=\"{}\" start=\"{}\" duration=\"{}\"",
        p.file,
        safe(&p.name),
        t(offset),
        t(clock),
        t(p.len)
    );
    let (mut s, close) = match f.still {
        true => (format!("<video{what}>"), "</video>"),
        false => {
            let of = match (sound, f.sound) {
                (true, _) => " srcEnable=\"audio\" audioRole=\"dialogue\"",
                (_, true) => " srcEnable=\"video\"",
                _ => "",
            };
            (format!("<asset-clip{what}{of}>"), "</asset-clip>")
        }
    };
    if p.speed == 0.0 {
        let (at, end) = (t(p.from), t(p.len));
        let _ = write!(
            s,
            "<timeMap><timept time=\"0s\" value=\"{at}\" interp=\"linear\"/>\
             <timept time=\"{end}\" value=\"{at}\" interp=\"linear\"/></timeMap>"
        );
    } else if p.speed != 1.0 && !f.still {
        let long = film.rate.frames(f.seconds);
        let (end, all) = (t((long as f64 / p.speed).round() as i64), t(long));
        let _ = write!(
            s,
            "<timeMap><timept time=\"0s\" value=\"0s\" interp=\"linear\"/>\
             <timept time=\"{end}\" value=\"{all}\" interp=\"linear\"/></timeMap>"
        );
    }
    let fades = || {
        let one = |name: &str, n: i64| match n {
            0 => String::new(),
            n => format!("<{name} type=\"easeIn\" duration=\"{}\"/>", t(n.min(p.len))),
        };
        match p.fade {
            [0, 0] => String::new(),
            [a, b] => format!(
                "<param name=\"amount\">{}{}</param>",
                one("fadeIn", a),
                one("fadeOut", b)
            ),
        }
    };
    if sound {
        if p.gain.abs() > 0.05 || p.fade != [0, 0] {
            let _ = write!(
                s,
                "<adjust-volume amount=\"{:.1}dB\">{}</adjust-volume>",
                p.gain.max(-96.0),
                fades()
            );
        }
        return (s, clock, close);
    }
    let Some(c) = &p.clip else {
        return (s, clock, close);
    };
    let fill = c.place.is_none() && c.fit == Fit::Cover;
    let _ = write!(
        s,
        "<adjust-conform type=\"{}\"/>",
        if fill { "fill" } else { "fit" }
    );
    if c.place.is_some() || c.rotate != 0.0 {
        let (place, scale) = placed(c.place, f.size, film.size);
        let _ = write!(
            s,
            "<adjust-transform position=\"{:.4} {:.4}\" scale=\"{scale:.4} {scale:.4}\" rotation=\"{:.2}\"/>",
            place[0],
            place[1],
            0.0 - c.rotate
        );
    }
    if c.opacity != 1.0 || p.fade != [0, 0] {
        let _ = write!(
            s,
            "<adjust-blend amount=\"{:.3}\">{}</adjust-blend>",
            c.opacity,
            fades()
        );
    }
    (s, clock, close)
}

/// A place on the frame as Final Cut says it: how far its middle is from that of the frame, in
/// hundredths of the frame's height and upwards, and how large it is beside one that fits.
pub(super) fn placed(
    place: Option<[f64; 4]>,
    (w, h): (u32, u32),
    (fw, fh): (u32, u32),
) -> ([f64; 2], f64) {
    let Some([x, y, pw, ph]) = place else {
        return ([0.0, 0.0], 1.0);
    };
    let [w, h, fw, fh] = [w, h, fw, fh].map(|v| f64::from(v.max(1)));
    let fits = (fw / w).min(fh / h);
    let wide = pw * fw;
    let tall = if ph > 0.0 { ph * fh } else { wide * h / w };
    let middle = [x * fw + wide / 2.0, y * fh + tall / 2.0];
    (
        [
            (middle[0] - fw / 2.0) / fh * 100.0,
            (fh / 2.0 - middle[1]) / fh * 100.0,
        ],
        wide / (w * fits),
    )
}
