//! `aftercast clip`: changes to the timeline, the same ones the editor makes
//! (`ac_render::seq::ops`), and the one place where a change is made to a project.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{LazyLock, Mutex, PoisonError};
use std::time::SystemTime;

use ac_core::config::Config;
use ac_core::home::Home;
use ac_post::Ctx;
use ac_render::edit::{self, Seg};
use ac_render::seq::ops::{self, Bench, Do, How, New, Side, Source};
use ac_render::seq::{self, Clip, MediaKind};
use serde_json::{Map, Value};

use crate::cli::ClipAction as A;
use crate::error::{AppError, Result};
use crate::{assets_cmd, board_cmd};

type Words<T> = std::result::Result<T, String>;

/// What a change did: the clips it made, and its name in plain words.
pub struct Done {
    pub made: Vec<String>,
    pub name: String,
}

/// Makes a change to the project's timeline. `original`: its times are seconds of the
/// recording as it was made, with nothing cut out.
pub fn change(home: &Home, ctx: &mut Ctx, what: &Do, original: bool) -> Words<Done> {
    let recorded = ctx.master()?.duration_s;
    let plan = if original {
        vec![Seg {
            start: 0.0,
            end: recorded,
            speed: 1.0,
        }]
    } else {
        edit::plan_for(ctx)?
    };
    let before = seq::load(&ctx.dir)?;
    let (dir, ffprobe) = (&ctx.dir, ctx.config.paths.ffmpeg.with_file_name("ffprobe"));
    let source = |c: &Clip| source(home, dir, &ffprobe, c);
    let bench = Bench {
        plan: &plan,
        recorded,
        source: &source,
    };
    let after = ops::apply(&before, &bench, what)?;
    seq::save(dir, &after)?;
    Ok(Done {
        made: made(&before, &after),
        name: ops::named(what, &before, &after),
    })
}

/// The clips of `after` that `before` does not have.
pub fn made(before: &seq::Sequence, after: &seq::Sequence) -> Vec<String> {
    let old = |id: &str| before.clips.iter().any(|c| c.id == id);
    let new = after.clips.iter().filter(|c| !old(&c.id));
    new.map(|c| c.id.clone()).collect()
}

/// What a clip plays, looked up in the library or on the disk.
pub fn source(home: &Home, dir: &Path, ffprobe: &Path, c: &Clip) -> Option<Source> {
    if let Some(id) = c.asset {
        let a = assets_cmd::open(home).ok()?.get(id).ok().flatten()?;
        return Some(Source {
            kind: board_cmd::kind(&a.kind),
            len: a.length(),
        });
    }
    let path = dir.join(c.file.as_ref()?);
    let kind = board_cmd::kind(ac_library::assets::kind_of(&path)?);
    let runs = matches!(kind, MediaKind::Video | MediaKind::Audio);
    Some(Source {
        kind,
        len: runs.then(|| length(ffprobe, &path)).flatten(),
    })
}

/// How long a video or a sound is. Asked of a file once while the program runs, and again
/// when the file changed.
pub fn length(ffprobe: &Path, path: &Path) -> Option<f64> {
    type Known = HashMap<(PathBuf, u64, Option<SystemTime>), Option<f64>>;
    static KNOWN: LazyLock<Mutex<Known>> = LazyLock::new(Mutex::default);
    let about = path.metadata().ok()?;
    let key = (path.to_owned(), about.len(), about.modified().ok());
    let known = || KNOWN.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(len) = known().get(&key) {
        return *len;
    }
    let out = Command::new(ffprobe)
        .args(["-v", "error", "-show_entries", "format=duration"])
        .args(["-of", "csv=p=0"])
        .arg(path)
        .output()
        .ok()?;
    let len = String::from_utf8_lossy(&out.stdout).trim().parse().ok();
    known().insert(key, len);
    len
}

fn usage(msg: impl Into<String>) -> AppError {
    AppError::Usage(msg.into())
}

fn time(text: &str) -> Result<f64> {
    board_cmd::clock(text)
        .filter(|t| t.is_finite() && *t >= 0.0)
        .ok_or_else(|| usage(format!("{text:?} is not a time: seconds, or 1:02:03")))
}

