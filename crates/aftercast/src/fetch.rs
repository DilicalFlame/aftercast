//! Free sources the asset library downloads from (`aftercast assets fetch`). Each gives
//! items for a query, page by page, with the license and credit kept for every file.

use std::io::Read;
use std::time::Duration;

use clap::ValueEnum;
use reqwest::blocking::Client;
use serde_json::Value;

/// Files bigger than this are skipped (a whole film can be gigabytes).
pub const MAX_VIDEO: u64 = 400 << 20;
pub const MAX_OTHER: u64 = 60 << 20;

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum Source {
    /// Openverse: CC pictures from Flickr, Wikimedia and more (no key)
    OpenverseImages,
    /// Openverse: CC sounds and music (no key)
    OpenverseAudio,
    /// NASA's library: public domain pictures (no key)
    NasaImages,
    /// NASA's library: public domain videos (no key)
    NasaVideos,
    /// Prelinger Archives on the Internet Archive: public domain films, split into scenes (no key)
    ArchiveFilms,
}

impl Source {
    pub fn name(self) -> &'static str {
        match self {
            Self::OpenverseImages | Self::OpenverseAudio => "openverse",
            Self::NasaImages | Self::NasaVideos => "nasa",
            Self::ArchiveFilms => "archive",
        }
    }

    fn kind(self) -> &'static str {
        match self {
            Self::OpenverseImages | Self::NasaImages => "image",
            Self::OpenverseAudio => "audio",
            Self::NasaVideos | Self::ArchiveFilms => "video",
        }
    }
}

/// One file a source offers.
#[derive(Debug, Clone, Default)]
pub struct Item {
    pub id: String,
    /// Where the file is; for NASA the list of its sizes, read by [`resolve`].
    pub url: String,
    pub kind: &'static str,
    pub title: Option<String>,
    pub author: Option<String>,
    pub license: String,
    pub credit: Option<String>,
    pub page: Option<String>,
    pub tags: Vec<String>,
}

pub fn client() -> Client {
    Client::builder()
        .user_agent(concat!("aftercast/", env!("CARGO_PKG_VERSION")))
        .timeout(Duration::from_secs(600))
        .build()
        .expect("client")
}

/// GET as JSON, waiting once when the source asks to slow down.
fn json(client: &Client, url: &str, query: &[(&str, String)]) -> Result<Value, String> {
    for attempt in 0..2 {
        let r = client
            .get(url)
            .query(query)
            .send()
            .map_err(|e| format!("{url}: {e}"))?;
        if r.status().as_u16() == 429 && attempt == 0 {
            let wait = r
                .headers()
                .get("retry-after")
                .and_then(|v| v.to_str().ok()?.parse().ok())
                .unwrap_or(30u64)
                .min(120);
            eprintln!("\n  {url} asks to slow down; waiting {wait} s");
            std::thread::sleep(Duration::from_secs(wait));
            continue;
        }
        if !r.status().is_success() {
            return Err(format!("{url}: {}", r.status()));
        }
        return r.json().map_err(|e| format!("{url}: {e}"));
    }
    Err(format!("{url}: still asked to slow down; try again later"))
}

fn text(v: &Value) -> Option<String> {
    v.as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
}

