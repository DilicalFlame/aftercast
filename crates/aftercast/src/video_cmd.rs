//! `aftercast video`: the videos of `ai/suggestions.json` from the command line, in the
//! editor's own terms (zoom in percent, the middle of the view, seconds), so that whoever
//! frames a short without the page (Claude) does not work out rectangles by hand, and can
//! look at a frame of what it made.

use std::path::Path;
use std::process::Command;

use ac_core::config::Config;
use ac_core::home::Home;
use ac_post::Ctx;
use ac_render::{Ease, Item, Key, Layer, Rect};

use crate::cli::VideoAction as A;
use crate::editor::{VIDEOS, load_videos};
use crate::error::{AppError, Result};

/// The upright frame's width over its height.
const FRAME: f64 = 1080.0 / 1920.0;

fn usage<T>(text: impl Into<String>) -> Result<T> {
    Err(AppError::Usage(text.into()))
}

fn rect(text: &str) -> Result<Rect> {
    let n: Vec<f64> = text
        .split(',')
        .filter_map(|p| p.trim().parse().ok())
        .collect();
    match n[..] {
        [x, y, w, h]
            if w > 0.0 && h > 0.0 && x >= 0.0 && y >= 0.0 && x + w <= 1.001 && y + h <= 1.001 =>
        {
            Ok(Rect { x, y, w, h })
        }
        _ => usage(format!(
            "{text:?} is not a rectangle: x,y,w,h as fractions from 0 to 1, inside the frame"
        )),
    }
}

fn r3(v: f64) -> f64 {
    (v * 1000.0).round() / 1000.0
}

/// `r` as wide as `w`, in its shape, about its middle (or about `cx`, `cy`), inside the picture.
fn sized(r: Rect, w: f64, cx: Option<f64>, cy: Option<f64>) -> Rect {
    let a = r.w / r.h;
    let w = w.clamp(0.03, a.min(1.0));
    let h = w / a;
    let (cx, cy) = (cx.unwrap_or(r.x + r.w / 2.0), cy.unwrap_or(r.y + r.h / 2.0));
    Rect {
        x: r3((cx - w / 2.0).clamp(0.0, 1.0 - w)),
        y: r3((cy - h / 2.0).clamp(0.0, 1.0 - h)),
        w: r3(w),
        h: r3(h),
    }
}

/// A stretch's length as it plays.
fn length(item: &Item, i: usize) -> f64 {
    let r = &item.ranges[i];
    (r.end - r.start) / r.speed
}

/// The layers to work on: a stretch's own (made from the video's when it has none), or the video's.
fn layers_of(item: &mut Item, range: Option<usize>) -> Result<&mut Vec<Layer>> {
    let Some(v) = item.vertical.as_mut() else {
        return usage("this video is wide, it has no layers: only an upright video (a short) has");
    };
    match range {
        None => Ok(&mut v.layers),
        Some(n) if n >= 1 && n <= item.ranges.len() => {
            let own = &mut item.ranges[n - 1].layers;
            if own.is_empty() {
                own.clone_from(&v.layers);
            }
            Ok(own)
        }
        Some(n) => usage(format!(
            "there is no stretch {n}: the video has {}",
            item.ranges.len()
        )),
    }
}