/// `name=value` pairs as fields; a value that is no JSON is words, an empty one takes the
/// field away.
fn fields(pairs: &[String]) -> Result<Map<String, Value>> {
    let mut out = Map::new();
    for p in pairs {
        let (k, v) = p
            .split_once('=')
            .ok_or_else(|| usage(format!("{p:?}: want name=value")))?;
        let v = match v {
            "" => Value::Null,
            v => serde_json::from_str(v).unwrap_or_else(|_| v.into()),
        };
        out.insert(k.to_owned(), v);
    }
    Ok(out)
}

pub fn run(home: &Home, config_path: &Path, session: Option<&str>, action: A) -> Result<u8> {
    let config = Config::load(config_path)?;
    let dir = crate::session_dir(home, &config, session)?;
    let mut ctx = Ctx::open(home.clone(), config, &dir).map_err(usage)?;
    let what = match action {
        A::List => return list(&mut ctx),
        A::Remove { ids, close } => Do::Remove { ids, close },
        A::Split { ids, at } => Do::Split {
            ids,
            at: time(&at)?,
        },
        A::Trim {
            ids,
            start_at,
            end_at,
        } => {
            let at = time(
                start_at
                    .as_deref()
                    .or(end_at.as_deref())
                    .unwrap_or_default(),
            )?;
            let side = match start_at {
                Some(_) => Side::Start,
                None => Side::End,
            };
            if ids.is_empty() {
                return trim_voice(&mut ctx, at, side);
            }
            Do::ToPlayhead { ids, side, at }
        }
        A::Ripple { id, end, start } => Do::Edge {
            id,
            side: match start {
                Some(_) => Side::Start,
                None => Side::End,
            },
            to: time(start.or(end).as_deref().unwrap_or_default())?,
            how: How::Ripple,
        },
        A::Roll { id, by, start } => {
            let side = if start { Side::Start } else { Side::End };
            let [a, b, _] = stands(&mut ctx, &id)?;
            let to = by + if start { a } else { b };
            let how = How::Roll;
            Do::Edge { id, side, to, how }
        }
        A::Slip { id, by } => Do::Edge {
            to: stands(&mut ctx, &id)?[2] + by,
            id,
            side: Side::Start,
            how: How::Slip,
        },
        A::Slide { id, by } => Do::Edge {
            to: stands(&mut ctx, &id)?[0] + by,
            id,
            side: Side::Start,
            how: How::Slide,
        },
        A::CloseGaps { track, from, to } => Do::CloseGaps {
            track,
            from: time(&from)?,
            to: to.as_deref().map(time).transpose()?,
        },
        A::Duplicate { ids } => Do::Duplicate { ids },
        A::Group { ids, apart } => Do::Group { ids, on: !apart },
        A::Replace { id, asset } => Do::Replace {
            id,
            asset,
            label: asset_new(home, asset)?.label,
        },
        A::Set { id, fields: f } => Do::Set {
            id,
            set: fields(&f)?,
        },
        A::Track { id, fields: f } => Do::Track {
            id,
            set: fields(&f)?,
        },
        A::Add {
            what,
            at,
            track,
            text,
        } => Do::Add {
            what: if text {
                New {
                    text: what,
                    ..New::default()
                }
            } else if let Some(id) = what.strip_prefix('a').and_then(|n| n.parse().ok()) {
                asset_new(home, id)?
            } else {
                file_new(&ctx, &what)?
            },
            at: time(&at)?,
            track,
        },
        A::Do { json } => serde_json::from_str(&json).map_err(|e| usage(e.to_string()))?,
    };
    let done = change(home, &mut ctx, &what, false).map_err(usage)?;
    println!("{}", done.name);
    for id in done.made {
        println!("made {id}");
    }
    Ok(ac_core::exit::OK)
}

