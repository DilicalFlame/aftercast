//! The files of a project (`ai/media.json`): what each is, asked of it once, what you said
//! about it, how it is to be read, and the pieces of it that have a name.

use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::io::Read as _;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, LazyLock, Mutex, PoisonError};
use std::time::SystemTime;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};

use ac_post::Result;

pub const FILE: &str = "ai/media.json";
/// The colours a file or its note may have.
pub const COLOURS: [&str; 4] = crate::seq::COLOURS;
/// How much of a file its print is made of.
const HEAD: u64 = 1 << 20;
/// Files asked at once.
const AT_ONCE: usize = 8;

fn is<T: Default + PartialEq>(v: &T) -> bool {
    *v == T::default()
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Shelf {
    /// Folders of your own. The files stay where they are on the disk.
    #[serde(skip_serializing_if = "is")]
    pub folders: Vec<String>,
    /// By what the timeline calls them: `imports/walk.mp4`, a whole path, or `a12` of the library.
    pub files: BTreeMap<String, Entry>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Entry {
    #[serde(flatten)]
    pub facts: Facts,
    #[serde(skip_serializing_if = "is")]
    pub folder: String,
    /// 1 to 5.
    #[serde(skip_serializing_if = "is")]
    pub stars: u8,
    #[serde(skip_serializing_if = "is")]
    pub colour: String,
    #[serde(skip_serializing_if = "is")]
    pub note: String,
    #[serde(skip_serializing_if = "is")]
    pub read: Read,
    #[serde(skip_serializing_if = "is")]
    pub pieces: Vec<Piece>,
}

/// What a file says about itself.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Facts {
    pub kind: String,
    #[serde(skip_serializing_if = "is")]
    pub len: Option<f64>,
    #[serde(skip_serializing_if = "is")]
    pub w: Option<u32>,
    #[serde(skip_serializing_if = "is")]
    pub h: Option<u32>,
    #[serde(skip_serializing_if = "is")]
    pub fps: Option<f64>,
    /// How wide a pixel is against its height, when it is not square.
    #[serde(skip_serializing_if = "is")]
    pub pixel: Option<f64>,
    /// How many sound tracks it has.
    #[serde(skip_serializing_if = "is")]
    pub sounds: u32,
    /// Where it was, and how it is known again when it is gone: its size and the print of its
    /// beginning. When it was changed tells whether it has to be asked again.
    pub path: PathBuf,
    pub bytes: u64,
    pub changed: u64,
    pub print: String,
}

/// Said in place of what the file says.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Read {
    /// Pictures a second: one of 60 read as 30 lasts twice as long.
    #[serde(skip_serializing_if = "is")]
    pub fps: Option<f64>,
    #[serde(skip_serializing_if = "is")]
    pub pixel: Option<f64>,
    /// Turned to the right, in degrees: 90, 180 or 270.
    #[serde(skip_serializing_if = "is")]
    pub turn: u16,
    /// Which of its sound tracks is heard, from 0.
    #[serde(skip_serializing_if = "is")]
    pub sound: Option<u32>,
    /// `sd`, `hd` or `full`.
    #[serde(skip_serializing_if = "is")]
    pub colours: Option<String>,
}

/// A part of a file with a name of its own.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Piece {
    pub id: String,
    #[serde(default)]
    pub words: String,
    pub from: f64,
    pub to: f64,
}

/// How a clip's file is read, for the filters and the page.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Reading {
    /// Seconds of the file in a second of it as it is read.
    pub pace: f64,
    pub pixel: Option<f64>,
    pub turn: u16,
    pub sound: Option<u32>,
    pub colours: Option<String>,
}

impl Default for Reading {
    fn default() -> Self {
        Self {
            pace: 1.0,
            pixel: None,
            turn: 0,
            sound: None,
            colours: None,
        }
    }
}

impl Reading {
    /// The filters that make its picture what it is read as, each with its comma.
    pub fn filters(&self) -> String {
        let mut out = match self.colours.as_deref() {
            Some("sd") => {
                "setparams=colorspace=smpte170m:color_primaries=smpte170m:color_trc=smpte170m,"
            }
            Some("hd") => "setparams=colorspace=bt709:color_primaries=bt709:color_trc=bt709,",
            Some("full") => "setparams=range=pc,",
            _ => "",
        }
        .to_owned();
        if let Some(p) = self.pixel.filter(|p| *p != 1.0) {
            out += &format!("scale=trunc(iw*{p:.5}/2)*2:ih,setsar=1,");
        }
        out + match self.turn {
            90 => "transpose=1,",
            180 => "hflip,vflip,",
            270 => "transpose=2,",
            _ => "",
        }
    }
}