/// The layers fill the frame, as the editor's "Fill the frame": each the full width, one
/// under another in the order they stand, the cuts in the shapes of their places. A layer
/// hidden in the others keeps its cut.
fn fill(layers: &mut [Layer], src: (u32, u32)) {
    let (sw, sh) = (f64::from(src.0), f64::from(src.1));
    let high: Vec<f64> = layers
        .iter()
        .map(|l| FRAME / ((l.from.w * sw) / (l.from.h * sh)))
        .collect();
    let keep = layers
        .iter()
        .position(|l| l.only)
        .filter(|_| layers.len() > 1);
    let mine = keep.map_or(0.0, |k| high[k].min(1.0 - 0.1 * (layers.len() - 1) as f64));
    let rest: f64 = high
        .iter()
        .enumerate()
        .filter(|(i, _)| Some(*i) != keep)
        .map(|(_, v)| v)
        .sum();
    let mut order: Vec<usize> = (0..layers.len()).collect();
    order.sort_by(|a, b| layers[*a].to.y.total_cmp(&layers[*b].to.y));
    let mut y = 0.0;
    for i in order {
        let h = if Some(i) == keep {
            mine
        } else {
            (1.0 - mine) * high[i] / rest
        };
        let a = (FRAME / h) * sh / sw; // the cut's width over its height, as fractions
        let l = &mut layers[i];
        let area = l.from.w * l.from.h;
        let mut ch = (area / a).sqrt().min(1.0);
        let mut cw = ch * a;
        if cw > 1.0 {
            cw = 1.0;
            ch = 1.0 / a;
        }
        let shape = Rect {
            w: cw,
            h: ch,
            ..l.from
        };
        l.from = sized(
            shape,
            cw,
            Some(l.from.x + l.from.w / 2.0),
            Some(l.from.y + l.from.h / 2.0),
        );
        l.to = Rect {
            x: 0.0,
            y: r3(y),
            w: 1.0,
            h: r3(h.min(1.0 - y)),
        };
        if let Some(e) = l.end {
            l.end = Some(sized(
                Rect { w: cw, h: ch, ..e },
                e.w.min(cw),
                Some(e.x + e.w / 2.0),
                Some(e.y + e.h / 2.0),
            ));
        }
        for k in &mut l.keys {
            k.from = sized(
                Rect {
                    w: cw,
                    h: ch,
                    ..k.from
                },
                k.from.w.min(cw),
                Some(k.from.x + k.from.w / 2.0),
                Some(k.from.y + k.from.h / 2.0),
            );
            k.to = None; // and it stays there
        }
        y += h;
    }
}

fn show(item: &Item) {
    println!("{}  {:?}  {}", item.id, item.kind, item.title);
    let Some(v) = item.upright() else {
        println!("wide: no layers");
        return;
    };
    let say = |r: Rect| format!("{},{},{},{}", r3(r.x), r3(r.y), r3(r.w), r3(r.h));
    for (i, r) in item.ranges.iter().enumerate() {
        let len = length(item, i);
        let own = !r.layers.is_empty();
        println!(
            "stretch {}: {:.1} to {:.1} in the recording, plays {len:.1} s{}",
            i + 1,
            r.start,
            r.end,
            if own { ", its own layers" } else { "" }
        );
        let layers = if own { &r.layers } else { &v.layers };
        if layers.is_empty() {
            println!(
                "  no layers: {}",
                if v.fit {
                    "the whole picture over a blur"
                } else {
                    "one window of the picture"
                }
            );
        }
        for l in layers {
            let mut extra = String::new();
            if l.only {
                extra.push_str(", hidden in the others");
            }
            if l.fade_in > 0.0 {
                extra.push_str(&format!(", fades in {} s", l.fade_in));
            }
            if l.fade_out > 0.0 {
                extra.push_str(&format!(", fades out {} s", l.fade_out));
            }
            if l.blur > 0.0 {
                extra.push_str(&format!(", blur {}", l.blur));
            }
            println!(
                "  {}: cut {} place {}{extra}",
                l.name,
                say(l.from),
                say(l.to)
            );
            let key = |at: f64, r: Rect, more: String| {
                println!(
                    "    key at {:.1} s ({:.0}%): zoom {:.0}% middle {:.0},{:.0}{more}",
                    at * len,
                    at * 100.0,
                    l.from.w / r.w * 100.0,
                    (r.x + r.w / 2.0) * 100.0,
                    (r.y + r.h / 2.0) * 100.0
                );
            };
            for k in &l.keys {
                let mut more = String::new();
                if let Some(t) = k.to {
                    more.push_str(&format!(" place {}", say(t)));
                }
                if let Some(e) = k.ease {
                    more.push_str(&format!(" ease {e:?}").to_lowercase());
                }
                if let Some(v) = k.rotate {
                    more.push_str(&format!(" turn {v}"));
                }
                if let Some(v) = k.bright {
                    more.push_str(&format!(" light {v}"));
                }
                if let Some(v) = k.sat {
                    more.push_str(&format!(" colour {v}"));
                }
                key(k.at, k.from, more);
            }
            if let Some(e) = l.end.filter(|_| !l.keys.iter().any(|k| k.at >= 1.0)) {
                key(1.0, e, String::new());
            }
        }
    }
}