/// One page of items for `query` (pages count from 1); empty when there are no more.
pub fn search(
    client: &Client,
    source: Source,
    query: &str,
    page: u32,
) -> Result<Vec<Item>, String> {
    match source {
        Source::OpenverseImages | Source::OpenverseAudio => {
            let what = if source == Source::OpenverseAudio {
                "audio"
            } else {
                "images"
            };
            let v = json(
                client,
                &format!("https://api.openverse.org/v1/{what}/"),
                &[
                    ("q", query.to_owned()),
                    // Commercial use and changes allowed: no NC, no ND (a crop is a change).
                    ("license_type", "commercial,modification".into()),
                    ("page_size", "20".into()),
                    ("page", page.to_string()),
                ],
            );
            // Openverse answers past its last page with an error.
            let v = match v {
                Err(e) if page > 1 && (e.contains("400") || e.contains("401")) => {
                    return Ok(vec![]);
                }
                v => v?,
            };
            Ok(v["results"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|r| {
                    let license = format!(
                        "{} {}",
                        r["license"].as_str()?,
                        r["license_version"].as_str().unwrap_or("")
                    );
                    let mut tags: Vec<String> = r["tags"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter_map(|t| text(&t["name"]))
                        .collect();
                    tags.sort();
                    tags.dedup();
                    Some(Item {
                        id: r["id"].as_str()?.to_owned(),
                        url: r["url"].as_str()?.to_owned(),
                        kind: source.kind(),
                        title: text(&r["title"]),
                        author: text(&r["creator"]),
                        credit: (!ac_library::assets::free(&license))
                            .then(|| text(&r["attribution"]))
                            .flatten(),
                        license: license.trim().to_owned(),
                        page: text(&r["foreign_landing_url"]),
                        tags,
                    })
                })
                .collect())
        }
        Source::NasaImages | Source::NasaVideos => {
            let v = json(
                client,
                "https://images-api.nasa.gov/search",
                &[
                    ("q", query.to_owned()),
                    ("media_type", source.kind().into()),
                    ("page_size", "50".into()),
                    ("page", page.to_string()),
                ],
            );
            let v = match v {
                Err(e) if page > 1 && e.contains("400") => return Ok(vec![]),
                v => v?,
            };
            Ok(v["collection"]["items"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|it| {
                    let d = &it["data"][0];
                    let id = d["nasa_id"].as_str()?.to_owned();
                    Some(Item {
                        page: Some(format!("https://images.nasa.gov/details/{id}")),
                        id,
                        url: it["href"].as_str()?.to_owned(),
                        kind: source.kind(),
                        title: text(&d["title"]),
                        author: text(&d["center"]).map(|c| format!("NASA {c}")),
                        license: "public domain (NASA)".into(),
                        credit: None,
                        tags: d["keywords"]
                            .as_array()
                            .into_iter()
                            .flatten()
                            .filter_map(text)
                            .collect(),
                    })
                })
                .collect())
        }
        Source::ArchiveFilms => {
            let rows = 50;
            let v = json(
                client,
                "https://archive.org/advancedsearch.php",
                &[
                    (
                        "q",
                        format!("collection:prelinger AND licenseurl:*publicdomain* AND ({query})"),
                    ),
                    ("fl[]", "identifier".into()),
                    ("fl[]", "title".into()),
                    ("fl[]", "creator".into()),
                    ("fl[]", "subject".into()),
                    ("rows", rows.to_string()),
                    ("page", page.to_string()),
                    ("output", "json".into()),
                ],
            )?;
            let list = |v: &Value| -> Vec<String> {
                match v {
                    Value::Array(a) => a.iter().filter_map(text).collect(),
                    v => text(v).into_iter().collect(),
                }
            };
            Ok(v["response"]["docs"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|d| {
                    let id = d["identifier"].as_str()?.to_owned();
                    Some(Item {
                        url: format!("https://archive.org/metadata/{id}"),
                        page: Some(format!("https://archive.org/details/{id}")),
                        id,
                        kind: "video",
                        title: text(&d["title"]),
                        author: list(&d["creator"]).into_iter().next(),
                        license: "public domain".into(),
                        credit: None,
                        tags: list(&d["subject"]),
                    })
                })
                .collect())
        }
    }
}

/// The file to download for an item, or None when it has none that fits.
pub fn resolve(client: &Client, source: Source, item: &Item) -> Result<Option<String>, String> {
    match source {
        Source::NasaImages | Source::NasaVideos => {
            let v = json(client, &item.url, &[])?;
            let urls: Vec<&str> = v
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .collect();
            let wanted: &[&str] = if source == Source::NasaVideos {
                &["~medium.mp4", "~small.mp4", "~mobile.mp4"]
            } else {
                &["~large.jpg", "~medium.jpg", "~orig.jpg"]
            };
            Ok(wanted
                .iter()
                .find_map(|w| urls.iter().find(|u| u.ends_with(w)))
                .map(|u| u.replacen("http://", "https://", 1)))
        }
        Source::ArchiveFilms => {
            let v = json(client, &item.url, &[])?;
            // The smallest MP4 the archive made of it.
            let best = v["files"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|f| {
                    let name = f["name"].as_str()?;
                    let size: u64 = f["size"].as_str()?.parse().ok()?;
                    (name.ends_with(".mp4") && size <= MAX_VIDEO).then_some((size, name))
                })
                .min();
            Ok(best.map(|(_, name)| {
                format!(
                    "https://archive.org/download/{}/{}",
                    item.id,
                    name.replace(' ', "%20")
                )
            }))
        }
        _ => Ok(Some(item.url.clone())),
    }
}

/// Downloads `url` to `to` (through a `.part` file); refuses files over `max` bytes.
pub fn download(client: &Client, url: &str, to: &std::path::Path, max: u64) -> Result<u64, String> {
    let mut r = client.get(url).send().map_err(|e| format!("{url}: {e}"))?;
    if !r.status().is_success() {
        return Err(format!("{url}: {}", r.status()));
    }
    if r.content_length().is_some_and(|n| n > max) {
        return Err(format!("{url}: larger than {} MB", max >> 20));
    }
    if let Some(dir) = to.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    let part = to.with_extension("part");
    let mut file = std::fs::File::create(&part).map_err(|e| format!("{}: {e}", part.display()))?;
    let n =
        std::io::copy(&mut (&mut r).take(max + 1), &mut file).map_err(|e| format!("{url}: {e}"))?;
    drop(file);
    if n > max {
        let _ = std::fs::remove_file(&part);
        return Err(format!("{url}: larger than {} MB", max >> 20));
    }
    std::fs::rename(&part, to).map_err(|e| format!("{}: {e}", to.display()))?;
    Ok(n)
}

/// The file's extension, from its URL, or what its kind usually is.
pub fn extension(url: &str, kind: &str) -> String {
    let path = url.split(['?', '#']).next().unwrap_or("");
    let last = path.rsplit('/').next().unwrap_or("");
    match last.rsplit_once('.') {
        Some((_, ext))
            if ac_library::assets::kind_of(std::path::Path::new(&format!("x.{ext}"))).is_some() =>
        {
            ext.to_ascii_lowercase()
        }
        _ => match kind {
            "video" => "mp4",
            "audio" => "mp3",
            _ => "jpg",
        }
        .into(),
    }
}

/// A query as a folder name: `City at night` -> `city-at-night`.
pub fn slug(s: &str) -> String {
    let s: String = s
        .to_lowercase()
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { '-' })
        .collect();
    s.split('-')
        .filter(|p| !p.is_empty())
        .collect::<Vec<_>>()
        .join("-")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_and_extensions() {
        assert_eq!(slug("City at Night!"), "city-at-night");
        assert_eq!(slug("बारिश rain"), "बारिश-rain");
        assert_eq!(extension("https://x/a/b.PNG?w=1", "image"), "png");
        assert_eq!(extension("https://x/a/b", "audio"), "mp3");
        assert_eq!(extension("https://x/a/b.php", "image"), "jpg");
    }
}
