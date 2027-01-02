//! What is put on a timeline: words, something of the library, a file with its sound.

use super::*;

pub(super) fn add(
    s: &mut Sequence,
    b: &Bench,
    n: &New,
    at: f64,
    track: Option<&str>,
) -> Result<()> {
    if let Some(id) = track
        && !s.tracks.iter().any(|t| t.id == id)
    {
        return Err(format!("There is no track {id}"));
    }
    let total = b.length(s);
    let label: String = n.label.chars().take(80).collect();
    if n.whole {
        let t = match scenes_track(s) {
            Some(t) => t.id.clone(),
            None => {
                s.tracks
                    .insert(0, Track::new("v1", TrackKind::Video, "Pictures"));
                "v1".into()
            }
        };
        let mut c = Clip::new(fresh(s, "c"), t, 0.0, 0.0);
        (c.asset, c.file, c.label) = (n.asset, n.file.clone(), label);
        b.lay(&mut c, 0.0, total);
        s.clips.push(c);
        return Ok(());
    }
    if !n.text.is_empty() {
        let t = match track {
            Some(t) => t.to_owned(),
            None => overlays(s, "Titles"),
        };
        if s.tracks
            .iter()
            .any(|x| x.id == t && x.kind == TrackKind::Words)
        {
            // A caption: until the next one comes, and not longer than it takes to read.
            let next = s.clips.iter().filter(|c| c.track == t).map(|c| b.start(c));
            let next = next.filter(|x| *x > at).fold(total, f64::min);
            let mut c = Clip::new(fresh(s, "c"), t, 0.0, 0.0);
            b.lay(&mut c, at, (at + 2.0).min(next).max(at + 0.1));
            c.text.clone_from(&n.text);
            s.clips.push(c);
            return Ok(());
        }
        let mut c = Clip::new(fresh(s, "t"), t, 0.0, 0.0);
        b.lay(&mut c, at, (at + 4.0).min(total).max(at + 0.1));
        (c.text, c.label) = (n.text.clone(), n.text.lines().next().unwrap_or("").into());
        c.place = Some([0.0, 0.72, 1.0, 0.0]);
        (c.fade_in, c.fade_out) = (0.3, 0.3);
        s.clips.push(c);
        return Ok(());
    }
    // A part of one of the library, chosen by its marks, is put in as a file is.
    if n.asset.is_some() && (n.from.is_some() || n.to.is_some()) {
        add_file(s, b, n, at, track, label)
    } else if n.asset.is_some() {
        add_asset(s, b, n, at, track, label)
    } else if n.file.is_some() {
        add_file(s, b, n, at, track, label)
    } else {
        Err("Say what to add: words, something from the library, or a file".into())
    }
}

/// One of the library: on its track for a few seconds, music to the end of the video.
fn add_asset(
    s: &mut Sequence,
    b: &Bench,
    n: &New,
    at: f64,
    track: Option<&str>,
    label: String,
) -> Result<()> {
    let total = b.length(s);
    let kind = n.kind.as_deref().unwrap_or("image");
    let want = match kind {
        "audio" => TrackKind::Audio,
        _ => TrackKind::Video,
    };
    let track = match track {
        Some(t) => t.to_owned(),
        None => {
            let scenes = scenes_track(s).map(|t| t.id.clone());
            let fits = |t: &&Track| t.kind == want && !t.lock && t.id != VOICEOVER;
            let at = s.tracks.iter().filter(fits);
            let id = match want {
                TrackKind::Audio => at.map(|t| t.id.clone()).next_back(),
                _ => at
                    .map(|t| t.id.clone())
                    .find(|t| Some(t) != scenes.as_ref()),
            };
            id.or(scenes).ok_or("There is no free track for it")?
        }
    };
    let on = s.tracks.iter().find(|t| t.id == track).map(|t| t.kind);
    let sound = on == Some(TrackKind::Audio);
    let music = match n.heard {
        Some(k) => sound && k == crate::listen::Kind::Music,
        None => track == "a3",
    };
    let len = match kind {
        _ if music => n.len.unwrap_or(60.0).min(total - at),
        _ if sound => n.len.unwrap_or(4.0).min(6.0),
        "video" => n.len.unwrap_or(6.0).min(10.0),
        "gif" => 4.0,
        _ => 5.0,
    };
    let mut c = Clip::new(fresh(s, if sound { "s" } else { "c" }), track, 0.0, 0.0);
    b.lay(&mut c, at, (at + len).min(total).max(at + 0.1));
    (c.asset, c.label, c.sound) = (n.asset, label, n.heard.filter(|_| sound));
    if kind == "image" {
        c.motion = Move::In;
    }
    if !sound && n.h > n.w {
        c.fit = Fit::Contain;
    }
    if music {
        (c.gain, c.duck, c.repeat) = (0.35, true, true);
        (c.fade_in, c.fade_out) = (1.0, 2.0);
    }
    if !sound && scenes_track(s).is_none_or(|t| t.id != c.track) {
        c.place = Some([0.62, 0.06, 0.33, 0.0]);
        (c.fade_in, c.fade_out) = (0.25, 0.25);
    }
    s.clips.push(c);
    Ok(())
}

