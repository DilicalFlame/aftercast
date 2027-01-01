//! Every action of the apps, in one table: its name, its words, where it works and its keys
//! (`defaults/actions.toml`), with the owner's own keys over them (`[keys]` of the config).

use std::collections::BTreeMap;
use std::sync::LazyLock;

use serde::{Deserialize, Serialize};

const TABLE: &str = include_str!("../defaults/actions.toml");

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Action {
    pub id: String,
    pub words: String,
    pub group: String,
    /// The places it works in.
    #[serde(rename = "in")]
    pub places: Vec<String>,
    /// `ctrl+shift+z`; the first is the one shown.
    #[serde(default)]
    pub keys: Vec<String>,
    /// Its keys in the set like Premiere Pro, where they are others.
    #[serde(default, skip_serializing)]
    pub premiere: Option<Vec<String>>,
    /// Other words it is found by.
    #[serde(default)]
    pub find: String,
}

/// `[keys]`: which set the keys come from, and those the owner changed.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Keys {
    /// `before` (Aftercast's own) or `premiere`.
    pub set: Set,
    /// By the action's id: its keys, one in a word or several in a list, or none at all.
    #[serde(flatten)]
    pub own: BTreeMap<String, Own>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Set {
    #[default]
    Before,
    Premiere,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(untagged)]
pub enum Own {
    One(String),
    Many(Vec<String>),
}

impl Own {
    fn list(&self) -> Vec<String> {
        match self {
            Own::One(k) if k.is_empty() => Vec::new(),
            Own::One(k) => vec![k.clone()],
            Own::Many(all) => all.clone(),
        }
    }
}

/// The table as it is written, before the owner's keys.
pub fn table() -> &'static [Action] {
    #[derive(Deserialize)]
    struct File {
        action: Vec<Action>,
    }
    static ALL: LazyLock<Vec<Action>> = LazyLock::new(|| {
        let file: File = toml::from_str(TABLE).expect("actions.toml reads");
        file.action
    });
    &ALL
}

/// Every action with the keys it has for this owner.
pub fn in_force(keys: &Keys) -> Vec<Action> {
    let set = |a: &Action| {
        let own = keys.own.get(&a.id).map(Own::list);
        own.unwrap_or_else(|| usual(a, keys.set))
    };
    table()
        .iter()
        .map(|a| Action {
            keys: set(a),
            ..a.clone()
        })
        .collect()
}

/// The keys of an action in a set.
pub fn usual(a: &Action, set: Set) -> Vec<String> {
    match (set, &a.premiere) {
        (Set::Premiere, Some(keys)) => keys.clone(),
        _ => a.keys.clone(),
    }
}

/// A key as the table writes it (`Shift + Ctrl + Z` is `ctrl+shift+z`), or why it is none.
pub fn tidy(key: &str) -> Result<String, String> {
    let lower = key.trim().to_lowercase();
    // The plus is a key too: "+" and "ctrl++".
    let (with, last) = match lower.strip_suffix('+') {
        Some(rest) => (rest.trim_end_matches('+').to_owned(), "+".to_owned()),
        None => match lower.rsplit_once('+') {
            Some((w, l)) => (w.to_owned(), l.trim().to_owned()),
            None => (String::new(), lower),
        },
    };
    let mut held = [false; 3];
    for w in with.split('+').map(str::trim).filter(|w| !w.is_empty()) {
        let i = ["ctrl", "alt", "shift"].iter().position(|m| *m == w);
        held[i.ok_or_else(|| format!("{w} is not ctrl, alt or shift"))?] = true;
    }
    if last.is_empty() || ["ctrl", "alt", "shift"].contains(&last.as_str()) {
        return Err(format!("{key:?} has no key in it"));
    }
    let names = ["ctrl+", "alt+", "shift+"];
    let with: String = (0..3).filter(|&i| held[i]).map(|i| names[i]).collect();
    Ok(with + &last)
}

/// The action that has `key` already in a place `of` works in too.
pub fn taken<'a>(all: &'a [Action], of: &Action, key: &str) -> Option<&'a Action> {
    all.iter().find(|a| {
        a.id != of.id
            && a.keys.iter().any(|k| k == key)
            && a.places.iter().any(|p| of.places.contains(p))
    })
}