/// Where a clip starts and ends in the edit, and where in its source it begins.
fn stands(ctx: &mut Ctx, id: &str) -> Result<[f64; 3]> {
    let s = seq::load(&ctx.dir).map_err(usage)?;
    let bench = Bench {
        plan: &edit::plan_for(ctx).map_err(usage)?,
        recorded: ctx.master().map_err(usage)?.duration_s,
        source: &|_| None,
    };
    let c = s.clips.iter().find(|c| c.id == id);
    let c = c.ok_or_else(|| usage(format!("There is no clip {id} on the timeline")))?;
    Ok([bench.edit(c.start), bench.edit(c.end), c.from])
}

/// With no clip named, the voice is trimmed: a cut of the recording, never the timeline's.
fn trim_voice(ctx: &mut Ctx, at: f64, side: Side) -> Result<u8> {
    let lines: edit::Chunks =
        ac_post::read_json(&ctx.derived("chunks.json")).map_err(|e| usage(e.to_string()))?;
    let plan = edit::plan_for(ctx).map_err(usage)?;
    let bench = Bench {
        plan: &plan,
        recorded: f64::INFINITY,
        source: &|_| None,
    };
    let range = edit::beside(&lines.chunks, bench.rec(at), side == Side::Start, true);
    let range = range.map_err(usage)?;
    let why = "trimmed to the playhead";
    edit::push(&ctx.dir, why, vec![range], edit::Kind::Cut).map_err(usage)?;
    println!("Cut {:.2} s of what you said", range[1] - range[0]);
    Ok(ac_core::exit::OK)
}

/// An asset of the library as something to add.
fn asset_new(home: &Home, id: i64) -> Result<New> {
    let found = assets_cmd::open(home).map_err(usage)?.get(id);
    let a = found
        .map_err(|e| usage(e.to_string()))?
        .ok_or_else(|| usage(format!("no asset {id} in the library")))?;
    Ok(New {
        asset: Some(id),
        len: a.length(),
        w: a.width.map(|w| w as f64),
        h: a.height.map(|h| h as f64),
        kind: Some(a.kind),
        label: a.caption.or(a.title).unwrap_or_default(),
        ..New::default()
    })
}

/// A file as something to add: one of the project by its name in it, or any other by its
/// whole path.
fn file_new(ctx: &Ctx, file: &str) -> Result<New> {
    let path = ctx.dir.join(file);
    if !path.is_file() {
        return Err(usage(format!("{}: there is no such file", path.display())));
    }
    let kind = ac_library::assets::kind_of(&path)
        .ok_or_else(|| usage("only video, sound and picture files"))?;
    let ffprobe = ctx.config.paths.ffmpeg.with_file_name("ffprobe");
    let heard = Command::new(&ffprobe)
        .args(["-v", "error", "-select_streams", "a:0"])
        .args(["-show_entries", "stream=codec_type", "-of", "csv=p=0"])
        .arg(&path)
        .output()
        .is_ok_and(|o| o.stdout.starts_with(b"audio"));
    Ok(New {
        file: Some(file.replace('\\', "/")),
        label: path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default(),
        len: length(&ffprobe, &path).filter(|_| kind != "image"),
        kind: Some(kind.into()),
        sound: heard,
        ..New::default()
    })
}

/// The timeline, a line a clip, at the edit's own times: what the other commands take.
fn list(ctx: &mut Ctx) -> Result<u8> {
    let s = seq::load(&ctx.dir).map_err(usage)?;
    let bench = Bench {
        plan: &edit::plan_for(ctx).map_err(usage)?,
        recorded: ctx.master().map_err(usage)?.duration_s,
        source: &|_| None,
    };
    for t in &s.tracks {
        let note = [(t.off, " off"), (t.lock, " locked")];
        let note: String = note.iter().filter(|n| n.0).map(|n| n.1).collect();
        println!("{} {}{note}", t.id, t.name);
        let mut clips: Vec<&Clip> = s.clips.iter().filter(|c| c.track == t.id).collect();
        clips.sort_by(|a, b| a.start.total_cmp(&b.start));
        for c in clips {
            let (a, b) = (bench.edit(c.start), bench.edit(c.end));
            println!("  {:<10} {a:>9.3} {b:>9.3}  {}", c.id, c.name(60));
        }
    }
    println!("{:.3} s in all", bench.length(&s));
    Ok(ac_core::exit::OK)
}
