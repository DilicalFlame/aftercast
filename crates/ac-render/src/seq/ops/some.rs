//! Some of what a clip has, given to others: its place and not its colours, say.

use super::*;

/// What is given by name, and the fields of a clip that is.
pub const SOME: [(&str, &[&str]); 8] = [
    (
        "place",
        &["place", "rotate", "tilt", "flip_x", "flip_y", "fit"],
    ),
    ("crop", &["crop"]),
    ("colours", &["grade", "opacity"]),
    ("speed", &["speed", "tape"]),
    (
        "sound",
        &["gain", "pan", "duck", "ducking", "pitch", "chain"],
    ),
    ("fades", &["fade_in", "fade_out"]),
    ("movement", &["move", "keys", "anim_in", "anim_out"]),
    ("transitions", &["into", "out"]),
];

/// Gives `ids` these of what `like` has; what it does not have is taken from them too. What
/// is not named is not touched.
pub(super) fn paste(
    s: &mut Sequence,
    b: &Bench,
    ids: &[String],
    like: &Clip,
    what: &[String],
) -> Result<()> {
    let from = serde_json::to_value(like).map_err(|e| e.to_string())?;
    for name in what {
        let found = SOME.iter().find(|(n, _)| n == name);
        let (_, fields) = found.ok_or_else(|| {
            let all: Vec<&str> = SOME.iter().map(|x| x.0).collect();
            format!("{name:?} is not one of {}", all.join(", "))
        })?;
        if name == "speed" {
            let run = ids.iter().filter(|id| find(s, id).is_ok_and(|c| b.runs(c)));
            let run: Vec<String> = run.cloned().collect();
            pace::speed(s, b, &run, like.rate(), false, Some(like.tape))?;
            continue;
        }
        let set: Map<String, Value> = (fields.iter())
            .map(|f| {
                (
                    (*f).to_owned(),
                    from.get(*f).cloned().unwrap_or(Value::Null),
                )
            })
            .collect();
        for id in ids {
            let c = find_mut(s, id)?;
            *c = with(c, &set, &[])?;
        }
    }
    match what.is_empty() || ids.is_empty() {
        true => Err("Choose what to paste, and the clips it is for".into()),
        false => Ok(()),
    }
}
