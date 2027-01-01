//! Words said while thinking, by language, and what the owner did with them: kept beside the
//! series' settings.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use ac_core::config::SeriesPost;
use serde::{Deserialize, Serialize};

use crate::{Ctx, Result};

/// Sounds that never mean anything, then words that may. Small letters, as
/// `edit::finds::norm` of ac-render leaves them.
const ENGLISH: [&[&str]; 2] = [
    &[
        "um", "umm", "ummm", "uh", "uhh", "uhm", "erm", "er", "hmm", "hm", "mm", "mmm", "ah", "ahh",
    ],
    &[
        "like",
        "you know",
        "i mean",
        "basically",
        "actually",
        "literally",
        "so",
        "right",
        "well",
        "okay",
        "ok",
        "sort of",
        "kind of",
    ],
];
const HINDI: [&[&str]; 2] = [
    &["उम", "उम्म", "अम", "अम्म", "हम्म", "हम", "अं", "आं", "एं", "ऊं"],
    &[
        "मतलब",
        "यानी",
        "यानि",
        "तो",
        "वो",
        "बस",
        "अच्छा",
        "देखो",
        "क्या बोलते हैं",
        "जैसे कि",
    ],
];
/// Hindi in Latin letters.
const HINGLISH: [&[&str]; 2] = [
    &[],
    &[
        "matlab", "yaani", "yani", "toh", "woh", "bas", "achha", "accha", "dekho", "jaise ki",
    ],
];

/// What was done with one of them: how often it was cut, and how often it was left.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Done {
    pub cut: u32,
    pub kept: u32,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Fillers {
    /// Words of the owner's own.
    pub also: Vec<String>,
    pub done: BTreeMap<String, Done>,
}

impl Fillers {
    /// The file of this project's series.
    pub fn path(ctx: &Ctx) -> Result<PathBuf> {
        let (path, _) = SeriesPost::of(&ctx.home, &ctx.config, &ctx.session.meta.series)
            .map_err(|e| e.to_string())?;
        Ok(path.with_file_name("fillers.json"))
    }

    pub fn load(path: &Path) -> Self {
        crate::read_json(path).unwrap_or_default()
    }

    /// Counts words as cut, or as left where they are.
    pub fn count(path: &Path, words: &[String], cut: bool) -> Result<()> {
        if words.is_empty() {
            return Ok(());
        }
        let mut all = Self::load(path);
        for w in words {
            let d = all.done.entry(w.clone()).or_default();
            *(if cut { &mut d.cut } else { &mut d.kept }) += 1;
        }
        crate::write_json(path, &all)
    }

    /// The words to look for in what is said in `language`, each with whether it is one for
    /// sure. What is mostly left is no longer sure, and then not looked for at all.
    pub fn words(&self, language: &str) -> Vec<(String, bool)> {
        let lists: &[[&[&str]; 2]] = match language {
            "en" => &[ENGLISH],
            "hi" => &[ENGLISH, HINDI, HINGLISH],
            _ => &[[ENGLISH[0], &[]]],
        };
        let mut out: Vec<(String, bool)> = lists
            .iter()
            .flat_map(|[sure, may]| {
                let sure = sure.iter().map(|w| ((*w).to_owned(), true));
                sure.chain(may.iter().map(|w| ((*w).to_owned(), false)))
            })
            .chain(self.also.iter().map(|w| (w.to_lowercase(), true)))
            .collect();
        out.retain_mut(|(w, sure)| {
            let d = self.done.get(w).copied().unwrap_or_default();
            *sure &= d.kept < 3 || d.kept <= d.cut;
            d.kept < 6 || d.kept <= 3 * d.cut
        });
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_left_again_and_again_is_not_asked_any_more() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("fillers.json");
        let sure = |w: &str| {
            let all = Fillers::load(&path).words("en");
            all.into_iter().find(|x| x.0 == w).map(|x| x.1)
        };
        assert_eq!(
            (sure("um"), sure("like"), sure("मतलब")),
            (Some(true), Some(false), None)
        );
        let um = ["um".to_owned()];
        for _ in 0..3 {
            Fillers::count(&path, &um, false).unwrap();
        }
        assert_eq!(sure("um"), Some(false));
        for _ in 0..3 {
            Fillers::count(&path, &um, false).unwrap();
        }
        assert_eq!(sure("um"), None);
        for _ in 0..6 {
            Fillers::count(&path, &um, true).unwrap();
        }
        assert_eq!(sure("um"), Some(true));
    }
}