/// Two actions with one key in one place, in words; none when the table is whole.
pub fn clash(all: &[Action]) -> Option<String> {
    all.iter().find_map(|a| {
        let key = a.keys.iter().find(|k| taken(all, a, k).is_some())?;
        let other = taken(all, a, key)?;
        Some(format!("{key} is both {:?} and {:?}", a.words, other.words))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_key_does_two_things_in_one_place() {
        for set in [Set::Before, Set::Premiere] {
            let keys = Keys {
                set,
                ..Keys::default()
            };
            let all = in_force(&keys);
            assert_eq!(clash(&all), None, "{set:?}");
            for a in &all {
                for k in &a.keys {
                    assert_eq!(tidy(k).as_ref(), Ok(k), "{}", a.id);
                }
                assert!(
                    a.id.bytes().all(|b| b.is_ascii_lowercase() || b == b'-'),
                    "{}",
                    a.id
                );
            }
        }
    }

    /// The editor looks in the closest place first (`app/src/ui/actions.svelte.js`).
    fn at(all: &[Action], places: &[&str], key: &str) -> String {
        let fits = |p: &&str| {
            let here = |a: &&Action| a.places.iter().any(|x| x == *p);
            let it = |a: &&Action| here(a) && a.keys.iter().any(|k| k == key);
            all.iter().find(it).map(|a| a.id.clone())
        };
        places.iter().find_map(fits).unwrap_or_default()
    }

    /// What each key of 1.8.0 did, by where the editor was.
    #[test]
    fn as_before_has_every_key_of_1_8() {
        let all = in_force(&Keys::default());
        let video = ["words", "video"];
        for (key, does) in [
            (",", "frame-back"),
            (".", "frame-on"),
            ("f", "fill-screen"),
            ("j", "backwards"),
            ("k", "play-toggle"),
            ("l", "faster"),
            ("arrowdown", "line-on"),
            ("arrowup", "line-back"),
            ("f2", "line-write"),
            ("space", "play"),
            ("arrowleft", "second-back"),
            ("shift+arrowleft", "five-back"),
            ("home", "to-start"),
            ("end", "to-end"),
            ("enter", "play-line"),
            ("x", "line-cut"),
            ("o", "original"),
            ("m", "mark"),
            ("[", "from-here"),
            ("]", "to-here"),
            ("+", "closer"),
            ("=", "closer"),
            ("-", "further"),
            ("0", "see-all"),
            ("ctrl+z", "undo"),
            ("ctrl+y", "redo"),
            ("ctrl+shift+z", "redo"),
            ("ctrl+v", "paste"),
            ("ctrl+shift+g", "ungroup"),
            ("escape", "let-go"),
        ] {
            assert_eq!(at(&all, &video, key), does, "{key}");
        }
        assert_eq!(at(&all, &["video"], "arrowdown"), "edge-on");
        for (key, does) in [
            ("delete", "pick-cut"),
            ("q", "pick-mute"),
            ("v", "pick-preview"),
            ("l", "pick-loop"),
            ("e", "pick-zoom"),
            ("j", "check-next"),
            ("k", "check-back"),
            ("ctrl+c", "copy"),
        ] {
            assert_eq!(at(&all, &["pick", "video"], key), does, "{key}");
        }
        for (key, does) in [
            ("delete", "clip-remove"),
            ("shift+delete", "clip-remove-close"),
            ("b", "clip-split"),
            ("g", "clip-key"),
            ("ctrl+d", "duplicate"),
            ("ctrl+g", "group"),
            ("j", "backwards"),
        ] {
            assert_eq!(at(&all, &["clip", "video"], key), does, "{key}");
        }
        for (key, does) in [
            ("j", "check-next"),
            ("k", "check-back"),
            ("c", "check-cut"),
            ("s", "check-keep"),
            ("p", "check-play"),
        ] {
            assert_eq!(at(&all, &["check", "video"], key), does, "{key}");
        }
        for (key, does) in [
            ("s", "stretch-split"),
            ("j", "short-back"),
            ("k", "play-toggle"),
        ] {
            assert_eq!(at(&all, &["shorts"], key), does, "{key}");
        }
    }

    #[test]
    fn the_owners_keys_lie_over_the_set() {
        let text = "set = \"premiere\"\nmark = [\"m\", \"shift+k\"]\nundo = \"\"\n";
        let keys: Keys = toml::from_str(text).unwrap();
        let all = in_force(&keys);
        let of = |id: &str| all.iter().find(|a| a.id == id).unwrap().keys.clone();
        assert_eq!(of("mark"), ["m", "shift+k"]);
        assert_eq!(of("from-here"), ["i"]);
        assert!(of("undo").is_empty());
        let here = all.iter().find(|a| a.id == "mark").unwrap();
        assert_eq!(taken(&all, here, "l").unwrap().id, "faster");
        assert_eq!(tidy("Shift + Ctrl + Z"), Ok("ctrl+shift+z".into()));
        assert_eq!(tidy("ctrl++"), Ok("ctrl++".into()));
        assert!(tidy("hyper+k").is_err() && tidy("ctrl").is_err());
    }
}
