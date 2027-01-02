//! What a change did, in plain words: the list of steps shows them.

use super::*;

/// Names the change in plain words, for the list of steps: what it did, and to what.
pub fn named(what: &Do, seq: &Sequence, after: &Sequence) -> String {
    let name = |id: &String| {
        let c = seq.clips.iter().find(|c| c.id == *id);
        c.map_or_else(|| "a clip".to_owned(), |c| c.name(24))
    };
    let all = |ids: &[String]| match ids {
        [one] => name(one),
        _ => format!("{} clips", ids.len()),
    };
    let track = |id: &str| {
        let t = seq.tracks.iter().find(|t| t.id == id);
        t.map_or(id.to_owned(), |t| t.name.clone())
    };
    let new = |what: &New| {
        let n = if what.text.is_empty() {
            &what.label
        } else {
            &what.text
        };
        short(n, 24)
    };
    // How much longer or shorter a clip is now.
    let longer = |id: &String| {
        let len = |s: &Sequence| {
            let c = s.clips.iter().find(|c| c.id == *id);
            c.map_or(0.0, |c| c.end - c.start)
        };
        let by = len(after) - len(seq);
        let way = if by < 0.0 { "Trimmed" } else { "Made longer:" };
        (by.abs() > 0.02).then(|| format!("{way} {} by {:.1} s", name(id), by.abs()))
    };
    match what {
        Do::Remove { ids, close: false } => format!("Removed {}", all(ids)),
        Do::Remove { ids, .. } => format!("Removed {} and closed the gap", all(ids)),
        Do::Split { ids, .. } => format!("Split {}", all(ids)),
        Do::Duplicate { ids } => format!("Copied {}", all(ids)),
        Do::Paste { clips, .. } => match &clips[..] {
            [one] => format!("Pasted {}", one.name(24)),
            _ => format!("Pasted {} clips", clips.len()),
        },
        Do::Speed { ids, speed, .. } => format!("{} at {}%", all(ids), (speed * 100.0).round()),
        Do::Freeze { id, .. } => format!("A still of {}", name(id)),
        Do::Fit { what, .. } => format!("Put in {}", new(what)),
        Do::Ways { ids, .. } => match ids.as_slice() {
            [one] => format!("Changed how {} comes in", name(one)),
            _ => format!("Changed how {} clips come in", ids.len()),
        },
        Do::Closer { size: None, .. } => "The recording as large everywhere".into(),
        Do::Closer { .. } => "Closer at every other cut".into(),
        Do::Move { id, .. } => format!("Moved {}", name(id)),
        Do::Scenes { id, .. } => format!("Found the cuts in {}", name(id)),
        Do::Captions { off: true, .. } => "Captions as the words have them".into(),
        Do::Captions { another: true, .. } => "Captions in one more language".into(),
        Do::Captions { .. } => "Made the captions clips".into(),
        Do::Join { ids } => format!("Joined {} captions", ids.len()),
        Do::ToLine { ids } if ids.len() == 1 => "Took a caption back to its line".into(),
        Do::ToLine { ids } => format!("Took {} captions back to their lines", ids.len()),
        Do::Hold { ids, .. } if ids.len() == 1 => "Held a caption longer".into(),
        Do::Hold { ids, .. } => format!("Held {} captions longer", ids.len()),
        Do::Rejoin { .. } => "Joined cuts again".into(),
        Do::PasteSome { ids, what, .. } => format!("Pasted {} on {}", what.join(", "), all(ids)),
        Do::Link { ids, on: true } => format!("Joined {} clips", ids.len()),
        Do::Link { .. } => "Let a picture and its sound go".into(),
        Do::Lead { id, sound } if *sound >= 0.0 => format!("Voice first: {}", name(id)),
        Do::Lead { id, .. } => format!("Picture first: {}", name(id)),
        Do::Step { id, .. } => format!("Brought {} in step", name(id)),
        Do::Song { id, length, .. } => {
            let at = length.round() as u64;
            format!("Made {} {}:{:02} long", name(id), at / 60, at % 60)
        }
        Do::Beats { ids, .. } => format!("Put {} on the beat", all(ids)),
        Do::Bus { ids, off, .. } => {
            let all: Vec<String> = ids.iter().map(|id| track(id)).collect();
            let what = if *off {
                "out of its group"
            } else {
                "in a group"
            };
            format!("Put {} {what}", all.join(", "))
        }
        Do::Cross { .. } => "Changed how two sounds cross".into(),
        Do::Group { ids, on: true } => format!("Grouped {} clips", ids.len()),
        Do::Group { .. } => "Took a group apart".into(),
        Do::Crop { id, .. } => format!("Cropped {}", name(id)),
        Do::Insert { what, .. } => format!("Put in {}", new(what)),
        Do::Overwrite { what, .. } => format!("Put {} over what was there", new(what)),
        Do::Lift { from, to, .. } => format!("Lifted out {:.1} s", to - from),
        Do::Extract { from, to, .. } => format!("Took out {:.1} s", to - from),
        Do::Wait { len: Some(len), .. } => format!("The voice waits {len:.1} s"),
        Do::Wait { .. } => "The voice does not wait".into(),
        Do::Marks { .. } => "Marked a stretch".into(),
        Do::Marker { id: Some(_), .. } => "Changed a marker".into(),
        Do::Marker { .. } => "Set a marker".into(),
        Do::Unmark { ids } if ids.len() == 1 => "Removed a marker".into(),
        Do::Unmark { ids } => format!("Removed {} markers", ids.len()),
        Do::Add { what, .. } => {
            format!("Added {}", new(what))
        }
        Do::Replace { id, .. } => format!("Swapped {}", name(id)),
        Do::Set { id, set } => format!("{} {}", changed(set), name(id)),
        Do::Track { id, set } => {
            let on = |k: &str| set.get(k).map(|v| v.as_bool() == Some(true));
            match (on("off"), on("lock")) {
                (Some(true), _) => format!("Switched off {}", track(id)),
                (Some(false), _) => format!("Switched on {}", track(id)),
                (_, Some(true)) => format!("Locked {}", track(id)),
                (_, Some(false)) => format!("Unlocked {}", track(id)),
                _ if set.contains_key("gain") => format!("Changed how loud {} is", track(id)),
                _ if set.contains_key("keys") => format!("Moved how loud {} is", track(id)),
                _ if set.contains_key("chain") || set.contains_key("pan") => {
                    format!("Changed how {} sounds", track(id))
                }
                _ => format!("Changed {}", track(id)),
            }
        }
        Do::Whole { set } => match set.keys().next().map(String::as_str) {
            Some("voice") => "Changed how loud your voice is".into(),
            Some("voice_off") => "Switched your voice off or on".into(),
            Some("voice_keys") => "Moved how loud your voice is".into(),
            Some("room") => "Changed the room's sound".into(),
            Some("voice_chain" | "voice_pan" | "voice_mix") => {
                "Changed how your voice sounds".into()
            }
            Some("whole") => "Changed how all of it sounds".into(),
            Some("tail") => "Moved the end of the video".into(),
            Some("size") => "Changed the size of the video".into(),
            _ => "Changed the whole video".into(),
        },
        Do::AddTrack { .. } => "Added a track".into(),
        Do::Edge { id, how, .. } => match how {
            How::Slip => format!("Slipped {}", name(id)),
            How::Slide => format!("Slid {}", name(id)),
            How::Roll => format!("Moved the cut at {}", name(id)),
            _ => longer(id).unwrap_or_else(|| format!("Trimmed {}", name(id))),
        },
        Do::ToPlayhead {
            ids,
            side: Side::Start,
            ..
        } => format!("Trimmed the start of {}", all(ids)),
        Do::ToPlayhead { ids, .. } => format!("Trimmed the end of {}", all(ids)),
        Do::CloseGaps { track: id, to, .. } => match to {
            Some(_) => format!("Closed a gap on {}", track(id)),
            None => format!("Closed the gaps on {}", track(id)),
        },
        Do::Lay { clips } => {
            if let [one] = &clips[..]
                && let Some(said) = longer(&one.id)
            {
                return said;
            }
            let ids: Vec<String> = clips.iter().map(|l| l.id.clone()).collect();
            format!("Moved {}", all(&ids))
        }
    }
}

/// What a change of fields does, before the clip's name.
fn changed(set: &Map<String, Value>) -> &'static str {
    let has = |names: &[&str]| names.iter().any(|n| set.contains_key(*n));
    if set.get("keys").is_some_and(|k| k.get("gain").is_some()) {
        return "Changed the loudness of";
    }
    match () {
        () if has(&["grade"]) => "Changed the colours of",
        () if has(&["text"]) => "Wrote",
        () if has(&[
            "gain", "fade_in", "fade_out", "duck", "pan", "loop", "chain",
        ]) =>
        {
            "Changed the sound of"
        }
        () if has(&["into", "out", "anim_in", "anim_out"]) => "Changed how it comes and goes:",
        () if has(&["keys", "move"]) => "Changed the movement of",
        () if has(&["place", "rotate", "tilt", "fit", "flip_x", "flip_y", "crop"]) => "Placed",
        () if has(&["label"]) => "Named",
        () => "Changed",
    }
}

/// At most `n` letters of the first line.
pub(super) fn short(text: &str, n: usize) -> String {
    let line = text.lines().next().unwrap_or_default().trim();
    match line.char_indices().nth(n) {
        Some((i, _)) => format!("{}...", line[..i].trim_end()),
        None => line.to_owned(),
    }
}
