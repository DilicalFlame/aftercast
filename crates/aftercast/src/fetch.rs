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

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "kebab-case")]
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
    /// Wikimedia Commons: freely licensed videos (no key)
    WikimediaVideos,
    /// Wikimedia Commons: freely licensed GIFs (no key)
    WikimediaGifs,
    /// Freesound: CC0 and CC BY sounds (key: `aftercast assets key freesound`)
    Freesound,
    /// Pixabay: free photos and illustrations (key: `aftercast assets key pixabay`)
    PixabayImages,
}

impl Source {
    pub fn name(self) -> &'static str {
        match self {
            Self::OpenverseImages | Self::OpenverseAudio => "openverse",
            Self::NasaImages | Self::NasaVideos => "nasa",
            Self::ArchiveFilms => "archive",
            Self::WikimediaVideos | Self::WikimediaGifs => "wikimedia",
            Self::Freesound => "freesound",
            Self::PixabayImages => "pixabay",
        }
    }

    /// The keyring entry of its API key, when it needs one.
    pub fn key(self) -> Option<crate::cli::KeySite> {
        match self {
            Self::Freesound => Some(crate::cli::KeySite::Freesound),
            Self::PixabayImages => Some(crate::cli::KeySite::Pixabay),
            _ => None,
        }
    }

    fn kind(self) -> &'static str {
        match self {
            Self::OpenverseImages | Self::NasaImages | Self::PixabayImages => "image",
            Self::OpenverseAudio | Self::Freesound => "audio",
            Self::NasaVideos | Self::ArchiveFilms | Self::WikimediaVideos => "video",
            Self::WikimediaGifs => "gif",
        }
    }
}

/// One file a source offers.
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct Item {
    pub id: String,
    /// Where the file is; for NASA and the archive where its list of files is, read by
    /// [`resolve`].
    pub url: String,
    pub kind: String,
    /// A small picture of it, to show before it is downloaded.
    #[serde(default)]
    pub preview: Option<String>,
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
            // reqwest's errors quote the whole URL, and the query holds the API key.
            .map_err(|e| format!("{url}: {}", e.without_url()))?;
        if r.status().as_u16() == 429 && attempt == 0 {
            let wait = r
                .headers()
                .get("retry-after")
                // Pixabay's name for it.
                .or_else(|| r.headers().get("x-ratelimit-reset"))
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
        return r.json().map_err(|e| format!("{url}: {}", e.without_url()));
    }
    Err(format!("{url}: still asked to slow down; try again later"))
}

fn text(v: &Value) -> Option<String> {
    v.as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
}

