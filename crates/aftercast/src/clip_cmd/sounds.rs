//! How a track, a clip, the voice or the whole mix sounds, changed from the terminal: the same
//! chain the mixer of the editor changes.

use super::*;
use crate::cli::MixArgs;
use ac_render::seq::keys::pt;
use ac_render::seq::{Sequence, Step, factor, places, step, tone};

/// The change `args` ask for, of `id`: a track's, a clip's, `voice` or `whole`.
pub(super) fn change_of(
    s: &Sequence,
    id: &str,
    args: &MixArgs,
    more: Map<String, Value>,
) -> Words<Do> {
    let track = s.tracks.iter().find(|t| t.id == id);
    let clip = s.clips.iter().find(|c| c.id == id);
    let chain = match id {
        "voice" => &s.voice_chain,
        "whole" => &s.whole.chain,
        _ => (track.map(|t| &t.chain).or(clip.map(|c| &c.chain)))
            .ok_or_else(|| format!("There is no track or clip {id}"))?,
    };
    let chain = changed(chain, args)?;
    let gain = args.level.map(factor);
    let mut set = more;
    let mut put = |k: &str, v: Option<Value>| {
        if let Some(v) = v {
            set.insert(k.into(), v);
        }
    };
    let chain = chain.map(|c| serde_json::json!(c));
    let off = (args.on || args.off).then(|| args.off.into());
    match id {
        "voice" => {
            put("voice", gain.map(Value::from));
            put("voice_pan", args.pan.map(Value::from));
            put("voice_off", off);
            put("voice_chain", chain);
        }
        "whole" => {
            let mut whole = s.whole.clone();
            whole.gain = gain.unwrap_or(whole.gain);
            if let Some(c) = chain {
                whole.chain = serde_json::from_value(c).map_err(|e| e.to_string())?;
            }
            put("whole", Some(serde_json::json!(whole)));
        }
        _ => {
            put("gain", gain.map(Value::from));
            put("pan", args.pan.map(Value::from));
            put("chain", chain);
            if track.is_some() {
                put("off", off);
            }
        }
    }
    if set.is_empty() {
        return Err("Say what to change, like --level -6".into());
    }
    let id = id.to_owned();
    Ok(match (id.as_str(), track) {
        ("voice" | "whole", _) => Do::Whole { set },
        (_, Some(_)) => Do::Track { id, set },
        _ => Do::Set { id, set },
    })
}

/// A clip's line of loudness with these points in place of its own.
pub(super) fn line(s: &Sequence, id: String, at: &[String], off: bool) -> Words<Do> {
    let clip = s.clips.iter().find(|c| c.id == id);
    let mut keys = clip
        .ok_or_else(|| format!("There is no clip {id}"))?
        .keys
        .clone();
    let points: Option<Vec<_>> = (at.iter())
        .map(|p| {
            let (t, v) = p.split_once('=')?;
            Some(pt(t.trim().parse().ok()?, v.trim().parse().ok()?))
        })
        .collect();
    let points = points.ok_or("A point is seconds=dB, like --at 2=-18")?;
    if points.is_empty() && !off {
        return Err("Say where and how loud, like --at 2=-3 --at 4=-18".into());
    }
    keys.set("gain", points);
    let keys = match keys.is_empty() {
        true => Value::Null,
        false => serde_json::json!(keys),
    };
    let set = Map::from_iter([("keys".to_owned(), keys)]);
    Ok(Do::Set { id, set })
}

/// The chain with the steps that were asked for in it, none: as it is.
fn changed(chain: &[Step], args: &MixArgs) -> Words<Option<Vec<Step>>> {
    let mut out = chain.to_vec();
    let mut put = |s: Step| {
        out.retain(|o| o.name != s.name);
        out.push(s);
    };
    let of = |v: Value| v.as_object().cloned().unwrap_or_default();
    if let Some(words) = &args.tone {
        put(tone(words)?);
    }
    if let Some(a) = args.even {
        put(step("even", of(serde_json::json!({ "amount": a }))));
    }
    if args.sides.is_some() || args.width.is_some() {
        let mut v = Map::new();
        if let Some(how) = &args.sides {
            v.insert("how".into(), how.as_str().into());
        }
        if let Some(w) = args.width {
            v.insert("width".into(), w.into());
        }
        put(step("sides", v));
    }
    if let Some(words) = &args.place {
        let (name, much) = match words.split_once(':') {
            Some((n, a)) => (n, Some(a.parse::<f64>().map_err(|_| "Like --in hall:0.5")?)),
            None => (words.as_str(), None),
        };
        if !name.is_empty() && !places().any(|p| p == name) {
            let all: Vec<_> = places().collect();
            return Err(format!("{name}: the places are {}", all.join(", ")));
        }
        let mut v = Map::new();
        if !name.is_empty() {
            v.insert("in".into(), name.into());
        }
        if let Some(a) = much {
            v.insert("amount".into(), a.into());
        }
        put(step("place", v));
    }
    if let Some(words) = &args.echo {
        let (much, time) = words.split_once(':').unwrap_or((words, "0.3"));
        let number = |w: &str| w.parse::<f64>().map_err(|_| "Like --echo 0.4:0.25");
        let v = serde_json::json!({ "amount": number(much)?, "time": number(time)? });
        put(step("echo", of(v)));
    }
    for (name, a) in [("chorus", args.chorus), ("crush", args.crush)] {
        if let Some(a) = a {
            put(step(name, of(serde_json::json!({ "amount": a }))));
        }
    }
    let empty = |s: &Step| match s.name.as_str() {
        "even" | "echo" | "chorus" | "crush" => {
            s.values.get("amount").and_then(Value::as_f64) == Some(0.0)
        }
        _ => s.values.is_empty(),
    };
    out.retain(|s| !empty(s));
    Ok((out != chain).then_some(out))
}
