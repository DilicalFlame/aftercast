//! OpenTimelineIO. Aftercast's own clips go along in its metadata, so that it reads them back
//! with what no other editor knows.

use super::*;
use serde_json::{Value, json};

/// The key of what only Aftercast reads.
pub(super) const OWN: &str = "aftercast";

/// Writes it twice: with its files as links, as the format has them, and as plain paths, for a
/// program that does not find the first.
pub(super) fn write(folder: &Path, film: &mut Film) -> Result<PathBuf> {
    cannot(film, true, true, false);
    let first = folder.join(format!("{}.otio", film.name));
    for (path, links) in [
        (first.clone(), true),
        (
            folder.join(format!("{} (plain paths).otio", film.name)),
            false,
        ),
    ] {
        let text = serde_json::to_string_pretty(&timeline(film, links)).expect("plain values");
        put(&path, &text)?;
    }
    Ok(first)
}

pub(super) fn timeline(film: &Film, links: bool) -> Value {
    let time = |frames: i64| json!({ "OTIO_SCHEMA": "RationalTime.1", "rate": film.rate.fps(), "value": frames as f64 });
    let span = |from: i64, len: i64| json!({ "OTIO_SCHEMA": "TimeRange.1", "start_time": time(from), "duration": time(len) });
    let gap = |len: i64| {
        json!({
            "OTIO_SCHEMA": "Gap.1", "name": "", "metadata": {}, "effects": [], "markers": [],
            "enabled": true, "source_range": span(0, len),
        })
    };
    let dissolve = |[before, after]: [i64; 2]| {
        json!({
            "OTIO_SCHEMA": "Transition.1", "name": "", "metadata": {},
            "transition_type": "SMPTE_Dissolve",
            "in_offset": time(before), "out_offset": time(after),
        })
    };
    let clip = |p: &Part, l: &Lane| {
        let f = &film.files[p.file];
        let long = match f.still {
            true => p.len,
            false => film.rate.frames(f.seconds),
        };
        let effect = (p.speed != 1.0).then(|| {
            let held = p.speed == 0.0;
            json!({
                "OTIO_SCHEMA": if held { "FreezeFrame.1" } else { "LinearTimeWarp.1" },
                "name": "", "metadata": {}, "time_scalar": p.speed,
                "effect_name": if held { "FreezeFrame" } else { "LinearTimeWarp" },
            })
        });
        let mut own = json!({
            "was": [p.at, p.len, p.from], "fps": film.rate.fps(), "speed": p.speed, "file": f.name, "edit": p.edit,
            "base": p.base, "track": l.track,
        });
        if let Some(c) = &p.clip {
            own["clip"] = json!(c);
        }
        if let Some(s) = &p.seg {
            own["seg"] = json!([s.start, s.end, s.speed]);
        }
        if p.again {
            own["again"] = json!(true);
        }
        json!({
            "OTIO_SCHEMA": "Clip.2", "name": p.name, "metadata": { OWN: own },
            "source_range": span(p.from, p.len), "effects": Vec::from_iter(effect),
            "markers": [], "enabled": true, "active_media_reference_key": "DEFAULT_MEDIA",
            "media_references": { "DEFAULT_MEDIA": {
                "OTIO_SCHEMA": "ExternalReference.1", "name": f.name, "metadata": {},
                "available_range": span(0, long), "available_image_bounds": null,
                "target_url": if links { link(&f.path) } else { f.path.to_string_lossy().into_owned() },
            } },
        })
    };
    let lane = |l: &Lane| {
        let (mut at, mut all) = (0, Vec::new());
        for p in &l.parts {
            if p.at > at {
                all.push(gap(p.at - at));
            }
            // A fade is a dissolve out of nothing, where there is nothing.
            let alone = p.at > at || (at == 0 && p.at == 0);
            let fade = (p.fade[0] > 0 && alone).then(|| [0, p.fade[0].min(p.len)]);
            if at == 0 && p.at == 0 && (p.into.is_some() || fade.is_some()) {
                all.push(gap(0));
            }
            all.extend(p.into.or(fade).map(dissolve));
            all.push(clip(p, l));
            at = p.end();
            let met = l.parts.iter().any(|n| n.at == at);
            let fade = (p.fade[1] > 0).then(|| [p.fade[1].min(p.len), 0]);
            if let Some(out) = p.out.or(fade).filter(|_| !met) {
                all.push(dissolve(out));
                all.push(gap(1));
                at += 1;
            }
        }
        // Long enough for the whole, so that a fade at the very end has where to go.
        if at < film.len {
            all.push(gap(film.len - at));
        }
        json!({
            "OTIO_SCHEMA": "Track.1", "name": l.name,
            "metadata": { OWN: { "track": l.track, "recorded": l.track.is_none() } },
            "source_range": null, "effects": [], "markers": [], "enabled": true,
            "kind": if l.sound { "Audio" } else { "Video" }, "children": all,
        })
    };
    let marks: Vec<Value> = (film.marks.iter())
        .map(|m| {
            let colour = match m.colour.as_str() {
                "blue" => "BLUE",
                "green" => "GREEN",
                "pink" => "PINK",
                _ => "YELLOW",
            };
            json!({
                "OTIO_SCHEMA": "Marker.2", "name": m.words, "comment": m.words, "metadata": {},
                "color": colour, "marked_range": span(m.at, m.len),
            })
        })
        .collect();
    json!({
        "OTIO_SCHEMA": "Timeline.1", "name": film.name,
        "metadata": { OWN: { "left": film.left, "rate": film.rate.fps(), "len": film.len } },
        "global_start_time": time(0),
        "tracks": {
            "OTIO_SCHEMA": "Stack.1", "name": "tracks", "metadata": {}, "source_range": null,
            "effects": [], "markers": marks, "enabled": true,
            "children": film.lanes.iter().map(lane).collect::<Vec<_>>(),
        },
    })
}

/// `file:///C:/a%20film.mp4`.
pub(super) fn link(path: &Path) -> String {
    let text = path.to_string_lossy().replace('\\', "/");
    let mut out = String::from("file://");
    if !text.starts_with('/') {
        out.push('/');
    }
    for b in text.bytes() {
        match b {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'/' | b':' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char);
            }
            b => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}