impl Entry {
    pub fn reading(&self) -> Reading {
        let (said, is) = (&self.read, &self.facts);
        let pace = said.fps.zip(is.fps).map_or(1.0, |(s, i)| s / i);
        Reading {
            pace: if pace.is_finite() && pace > 0.0 {
                pace
            } else {
                1.0
            },
            pixel: said.pixel.or(is.pixel),
            turn: said.turn,
            sound: said.sound.filter(|n| *n < is.sounds),
            colours: said.colours.clone(),
        }
    }

    /// How long it is as it is read.
    pub fn length(&self) -> Option<f64> {
        self.facts.len.map(|l| l / self.reading().pace)
    }

    fn check(&self) -> Result<()> {
        let r = &self.read;
        if self.stars > 5 {
            return Err("A file has up to five stars".into());
        }
        if !self.colour.is_empty() && !COLOURS.contains(&self.colour.as_str()) {
            return Err(format!("Its colour is one of {}", COLOURS.join(", ")));
        }
        if r.fps.is_some_and(|f| !(1.0..=480.0).contains(&f)) {
            return Err("A file has 1 to 480 pictures a second".into());
        }
        if r.pixel.is_some_and(|p| !(0.25..=4.0).contains(&p)) {
            return Err("A pixel is between 0.25 and 4 times as wide as it is high".into());
        }
        if ![0, 90, 180, 270].contains(&r.turn) {
            return Err("It is turned by 90, 180 or 270 degrees".into());
        }
        if r.colours
            .as_deref()
            .is_some_and(|c| !["sd", "hd", "full"].contains(&c))
        {
            return Err("Its colours are read as sd, hd or full".into());
        }
        if self
            .pieces
            .iter()
            .any(|p| p.to - p.from < 0.02 || p.from < 0.0)
        {
            return Err("A piece ends after it begins".into());
        }
        Ok(())
    }
}

/// What the timeline calls what a clip plays.
pub fn key(asset: Option<i64>, file: Option<&str>) -> Option<String> {
    asset
        .map(|id| format!("a{id}"))
        .or(file.map(|f| f.replace('\\', "/")))
}

/// The list as it was last written. Read again only when the file changed: every look at the
/// timeline asks for it.
pub fn load(dir: &Path) -> Result<Arc<Shelf>> {
    type Known = HashMap<PathBuf, (SystemTime, u64, Arc<Shelf>)>;
    static KNOWN: LazyLock<Mutex<Known>> = LazyLock::new(Mutex::default);
    let path = dir.join(FILE);
    let Ok(about) = path.metadata() else {
        return Ok(Arc::default());
    };
    let (at, len) = (
        about.modified().unwrap_or(SystemTime::UNIX_EPOCH),
        about.len(),
    );
    let known = || KNOWN.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some((a, l, shelf)) = known().get(&path)
        && (*a, *l) == (at, len)
    {
        return Ok(shelf.clone());
    }
    let shelf: Arc<Shelf> = Arc::new(ac_post::read_json(&path)?);
    known().insert(path, (at, len, shelf.clone()));
    Ok(shelf)
}

/// Changes the list: read, changed and written whole.
pub fn change<T>(dir: &Path, work: impl FnOnce(&mut Shelf) -> Result<T>) -> Result<T> {
    static ONE: Mutex<()> = Mutex::new(());
    let _one = ONE.lock().unwrap_or_else(PoisonError::into_inner);
    let was = load(dir)?;
    let mut shelf = Shelf::clone(&was);
    let done = work(&mut shelf)?;
    shelf.files.values().try_for_each(Entry::check)?;
    if shelf != *was {
        ac_post::write_json(&dir.join(FILE), &shelf)?;
    }
    Ok(done)
}

/// Sets fields of a file's entry by their names in the list; null takes one away.
pub fn set(dir: &Path, key: &str, set: &serde_json::Map<String, Value>) -> Result<()> {
    const MAY: [&str; 6] = ["folder", "stars", "colour", "note", "read", "pieces"];
    change(dir, |shelf| {
        let e = shelf
            .files
            .get_mut(key)
            .ok_or("This file is not one of the project")?;
        let mut v = serde_json::to_value(&*e).map_err(|e| e.to_string())?;
        for (k, x) in set {
            if !MAY.contains(&k.as_str()) {
                return Err(format!("{k} is not something you say about a file"));
            }
            v[k] = x.clone();
            if x.is_null() {
                v.as_object_mut().expect("an entry").remove(k);
            }
        }
        *e = serde_json::from_value(v).map_err(|e| format!("That does not fit: {e}"))?;
        Ok(())
    })
}