/// A file of the project, all of it. A video brings its picture and, on a sound track, its
/// sound; the two move as one.
fn add_file(
    s: &mut Sequence,
    b: &Bench,
    n: &New,
    mut at: f64,
    track: Option<&str>,
    label: String,
) -> Result<()> {
    let total = b.length(s);
    if track == Some(VOICEOVER) && !n.here {
        at = at.max(total); // over the recording, it is the voice
    }
    if at >= total - 0.2 {
        at = total;
    }
    let from = n.from.unwrap_or(0.0).max(0.0);
    let (speed, all) = (n.speed.unwrap_or(1.0), n.len.unwrap_or(5.0));
    let len = (n
        .to
        .map_or(all, |t| if n.len.is_some() { t.min(all) } else { t })
        - from)
        / speed;
    if len < 0.02 {
        return Err("The part of the file ends before it begins".into());
    }
    let on = track.and_then(|id| s.tracks.iter().find(|t| t.id == id));
    let on = on.map(|t| (t.id.clone(), t.kind));
    let heard = matches!(on, Some((_, TrackKind::Audio)));
    let kind = n.kind.as_deref().unwrap_or("image");
    let mut made: Vec<Clip> = Vec::new();
    let lay = |id: String, track: String| {
        let mut c = Clip::new(id, track, 0.0, 0.0);
        b.lay(&mut c, at, at + len);
        (c.asset, c.file, c.label) = (n.asset, n.file.clone(), label.clone());
        (c.from, c.speed) = (ms(from), fine(speed));
        c
    };
    if kind != "audio" && !heard {
        let t = match &on {
            Some((id, _)) => id.clone(),
            None => overlays(s, "Overlays"),
        };
        // Among the scenes it is one, and fills the frame.
        let scenes = s.tracks.iter().rfind(|t| t.kind == TrackKind::Video);
        let scene = scenes.is_some_and(|s| s.id == t);
        let mut c = lay(fresh(s, "c"), t);
        if kind == "video" || scene {
            c.fit = Fit::Contain;
        } else {
            c.place = Some([0.2, 0.2, 0.6, 0.0]);
        }
        made.push(c);
    }
    if kind == "audio" || (kind == "video" && n.sound) {
        let t = match on {
            Some((id, TrackKind::Audio)) => id,
            _ => {
                if !s.tracks.iter().any(|t| t.id == "a4") {
                    s.tracks.push(Track::new("a4", TrackKind::Audio, "Audio"));
                }
                "a4".into()
            }
        };
        let mut c = lay(fresh(s, "s"), t);
        c.sound = n.heard;
        made.push(c);
    }
    if made.is_empty() {
        return Err("It has no sound for a sound track".into());
    }
    if made.len() > 1 {
        let l = fresh(s, "l");
        for c in &mut made {
            c.link = Some(l.clone());
        }
    }
    s.clips.extend(made);
    grow(s, b, at + len);
    Ok(())
}