pub fn run(
    home: &Home,
    config_path: &Path,
    session: Option<&str>,
    action: Option<A>,
) -> Result<u8> {
    let config = Config::load(config_path)?;
    let dir = crate::session_dir(home, &config, session)?;
    let ctx = Ctx::open(home.clone(), config, &dir).map_err(AppError::Usage)?;
    let mut list = load_videos(&ctx);
    let find = |items: &[Item], id: &str| {
        items.iter().position(|i| i.id == id).ok_or_else(|| {
            AppError::Usage(format!(
                "there is no video {id}: `aftercast video list` shows them"
            ))
        })
    };
    let src = || {
        ctx.master()
            .map(|m| (m.width, m.height))
            .map_err(AppError::Usage)
    };
    let id = match action.unwrap_or(A::List) {
        A::List => {
            for item in &list.items {
                let len: f64 = (0..item.ranges.len()).map(|i| length(item, i)).sum();
                println!(
                    "{}  {:?}  {len:.0} s  {}{}",
                    item.id,
                    item.kind,
                    item.title,
                    if item.upright().is_some() {
                        "  (upright)"
                    } else {
                        ""
                    }
                );
            }
            return Ok(0);
        }
        A::Show { id } => {
            show(&list.items[find(&list.items, &id)?]);
            return Ok(0);
        }
        A::Frame { id, at } => {
            let item = &list.items[find(&list.items, &id)?];
            let (mut left, mut i) = (at.max(0.0), 0);
            while i + 1 < item.ranges.len() && left >= length(item, i) {
                left -= length(item, i);
                i += 1;
            }
            let (r, p) = (
                &item.ranges[i],
                (left / length(item, i).max(0.01)).clamp(0.0, 1.0),
            );
            let out = ctx.dir.join(format!("ai/frames/{id}_{at:.1}.jpg"));
            std::fs::create_dir_all(out.parent().expect("a folder"))
                .map_err(|e| AppError::Usage(e.to_string()))?;
            let graph = match item.framing(i) {
                Some((v, shown)) => format!("{};[v]scale=540:-2[o]", v.still(&shown, p, src()?)),
                None => "[0:v]scale=960:-2[o]".into(),
            };
            let run = Command::new("ffmpeg")
                .args([
                    "-v",
                    "error",
                    "-y",
                    "-ss",
                    &format!("{:.3}", r.start + p * (r.end - r.start)),
                    "-i",
                ])
                .arg(ctx.master_video().map_err(AppError::Usage)?)
                .args([
                    "-frames:v",
                    "1",
                    "-filter_complex",
                    &graph,
                    "-map",
                    "[o]",
                    "-q:v",
                    "4",
                ])
                .arg(&out)
                .output()
                .map_err(|e| AppError::Usage(format!("ffmpeg: {e}")))?;
            if !run.status.success() {
                return usage(format!(
                    "ffmpeg could not make the frame: {}",
                    String::from_utf8_lossy(&run.stderr).trim()
                ));
            }
            println!("{}", out.display());
            println!(
                "stretch {} at {:.0}% of it. Look at the picture before going on.",
                i + 1,
                p * 100.0
            );
            return Ok(0);
        }
        A::Fill { id, range } => {
            let i = find(&list.items, &id)?;
            let src = src()?;
            fill(layers_of(&mut list.items[i], range)?, src);
            id
        }
        A::Layer {
            id,
            name,
            range,
            cut,
            place,
            hide_in_others,
            fade_in,
            fade_out,
            blur,
            remove,
        } => {
            let i = find(&list.items, &id)?;
            let layers = layers_of(&mut list.items[i], range)?;
            let at = layers.iter().position(|l| l.name == name);
            if remove {
                let Some(at) = at else {
                    return usage(format!("there is no layer {name}"));
                };
                layers.remove(at);
            } else {
                let (cut, place) = (
                    cut.as_deref().map(rect).transpose()?,
                    place.as_deref().map(rect).transpose()?,
                );
                let at = match (at, cut, place) {
                    (Some(at), ..) => at,
                    (None, Some(from), Some(to)) => {
                        let made: Layer = serde_json::from_value(
                            serde_json::json!({ "name": name, "from": from, "to": to }),
                        )
                        .expect("a layer");
                        layers.push(made);
                        layers.len() - 1
                    }
                    _ => {
                        return usage(format!(
                            "there is no layer {name}: give --cut and --place to make it"
                        ));
                    }
                };
                let l = &mut layers[at];
                if let Some(r) = cut {
                    l.from = r;
                }
                if let Some(r) = place {
                    l.to = r;
                }
                if let Some(v) = hide_in_others {
                    l.only = v;
                }
                if let Some(v) = fade_in {
                    l.fade_in = v.max(0.0);
                }
                if let Some(v) = fade_out {
                    l.fade_out = v.max(0.0);
                }
                if let Some(v) = blur {
                    l.blur = v.max(0.0);
                }
            }
            id
        }
        A::Key {
            id,
            layer,
            at,
            range,
            zoom,
            x,
            y,
            cut,
            place,
            ease,
            turn,
            light,
            colour,
            remove,
        } => {
            let i = find(&list.items, &id)?;
            let item = &mut list.items[i];
            let p = match at.trim().strip_suffix('%') {
                Some(share) => share.trim().parse::<f64>().ok().map(|v| v / 100.0),
                None => {
                    let n = match (range, item.ranges.len()) {
                        (Some(n), len) if n >= 1 && n <= len => n - 1,
                        (None, 1) => 0,
                        _ => {
                            return usage(
                                "the video has several stretches: say which with --range, or give --at as a share (40%)",
                            );
                        }
                    };
                    at.trim()
                        .parse::<f64>()
                        .ok()
                        .map(|s| s / length(item, n).max(0.01))
                }
            };
            let Some(p) = p.map(|p| r3(p.clamp(0.0, 1.0))) else {
                return usage(format!(
                    "{at:?} is not a moment: seconds, or a share as 40%"
                ));
            };
            let ease = match ease.as_deref() {
                None => None,
                Some(e) => Some(
                    serde_json::from_value::<Ease>(serde_json::json!(e)).map_err(|_| {
                        AppError::Usage(format!(
                            "{e:?} is not a way to arrive: smooth, linear, in, out, cut"
                        ))
                    })?,
                ),
            };
            let (cut, place) = (
                cut.as_deref().map(rect).transpose()?,
                place.as_deref().map(rect).transpose()?,
            );
            let layers = layers_of(item, range)?;
            let Some(l) = layers.iter_mut().find(|l| l.name == layer) else {
                return usage(format!("there is no layer {layer}"));
            };
            // `end` is the short way to write a key at the end: as a key, like the others.
            if let Some(e) = l.end.take()
                && !l.keys.iter().any(|k| k.at >= 1.0)
            {
                l.keys.push(Key {
                    at: 1.0,
                    from: e,
                    to: None,
                    ease: None,
                    rotate: None,
                    bright: None,
                    sat: None,
                });
            }
            let there = l.keys.iter().position(|k| (k.at - p).abs() < 0.005);
            if remove {
                let Some(there) = there else {
                    return usage(format!("{layer} has no key at {at}"));
                };
                l.keys.remove(there);
            } else {
                let now = l.at(p); // as it is then, before this
                let view = match cut {
                    Some(r) => r,
                    None => sized(
                        now.from,
                        zoom.map_or(now.from.w, |z| l.from.w / (z.max(1.0) / 100.0)),
                        x.map(|v| v / 100.0),
                        y.map(|v| v / 100.0),
                    ),
                };
                if p <= 0.0 {
                    l.from = view;
                    if let Some(r) = place {
                        l.to = r;
                    }
                    if let Some(v) = turn {
                        l.rotate = v;
                    }
                    if let Some(v) = light {
                        l.bright = v.clamp(-1.0, 1.0);
                    }
                    if let Some(v) = colour {
                        l.sat = v.clamp(0.0, 3.0);
                    }
                } else {
                    let old = there.map(|i| l.keys.remove(i));
                    let keep = |new: Option<f64>, was: fn(&Key) -> Option<f64>| {
                        new.or(old.as_ref().and_then(was))
                    };
                    l.keys.push(Key {
                        at: p,
                        from: view,
                        to: place.or(old.as_ref().and_then(|k| k.to)),
                        ease: ease.or(old.as_ref().and_then(|k| k.ease)),
                        rotate: keep(turn, |k| k.rotate),
                        bright: keep(light.map(|v| v.clamp(-1.0, 1.0)), |k| k.bright),
                        sat: keep(colour.map(|v| v.clamp(0.0, 3.0)), |k| k.sat),
                    });
                    l.keys.sort_by(|a, b| a.at.total_cmp(&b.at));
                }
            }
            id
        }
    };
    ac_post::write_json(&ctx.dir.join(VIDEOS), &list).map_err(AppError::Usage)?;
    show(&list.items[find(&list.items, &id)?]);
    Ok(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layers_fill_the_frame_and_a_zoom_keeps_its_shape() {
        let layer = |name: &str, from: [f64; 4], only: bool| -> Layer {
            serde_json::from_value(serde_json::json!({
                "name": name, "only": only,
                "from": { "x": from[0], "y": from[1], "w": from[2], "h": from[3] },
                "to": { "x": 0.2, "y": if only { 0.6 } else { 0.1 }, "w": 0.5, "h": 0.2 },
            }))
            .unwrap()
        };
        let mut layers = vec![
            layer("screen", [0.0, 0.0, 0.7, 1.0], false),
            layer("camera", [0.75, 0.6, 0.2, 0.3], true),
        ];
        fill(&mut layers, (1920, 1080));
        let (s, c) = (&layers[0], &layers[1]);
        assert_eq!((s.to.x, s.to.y, s.to.w, c.to.w), (0.0, 0.0, 1.0, 1.0));
        assert!((s.to.h + c.to.h - 1.0).abs() < 0.005 && (c.to.y - s.to.h).abs() < 0.005);
        // each cut has the shape of its place, so nothing is stretched or left black
        for l in &layers {
            let (cut, place) = (
                l.from.w * 1920.0 / (l.from.h * 1080.0),
                l.to.w * 1080.0 / (l.to.h * 1920.0),
            );
            assert!(
                (cut / place - 1.0).abs() < 0.03,
                "{}: {cut} against {place}",
                l.name
            );
        }
        let z = sized(s.from, s.from.w / 2.0, Some(0.9), Some(0.5));
        assert!((z.w / z.h - s.from.w / s.from.h).abs() < 0.01 && z.x + z.w <= 1.0);
        assert!(rect("0,0,1.2,1").is_err() && rect("0.1,0.1,0.5,0.5").is_ok());
    }
}