/// How a file of the project is read.
pub fn reading(dir: &Path, key: &str) -> Reading {
    let shelf = load(dir).unwrap_or_default();
    shelf.files.get(key).map(Entry::reading).unwrap_or_default()
}

/// Brings the list up to date with these files, by their key and where they are: what is new
/// or changed is asked what it is, what is gone stays known.
pub fn refresh(dir: &Path, ffprobe: &Path, files: &[(String, PathBuf)]) -> Result<Arc<Shelf>> {
    let was = load(dir)?;
    let due: Vec<&(String, PathBuf)> = files
        .iter()
        .filter(|(key, path)| {
            let Some((bytes, changed)) = stamp(path) else {
                return false;
            };
            let same = |e: &Entry| {
                (e.facts.bytes, e.facts.changed) == (bytes, changed) && e.facts.path == *path
            };
            !was.files.get(key).is_some_and(same)
        })
        .collect();
    if due.is_empty() {
        return Ok(was);
    }
    let found: Vec<(String, Facts)> = std::thread::scope(|s| {
        let size = due.len().div_ceil(AT_ONCE);
        let jobs: Vec<_> = (due.chunks(size))
            .map(|part| {
                s.spawn(move || -> Vec<(String, Facts)> {
                    let ask = |x: &&(String, PathBuf)| Some((x.0.clone(), ask(ffprobe, &x.1)?));
                    part.iter().filter_map(ask).collect()
                })
            })
            .collect();
        jobs.into_iter()
            .flat_map(|j| j.join().unwrap_or_default())
            .collect()
    });
    change(dir, |shelf| {
        for (key, facts) in found {
            shelf.files.entry(key).or_default().facts = facts;
        }
        Ok(())
    })?;
    load(dir)
}

fn stamp(path: &Path) -> Option<(u64, u64)> {
    let m = path.metadata().ok().filter(fs::Metadata::is_file)?;
    let at = m
        .modified()
        .ok()?
        .duration_since(SystemTime::UNIX_EPOCH)
        .ok()?;
    Some((m.len(), at.as_secs()))
}

/// The print of a file's first megabyte.
pub fn print(path: &Path) -> Option<String> {
    let mut head = Vec::new();
    fs::File::open(path)
        .ok()?
        .take(HEAD)
        .read_to_end(&mut head)
        .ok()?;
    let sum = Sha256::digest(&head);
    Some(sum.iter().take(12).map(|b| format!("{b:02x}")).collect())
}

/// `30000/1001` or `4:3` as a number.
fn part(v: &Value, by: char) -> Option<f64> {
    let (a, b) = v.as_str()?.split_once(by)?;
    let (a, b): (f64, f64) = (a.parse().ok()?, b.parse().ok()?);
    (a > 0.0 && b > 0.0).then(|| a / b)
}

fn ask(ffprobe: &Path, path: &Path) -> Option<Facts> {
    let kind = ac_library::assets::kind_of(path)?;
    let (bytes, changed) = stamp(path)?;
    let out = Command::new(ffprobe)
        .args(["-v", "error", "-of", "json", "-show_entries"])
        .arg("format=duration:stream=codec_type,width,height,avg_frame_rate,sample_aspect_ratio")
        .arg(path)
        .output()
        .ok()?;
    let v: Value = serde_json::from_slice(&out.stdout).ok()?;
    let none = Vec::new();
    let streams = v["streams"].as_array().unwrap_or(&none);
    let seen = streams.iter().find(|s| s["codec_type"] == "video");
    let size = |k: &str| seen.and_then(|s| s[k].as_u64()).map(|n| n as u32);
    let runs = matches!(kind, "video" | "audio");
    let len = v["format"]["duration"]
        .as_str()
        .and_then(|d| d.parse().ok());
    Some(Facts {
        kind: kind.into(),
        len: len.filter(|_| runs),
        w: size("width").filter(|_| kind != "audio"),
        h: size("height").filter(|_| kind != "audio"),
        fps: seen
            .and_then(|s| part(&s["avg_frame_rate"], '/'))
            .filter(|_| kind == "video"),
        pixel: (seen.and_then(|s| part(&s["sample_aspect_ratio"], ':')))
            .filter(|p| (p - 1.0).abs() > 0.002),
        sounds: streams
            .iter()
            .filter(|s| s["codec_type"] == "audio")
            .count() as u32,
        path: path.to_owned(),
        bytes,
        changed,
        print: print(path).unwrap_or_default(),
    })
}
