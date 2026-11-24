//! Series: named runs of numbered episodes, like YouTube playlists. The channel's own series
//! (`[channel]` in aftercast.toml) is the default one and keeps its counters in the top of
//! `state.toml`; every other series is a `[series.<slug>]` table there. The series that was
//! used last is the one commands pick when none is named.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::config::Config;
use crate::state::State;

/// An extra series as stored in `state.toml`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SeriesEntry {
    pub name: String,
    pub short: String,
    /// Folder name prefix before the episode number, e.g. `ml-ep`.
    pub prefix: String,
    pub next_episode: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_session: Option<PathBuf>,
}

impl Default for SeriesEntry {
    fn default() -> Self {
        Self {
            name: String::new(),
            short: String::new(),
            prefix: "ep".into(),
            next_episode: 1,
            last_session: None,
        }
    }
}

/// One series, whichever way it is stored.
#[derive(Debug, Clone, PartialEq)]
pub struct Series {
    pub slug: String,
    pub name: String,
    pub short: String,
    pub prefix: String,
    pub next_episode: u32,
    pub last_session: Option<PathBuf>,
}

/// Lowercase letters and digits joined by single hyphens: `"Rust Deep Dives!"` is
/// `rust-deep-dives`.
pub fn slugify(text: &str) -> String {
    text.to_lowercase()
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect::<Vec<_>>()
        .join("-")
}

/// The slug of the channel's own series.
pub fn default_slug(config: &Config) -> String {
    Some(slugify(&config.channel.short))
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "main".into())
}

/// A session's series name and short name.
pub fn names(home: &crate::Home, config: &Config, session_series: &str) -> (String, String) {
    let state = State::load(&home.state_file()).unwrap_or_default();
    let s = state.series_of(config, session_series);
    (s.name, s.short)
}

impl State {
    fn default_series(&self, config: &Config) -> Series {
        Series {
            slug: default_slug(config),
            name: config.channel.series.clone(),
            short: config.channel.short.clone(),
            prefix: config.channel.episode_prefix.clone(),
            next_episode: self.next_episode,
            last_session: self.last_session.clone(),
        }
    }

    /// Every series, the channel's own first.
    pub fn series_list(&self, config: &Config) -> Vec<Series> {
        let main = default_slug(config);
        std::iter::once(self.default_series(config))
            .chain(
                self.series
                    .iter()
                    .filter(|(slug, _)| **slug != main)
                    .map(|(slug, e)| Series {
                        slug: slug.clone(),
                        name: e.name.clone(),
                        short: e.short.clone(),
                        prefix: e.prefix.clone(),
                        next_episode: e.next_episode,
                        last_session: e.last_session.clone(),
                    }),
            )
            .collect()
    }

    /// A series by slug, short name or full name (case does not matter).
    pub fn series_find(&self, config: &Config, arg: &str) -> Option<Series> {
        let arg = arg.trim().to_lowercase();
        let all = self.series_list(config);
        all.iter()
            .find(|s| s.slug == arg || slugify(&arg) == s.slug)
            .or_else(|| {
                all.iter()
                    .find(|s| s.short.to_lowercase() == arg || s.name.to_lowercase() == arg)
            })
            .cloned()
    }

    /// The series a session belongs to: its `series` field, or the channel's own for sessions
    /// from before there were series.
    pub fn series_of(&self, config: &Config, session_series: &str) -> Series {
        self.series_find(config, session_series)
            .unwrap_or_else(|| self.default_series(config))
    }

    /// The series used last (or the channel's own when none was).
    pub fn series_current(&self, config: &Config) -> Series {
        self.current_series
            .as_deref()
            .and_then(|slug| self.series_find(config, slug))
            .unwrap_or_else(|| self.default_series(config))
    }

    /// Stores `series` back where it came from.
    pub fn series_put(&mut self, config: &Config, series: &Series) {
        if series.slug == default_slug(config) {
            self.next_episode = series.next_episode;
            self.last_session = series.last_session.clone();
        } else {
            self.series.insert(
                series.slug.clone(),
                SeriesEntry {
                    name: series.name.clone(),
                    short: series.short.clone(),
                    prefix: series.prefix.clone(),
                    next_episode: series.next_episode,
                    last_session: series.last_session.clone(),
                },
            );
        }
    }

    /// Adds a series. `short` defaults to the first letters of the name's words, `prefix`
    /// to `<slug>-ep`.
    pub fn series_add(
        &mut self,
        config: &Config,
        name: &str,
        short: Option<&str>,
        prefix: Option<&str>,
    ) -> Result<Series, String> {
        let name = name.trim();
        let slug = slugify(name);
        if slug.is_empty() {
            return Err(format!("{name:?} is not a usable series name"));
        }
        if self.series_find(config, &slug).is_some() || self.series_find(config, name).is_some() {
            return Err(format!("there is already a series {slug:?}"));
        }
        let short = short.map_or_else(
            || {
                name.split_whitespace()
                    .filter_map(|w| w.chars().next())
                    .collect::<String>()
                    .to_uppercase()
            },
            str::to_owned,
        );
        let series = Series {
            prefix: prefix.map_or_else(|| format!("{slug}-ep"), str::to_owned),
            slug,
            name: name.to_owned(),
            short,
            next_episode: 1,
            last_session: None,
        };
        self.series_put(config, &series);
        Ok(series)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slugs_and_lookup() {
        assert_eq!(slugify("Rust  Deep Dives!"), "rust-deep-dives");
        let config = Config::default();
        let mut state = State::default();
        assert_eq!(default_slug(&config), "idd");
        let ml = state
            .series_add(&config, "Rust Deep Dives", None, None)
            .unwrap();
        assert_eq!(
            (ml.short.as_str(), ml.prefix.as_str()),
            ("RDD", "rust-deep-dives-ep")
        );
        assert!(
            state
                .series_add(&config, "rust deep dives", None, None)
                .is_err()
        );
        assert!(state.series_add(&config, "IDD", None, None).is_err());
        assert_eq!(state.series_find(&config, "rdd").unwrap().slug, ml.slug);
        assert_eq!(state.series_list(&config).len(), 2);
        assert_eq!(state.series_current(&config).slug, "idd");

        state.current_series = Some(ml.slug.clone());
        let mut cur = state.series_current(&config);
        cur.next_episode = 5;
        state.series_put(&config, &cur);
        assert_eq!(state.series_find(&config, "rdd").unwrap().next_episode, 5);
        assert_eq!(state.next_episode, 1);

        let text = state.to_toml();
        assert_eq!(toml::from_str::<State>(&text).unwrap(), state);
    }
}