/// Text without HTML tags (Commons gives authors and descriptions as HTML).
fn plain(html: &str) -> String {
    let re = regex::Regex::new(r"<[^>]*>").expect("regex");
    re.replace_all(html, "")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// A short license name from a Creative Commons URL, or None for licenses that forbid
/// commercial use or changes.
fn cc_license(url: &str) -> Option<String> {
    if url.contains("publicdomain/zero") {
        return Some("cc0 1.0".into());
    }
    let rest = url.split("/licenses/").nth(1)?;
    let mut parts = rest.trim_end_matches('/').split('/');
    let (kind, version) = (parts.next()?, parts.next().unwrap_or(""));
    (!kind.contains("nc") && !kind.contains("nd")).then(|| format!("{kind} {version}"))
}

/// The copy of a Commons video to download: the largest Commons made of it up to 720p,
/// or the original when it is small; None for videos over 5 minutes.
fn commons_video(info: &Value) -> Option<&str> {
    if info["duration"].as_f64().is_some_and(|d| d > 300.0) {
        return None;
    }
    let copy = info["derivatives"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|d| Some((d["height"].as_u64()?, d["src"].as_str()?)))
        .filter(|(h, src)| (360..=720).contains(h) && !src.ends_with(".mov"))
        .max_by_key(|(h, _)| *h);
    match copy {
        Some((_, src)) => Some(src),
        None => info["url"]
            .as_str()
            .filter(|_| info["size"].as_u64().is_some_and(|s| s <= 150 << 20)),
    }
}

/// A Pixabay hit. It has no title, so its tags stand for one.
fn pixabay(r: &Value) -> Option<Item> {
    let tags = text(&r["tags"]);
    Some(Item {
        id: r["id"].as_i64()?.to_string(),
        // 1280 px on the long side; the original needs Pixabay's approval of the key.
        url: text(&r["largeImageURL"])?,
        preview: text(&r["webformatURL"]),
        kind: "image".into(),
        author: text(&r["user"]),
        license: "pixabay".into(),
        credit: None,
        page: text(&r["pageURL"]),
        tags: tags
            .iter()
            .flat_map(|t| t.split(", "))
            .map(str::to_owned)
            .collect(),
        title: tags,
    })
}

/// One page of items for `query` (pages count from 1); empty when there are no more.
pub fn search(
    client: &Client,
    source: Source,
    query: &str,
    page: u32,
    key: Option<&str>,
) -> Result<Vec<Item>, String> {
    match source {
        Source::WikimediaVideos | Source::WikimediaGifs => {
            let per = 20;
            let gifs = source == Source::WikimediaGifs;
            let info = if gifs { "imageinfo" } else { "videoinfo" };
            let filter = if gifs {
                "filemime:image/gif"
            } else {
                "filetype:video"
            };
            let v = json(
                client,
                "https://commons.wikimedia.org/w/api.php",
                &[
                    ("action", "query".into()),
                    ("generator", "search".into()),
                    ("gsrsearch", format!("{query} {filter}")),
                    ("gsrnamespace", "6".into()),
                    ("gsrlimit", per.to_string()),
                    ("gsroffset", ((page - 1) * per).to_string()),
                    // Videos come with smaller copies Commons made of them (derivatives).
                    ("prop", info.into()),
                    (
                        if gifs { "iiprop" } else { "viprop" },
                        "url|size|mime|extmetadata|derivatives".into(),
                    ),
                    (
                        if gifs {
                            "iiextmetadatafilter"
                        } else {
                            "viextmetadatafilter"
                        },
                        "LicenseShortName|Artist|AttributionRequired|ImageDescription|Categories"
                            .into(),
                    ),
                    (if gifs { "iiurlwidth" } else { "viurlwidth" }, "320".into()),
                    ("format", "json".into()),
                ],
            )?;
            let mut pages: Vec<&Value> = v["query"]["pages"]
                .as_object()
                .into_iter()
                .flat_map(|m| m.values())
                .collect();
            pages.sort_by_key(|p| p["index"].as_i64());
            Ok(pages
                .into_iter()
                .filter_map(|p| {
                    let ii = &p[info][0];
                    let url = if gifs {
                        ii["url"]
                            .as_str()
                            .filter(|_| ii["size"].as_u64().is_none_or(|s| s <= MAX_OTHER))?
                    } else {
                        commons_video(ii)?
                    };
                    let m = &ii["extmetadata"];
                    let field = |k: &str| text(&m[k]["value"]).map(|s| plain(&s));
                    let license = field("LicenseShortName")?;
                    let l = license.to_ascii_lowercase();
                    if l.contains("-nc") || l.contains("-nd") {
                        return None;
                    }
                    let title = p["title"]
                        .as_str()?
                        .trim_start_matches("File:")
                        .rsplit_once('.')
                        .map_or("", |(t, _)| t)
                        .to_owned();
                    let author = field("Artist");
                    let credit =
                        (field("AttributionRequired").as_deref() == Some("true")).then(|| {
                            format!(
                                "\"{title}\" by {}, {license}, via Wikimedia Commons",
                                author.as_deref().unwrap_or("unknown")
                            )
                        });
                    Some(Item {
                        id: p["pageid"].as_i64()?.to_string(),
                        url: url.to_owned(),
                        preview: text(&ii["thumburl"]),
                        kind: source.kind().into(),
                        title: Some(title),
                        author,
                        license,
                        credit,
                        page: text(&ii["descriptionurl"]),
                        tags: field("ImageDescription")
                            .into_iter()
                            .chain(field("Categories").map(|c| c.replace('|', ", ")))
                            .map(|t| t.chars().take(300).collect())
                            .collect(),
                    })
                })
                .collect())
        }
        Source::Freesound => {
            let key = key.ok_or("Freesound needs a key: run `aftercast assets key freesound`")?;
            let v = json(
                client,
                "https://freesound.org/apiv2/search/text/",
                &[
                    ("query", query.to_owned()),
                    ("page", page.to_string()),
                    ("page_size", "50".into()),
                    (
                        "fields",
                        "id,name,tags,license,username,previews,images,duration,url".into(),
                    ),
                    (
                        "filter",
                        "license:(\"Creative Commons 0\" OR \"Attribution\") duration:[0.5 TO 300]"
                            .into(),
                    ),
                    ("token", key.to_owned()),
                ],
            );
            let v = match v {
                Err(e) if page > 1 && e.contains("404") => return Ok(vec![]),
                v => v?,
            };
            Ok(v["results"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|r| {
                    let license = cc_license(r["license"].as_str()?)?;
                    let name = text(&r["name"])?;
                    let author = text(&r["username"]);
                    let page = text(&r["url"]);
                    Some(Item {
                        id: r["id"].as_i64()?.to_string(),
                        url: r["previews"]["preview-hq-mp3"].as_str()?.to_owned(),
                        preview: text(&r["images"]["waveform_m"]),
                        kind: "audio".into(),
                        credit: (!ac_library::assets::free(&license)).then(|| {
                            format!(
                                "\"{name}\" by {} ({}), {}",
                                author.as_deref().unwrap_or("unknown"),
                                page.as_deref().unwrap_or("freesound.org"),
                                license.to_uppercase()
                            )
                        }),
                        title: Some(name),
                        author,
                        license,
                        page,
                        tags: r["tags"]
                            .as_array()
                            .into_iter()
                            .flatten()
                            .filter_map(text)
                            .collect(),
                    })
                })
                .collect())
        }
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
                        url: flickr_large(r["url"].as_str()?),
                        preview: text(&r["thumbnail"]),
                        kind: source.kind().into(),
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
        Source::PixabayImages => {
            let key = key.ok_or("Pixabay needs a key: run `aftercast assets key pixabay`")?;
            let v = json(
                client,
                "https://pixabay.com/api/",
                &[
                    ("key", key.to_owned()),
                    // Pixabay takes at most 100 characters.
                    ("q", query.chars().take(100).collect()),
                    ("safesearch", "true".into()),
                    ("per_page", "50".into()),
                    ("page", page.to_string()),
                ],
            );
            // A page past the last one is an error.
            let v = match v {
                Err(e) if page > 1 && e.contains("400") => return Ok(vec![]),
                v => v?,
            };
            Ok(v["hits"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(pixabay)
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
                        preview: text(&it["links"][0]["href"]),
                        kind: source.kind().into(),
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
                        preview: Some(format!("https://archive.org/services/img/{id}")),
                        page: Some(format!("https://archive.org/details/{id}")),
                        id,
                        kind: "video".into(),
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

/// Openverse links a Flickr photo by its default copy, 500 px on its long side; `_b` is the
/// largest Flickr has up to 1024 px (the photo itself when smaller). Other links stay.
fn flickr_large(url: &str) -> String {
    let Some(rest) = url.strip_suffix(".jpg") else {
        return url.to_owned();
    };
    if !url.contains("staticflickr.com/") {
        return url.to_owned();
    }
    let name = rest.rsplit('/').next().unwrap_or("");
    let parts: Vec<&str> = name.split('_').collect();
    // id_secret.jpg, or id_secret_<size>.jpg
    let base = match parts.as_slice() {
        [_, _] => rest.to_owned(),
        [_, _, s] if s.len() == 1 => rest[..rest.len() - 2].to_owned(),
        _ => return url.to_owned(),
    };
    format!("{base}_b.jpg")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flickr_links_ask_for_the_large_copy() {
        let a = "https://live.staticflickr.com/925/43221817731_4f8fe8db62.jpg";
        assert_eq!(
            flickr_large(a),
            "https://live.staticflickr.com/925/43221817731_4f8fe8db62_b.jpg"
        );
        let m = "https://farm4.staticflickr.com/3098/3129884643_830a276f52_m.jpg";
        assert_eq!(
            flickr_large(m),
            "https://farm4.staticflickr.com/3098/3129884643_830a276f52_b.jpg"
        );
        let other = "https://upload.wikimedia.org/a/b/c.jpg";
        assert_eq!(flickr_large(other), other);
        let png = "https://live.staticflickr.com/1/2_3.png";
        assert_eq!(flickr_large(png), png);
    }

    #[test]
    fn pixabay_hits_become_items() {
        let i = pixabay(&serde_json::json!({
            "id": 195893, "tags": "blossom, bloom, flower",
            "largeImageURL": "https://pixabay.com/get/a_1280.jpg", "user": "Josch13"
        }))
        .unwrap();
        assert_eq!(i.id, "195893");
        assert_eq!(i.tags, ["blossom", "bloom", "flower"]);
        assert!(ac_library::assets::free(&i.license));
        assert!(pixabay(&serde_json::json!({"id": 1})).is_none());
    }

    #[test]
    fn names_and_extensions() {
        assert_eq!(slug("City at Night!"), "city-at-night");
        assert_eq!(slug("बारिश rain"), "बारिश-rain");
        assert_eq!(extension("https://x/a/b.PNG?w=1", "image"), "png");
        assert_eq!(extension("https://x/a/b", "audio"), "mp3");
        assert_eq!(extension("https://x/a/b.php", "image"), "jpg");
        assert_eq!(
            cc_license("http://creativecommons.org/publicdomain/zero/1.0/").as_deref(),
            Some("cc0 1.0")
        );
        assert_eq!(
            cc_license("https://creativecommons.org/licenses/by/4.0/").as_deref(),
            Some("by 4.0")
        );
        assert_eq!(
            cc_license("http://creativecommons.org/licenses/by-nc/3.0/"),
            None
        );
        let v: Value = serde_json::json!({
            "duration": 207.0, "url": "orig.webm", "size": 404_000_000u64,
            "derivatives": [
                {"height": 240, "src": "a.240p.webm"}, {"height": 360, "src": "b.360p.mov"},
                {"height": 480, "src": "c.480p.webm"}, {"height": 1080, "src": "d.1080p.webm"}
            ]
        });
        assert_eq!(commons_video(&v), Some("c.480p.webm"));
        assert_eq!(
            commons_video(&serde_json::json!({"duration": 400.0, "url": "x"})),
            None
        );
        assert_eq!(plain("<a href=\"x\">Nizil  Shah</a>"), "Nizil Shah");
    }
}
#[cfg(test)]
mod live_tmp {
    use super::*;
    #[test]
    #[ignore]
    fn live() {
        let s = Source::PixabayImages;
        let key = crate::assets_cmd::key_for(s).unwrap();
        let c = client();
        let a = search(&c, s, "yellow flower", 1, key.as_deref()).unwrap();
        println!("page1 {} {:?}", a.len(), a.first());
        println!("past end {:?}", search(&c, s, "yellow flower", 99, key.as_deref()).map(|v| v.len()));
        let to = std::env::temp_dir().join("aftercast-pixabay-tmp.jpg");
        println!("bytes {:?}", download(&c, &a[0].url, &to, MAX_OTHER));
        let _ = std::fs::remove_file(to);
        println!("bad key: {:?}", search(&c, s, "x", 1, Some("nope")));
    }
}
