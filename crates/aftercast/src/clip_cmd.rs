//! `aftercast clip`: changes to the timeline, the same ones the editor makes
//! (`ac_render::seq::ops`), and the one place where a change is made to a project.

pub mod exchange;
mod files;
mod music;
mod sounds;
pub use music::heard;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{LazyLock, Mutex, PoisonError};
use std::time::SystemTime;

use ac_core::config::Config;
use ac_core::home::Home;
use ac_post::Ctx;
use ac_render::edit::{self, Seg};
use ac_render::exchange::To;
use ac_render::seq::ops::{self, Bench, Do, Every, How, New, Side, Source};
use ac_render::seq::{self, Clip, MediaKind};
use serde_json::{Map, Value};

use crate::cli::{ClipAction as A, ToEditor};
use crate::error::{AppError, Result};
use crate::{assets_cmd, board_cmd, media_cmd};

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
    let mut plan = if original {
        vec![Seg {
            start: 0.0,
            end: recorded,
            speed: 1.0,
        }]
    } else {
        edit::plan_for(ctx)?
    };
    let before = seq::load(&ctx.place)?;
    let mut from = before.clone();
    let mut what = ops::worked_out(what)?.unwrap_or_else(|| what.clone());
    if let Do::Lift { voice, .. } | Do::Extract { voice, .. } = &mut what {
        *voice &= before.voice_aim;
    }
    from_files(home, ctx, &before, &plan, recorded, &mut what)?;
    let bench = Bench {
        plan: &plan,
        recorded,
        source: &|_| None,
    };
    music::listened(home, ctx, &before, &bench, &mut what)?;
    if let Do::Captions {
        lines,
        off: false,
        lang,
        ..
    } = &mut what
    {
        *lines = match lang {
            Some(code) => ac_render::reading::said_in(ctx, code)?,
            None => ac_render::reading::said(ctx)?,
        };
    }
    let cuts = edit::load(&ctx.place)?; // put back when it does not come to a change
    if !original && let Some((at, len)) = waits(home, ctx, &before, &plan, recorded, &what)? {
        // The voice first: what the change is worked out with is the edit that waits.
        let bench = Bench {
            plan: &plan,
            recorded,
            source: &|_| None,
        };
        let at = edit::set_wait(&ctx.place, bench.rec(at), len, recorded)?;
        if let Do::Insert { at: to, .. } | Do::Freeze { at: to, .. } = &mut what {
            from = ops::make_way(&from, &bench, at);
            plan = edit::plan_for(ctx)?;
            *to = seq::edit_at(&plan, at);
        }
    }
    let what = &what;
    let (dir, ffprobe) = (&ctx.dir, ctx.config.paths.ffmpeg.with_file_name("ffprobe"));
    let source = |c: &Clip| source(home, dir, &ffprobe, c);
    let bench = Bench {
        plan: &plan,
        recorded,
        source: &source,
    };
    let after = match ops::apply(&from, &bench, what) {
        Ok(after) => after,
        Err(e) => {
            edit::save(&ctx.place, &cuts)?;
            return Err(e);
        }
    };
    seq::save(&ctx.place, &after)?;
    if let Do::Lift {
        from,
        to,
        voice: true,
    }
    | Do::Extract {
        from,
        to,
        voice: true,
    } = what
    {
        let (a, b) = (bench.rec(*from), bench.rec(*to).min(recorded));
        let (why, kind) = match what {
            Do::Lift { .. } => ("lifted out", edit::Kind::Mute),
            _ => ("taken out", edit::Kind::Cut),
        };
        if b > a {
            edit::push(&ctx.place, why, vec![[a, b]], kind)?;
        }
    }
    Ok(Done {
        made: made(&before, &after),
        name: ops::named(what, &before, &after),
    })
}

/// Makes ready what a change needs of the files: the still a clip stands on, and the second
/// where another take sounds the same.
fn from_files(
    home: &Home,
    ctx: &Ctx,
    seq: &seq::Sequence,
    plan: &[Seg],
    recorded: f64,
    what: &mut Do,
) -> Words<()> {
    let ffmpeg = &ctx.config.paths.ffmpeg;
    let bench = Bench {
        plan,
        recorded,
        source: &|_| None,
    };
    let clip = |id: &str| {
        let c = seq.clips.iter().find(|c| c.id == id);
        c.ok_or_else(|| format!("There is no clip {id} on the timeline"))
    };
    let plays = |seq: &seq::Sequence, id: &str| {
        let found = board_cmd::media(home, &ctx.dir, seq).remove(id);
        found.ok_or("The clip's file is not there")
    };
    match what {
        Do::Freeze {
            id,
            at,
            file: file @ None,
            ..
        } => {
            let c = clip(id)?;
            let (on, off) = (bench.edit(c.start), bench.edit(c.end));
            if *at < on + 0.01 || *at > off + 0.05 {
                return Err("Put the playhead on the clip first".into());
            }
            let m = plays(seq, id)?;
            let last = (*at - on - 1.0 / seq.fps).max(0.0);
            let second = m.at(c.source_at(last));
            *file = Some(files::still(ffmpeg, &ctx.dir, &m, second)?);
        }
        Do::Replace {
            id,
            asset,
            file,
            from,
            by_sound: true,
            ..
        } => {
            let c = clip(id)?;
            let was = plays(seq, id)?;
            let mut with = seq.clone();
            let n = with
                .clips
                .iter_mut()
                .find(|n| n.id == *id)
                .expect("found above");
            (n.asset, n.file) = (*asset, file.clone());
            let to = plays(&with, id)?;
            let rate = c.rate() * was.read.pace;
            let part = (
                was.at(c.from),
                (bench.edit(c.end) - bench.edit(c.start)) * rate,
            );
            let at = files::same_sound(ffmpeg, &was.path, part, &to.path)?;
            *from = ((at - to.from) / to.read.pace).max(0.0);
        }
        _ => {}
    }
    Ok(())
}

/// Where a change makes the voice wait, in seconds of the edit, and how long; none: the voice
/// goes on as it is.
fn waits(
    home: &Home,
    ctx: &Ctx,
    seq: &seq::Sequence,
    plan: &[Seg],
    recorded: f64,
    what: &Do,
) -> Words<Option<(f64, Option<f64>)>> {
    match what {
        Do::Wait { at, len } => Ok(Some((*at, *len))),
        Do::Freeze {
            at,
            len,
            voice: true,
            ..
        } if *at < edit::length(plan) - 0.05 => Ok(Some((*at, Some(*len)))),
        Do::Insert {
            what,
            at,
            track,
            voice: true,
        } if *at < edit::length(plan) - 0.05 => {
            // As long as what is put in: added once to see how long that is.
            let ffprobe = ctx.config.paths.ffmpeg.with_file_name("ffprobe");
            let source = |c: &Clip| source(home, &ctx.dir, &ffprobe, c);
            let bench = Bench {
                plan,
                recorded,
                source: &source,
            };
            let (what, at, track) = (what.clone(), *at, track.clone());
            let with = ops::apply(seq, &bench, &Do::Add { what, at, track })?;
            let new = made(seq, &with);
            let ends = with.clips.iter().filter(|c| new.contains(&c.id));
            let end = ends.map(|c| bench.edit(c.end)).fold(at, f64::max);
            Ok(Some((at, Some(end - at))))
        }
        _ => Ok(None),
    }
}

/// The clips of `after` that `before` does not have.
pub fn made(before: &seq::Sequence, after: &seq::Sequence) -> Vec<String> {
    let old = |id: &str| before.clips.iter().any(|c| c.id == id);
    let new = after.clips.iter().filter(|c| !old(&c.id));
    new.map(|c| c.id.clone()).collect()
}

/// What a clip plays, looked up in the library or on the disk.
pub fn source(home: &Home, dir: &Path, ffprobe: &Path, c: &Clip) -> Option<Source> {
    let pace = ac_render::media::key(c.asset, c.file.as_deref())
        .map_or(1.0, |k| ac_render::media::reading(dir, &k).pace);
    if let Some(id) = c.asset {
        let a = assets_cmd::open(home).ok()?.get(id).ok().flatten()?;
        return Some(Source {
            kind: board_cmd::kind(&a.kind),
            len: a.length().map(|l| l / pace),
        });
    }
    let path = dir.join(c.file.as_ref()?);
    let kind = board_cmd::kind(ac_library::assets::kind_of(&path)?);
    let runs = matches!(kind, MediaKind::Video | MediaKind::Audio);
    Some(Source {
        kind,
        len: runs
            .then(|| length(ffprobe, &path))
            .flatten()
            .map(|l| l / pace),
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

fn time(text: &str, fps: f64) -> Result<f64> {
    ac_core::time::read_time(text, fps, 0.0).ok_or_else(|| {
        usage(format!(
            "{text:?} is not a time: seconds, 1:02:03, or 00:01:02:12 with frames"
        ))
    })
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

pub fn run(
    home: &Home,
    config_path: &Path,
    session: Option<&str>,
    timeline: Option<&str>,
    action: A,
) -> Result<u8> {
    let config = Config::load(config_path)?;
    let dir = crate::session_dir(home, &config, session)?;
    let mut ctx = Ctx::open(home.clone(), config, &dir).map_err(usage)?;
    if let Some(id) = timeline.filter(|id| *id != ac_render::FULL) {
        // Only looked at, a video needs none of its own.
        let looks = matches!(
            action,
            A::List | A::Files { .. } | A::Timelines { .. } | A::Exchange { from: None, .. }
        );
        ctx.place = match looks {
            true => ac_render::place_of(&ctx, id),
            false => seq::films::start(&ctx, id).map_err(usage)?,
        };
    }
    let fps = seq::load(&ctx.place).map_err(usage)?.fps;
    let time = |t: &str| time(t, fps);
    let what = match action {
        A::List => return list(&mut ctx),
        A::Timelines { action } => {
            crate::editor::timelines(&ctx, action).map_err(usage)?;
            return Ok(ac_core::exit::OK);
        }
        A::Files { unused } => {
            media_cmd::list(home, &ctx, unused).map_err(usage)?;
            return Ok(ac_core::exit::OK);
        }
        A::Exchange { to, from } => {
            if let Some(file) = from {
                let lost = exchange::read(&mut ctx, &file).map_err(usage)?;
                lost.iter().for_each(|l| println!("not read: {l}"));
                return list(&mut ctx);
            }
            let to = match to.unwrap_or(ToEditor::Otio) {
                ToEditor::Otio => To::Otio,
                ToEditor::Fcpxml => To::Fcpxml,
                ToEditor::Edl => To::Edl,
            };
            let out = exchange::write(home, &mut ctx, to).map_err(usage)?;
            for l in &out.lost {
                println!("left out: {l}");
            }
            println!("{}", out.file.display());
            return Ok(ac_core::exit::OK);
        }
        A::Ways { way, track } => {
            let seq = ac_render::seq::load(&ctx.place).map_err(usage)?;
            let on = seq.clips.iter().filter(|c| c.track == track);
            let mut on: Vec<&Clip> = on.collect();
            on.sort_by(|a, b| a.start.total_cmp(&b.start));
            let way = way.join(" ");
            Do::Ways {
                ids: on.iter().skip(1).map(|c| c.id.clone()).collect(),
                into: way.split(',').map(|w| w.trim().to_owned()).collect(),
            }
        }
        A::Bus { tracks, to, out } => Do::Bus {
            ids: tracks,
            to,
            off: out,
        },
        A::Fit { id, to, nth } => Do::Song {
            id,
            length: time(&to)?,
            nth: nth.saturating_sub(1),
            way: None,
        },
        A::Beats { ids, second, bar } => Do::Beats {
            ids,
            every: match (second, bar) {
                (_, true) => Every::Bar,
                (true, _) => Every::Second,
                _ => Every::Beat,
            },
            beats: Vec::new(),
        },
        A::Move { id, before } => Do::Move { id, before },
        A::Closer { size, off } => Do::Closer {
            size: size.filter(|_| !off),
            about: None,
        },
        A::Scenes { id, cut, sure } => {
            let found = media_cmd::scenes(home, &mut ctx, &id, true).map_err(usage)?;
            let sure = sure.unwrap_or(media_cmd::SURE);
            let at = found
                .unwrap_or_default()
                .into_iter()
                .filter(|x| x.1 >= sure);
            Do::Scenes {
                id,
                at: at.map(|x| x.0).collect(),
                cut,
            }
        }
        A::Put {
            what,
            start_at,
            end_at,
            from,
            to,
            track,
            speed,
            push,
            voice,
        } => {
            let mut what = new(home, &ctx, what, false)?;
            what.from = start_at.as_deref().map(time).transpose()?;
            what.to = end_at.as_deref().map(time).transpose()?;
            Do::Fit {
                what,
                from: from.as_deref().map(time).transpose()?,
                to: to.as_deref().map(time).transpose()?,
                track,
                speed,
                push,
                voice,
            }
        }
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
            alone: false,
        },
        A::Roll { id, by, start } => {
            let side = if start { Side::Start } else { Side::End };
            let [a, b, _] = stands(&mut ctx, &id)?;
            let to = by + if start { a } else { b };
            let how = How::Roll;
            Do::Edge {
                id,
                side,
                to,
                how,
                alone: false,
            }
        }
        A::Link { ids, apart } => Do::Link { ids, on: !apart },
        A::Lead { id, sound } => Do::Lead { id, sound },
        A::Step { id, slip } => Do::Step { id, slip },
        A::Cross { id, len } => Do::Cross { id, len },
        A::Slip { id, by } => Do::Edge {
            to: stands(&mut ctx, &id)?[2] + by,
            id,
            side: Side::Start,
            how: How::Slip,
            alone: false,
        },
        A::Slide { id, by } => Do::Edge {
            to: stands(&mut ctx, &id)?[0] + by,
            id,
            side: Side::Start,
            how: How::Slide,
            alone: false,
        },
        A::CloseGaps { track, from, to } => Do::CloseGaps {
            track,
            from: time(&from)?,
            to: to.as_deref().map(time).transpose()?,
        },
        A::Duplicate { ids } => Do::Duplicate { ids },
        A::Group { ids, apart } => Do::Group { ids, on: !apart },
        A::Replace {
            id,
            what,
            from,
            by_sound,
            slow,
        } => {
            let n = new(home, &ctx, what, false)?;
            Do::Replace {
                id,
                asset: n.asset,
                file: n.file,
                label: n.label,
                from: from.as_deref().map_or(Ok(0.0), time)?,
                by_sound,
                slow,
                sound: n.sound,
            }
        }
        A::Speed {
            ids,
            percent,
            keep_length,
            tape,
            voice,
        } => Do::Speed {
            ids,
            speed: percent / 100.0,
            keep: keep_length,
            tape: (tape || voice).then_some(tape),
        },
        A::Freeze { id, at, len, voice } => Do::Freeze {
            id,
            // What is seen at that moment stays, so the still comes after it.
            at: time(&at)? + 1.0 / fps,
            len,
            file: None,
            voice,
        },
        A::Captions {
            from_words,
            another,
            off,
            lang,
        } => {
            if !(from_words || another || off || lang.is_some()) {
                for c in ac_render::reading::captions(&ctx).map_err(usage)? {
                    let quick = ["", " quick", " too quick"][usize::from(c.level)];
                    println!(
                        "{:<10} {:>9.3} {:>5.1} s {:>5.1} letters/s{quick}  {}",
                        c.id.as_deref().unwrap_or("-"),
                        c.at,
                        c.seconds,
                        c.pace,
                        c.text
                    );
                }
                return Ok(ac_core::exit::OK);
            }
            Do::Captions {
                lines: Vec::new(),
                off,
                another,
                lang,
            }
        }
        A::Join { ids } => Do::Join { ids },
        A::Hold { ids, len } => Do::Hold { ids, len },
        A::ToLine { ids } => Do::ToLine { ids },
        A::Rejoin { ids } => Do::Rejoin { ids },
        A::PasteSome {
            from,
            to,
            place,
            crop,
            colours,
            speed,
            sound,
            fades,
            movement,
            transitions,
        } => {
            let s = seq::load(&ctx.place).map_err(usage)?;
            let like = s.clips.into_iter().find(|c| c.id == from);
            let like = like.ok_or_else(|| usage(format!("There is no clip {from}")))?;
            let said = [
                place,
                crop,
                colours,
                speed,
                sound,
                fades,
                movement,
                transitions,
            ];
            let what = ops::SOME.iter().zip(said).filter(|x| x.1);
            Do::PasteSome {
                ids: to,
                like: Box::new(like),
                what: what.map(|x| x.0.0.to_owned()).collect(),
            }
        }
        A::Set { id, fields: f } => Do::Set {
            id,
            set: fields(&f)?,
        },
        A::Track { id, fields: f, mix } => {
            let s = seq::load(&ctx.place).map_err(usage)?;
            sounds::change_of(&s, &id, &mix, fields(&f)?).map_err(usage)?
        }
        A::Gain { id, at, off } => {
            let s = seq::load(&ctx.place).map_err(usage)?;
            sounds::line(&s, id, &at, off).map_err(usage)?
        }
        A::Add {
            what,
            at,
            track,
            text,
        } => Do::Add {
            what: new(home, &ctx, what, text)?,
            at: time(&at)?,
            track,
        },
        A::Insert {
            what,
            at,
            track,
            text,
            voice,
        } => Do::Insert {
            what: new(home, &ctx, what, text)?,
            at: time(&at)?,
            track,
            voice,
        },
        A::Overwrite {
            what,
            at,
            track,
            text,
        } => Do::Overwrite {
            what: new(home, &ctx, what, text)?,
            at: time(&at)?,
            track,
        },
        A::Lift { from, to, pictures } => {
            let (from, to) = between(&mut ctx, from, to)?;
            Do::Lift {
                from,
                to,
                voice: !pictures,
            }
        }
        A::Extract { from, to, pictures } => {
            let (from, to) = between(&mut ctx, from, to)?;
            Do::Extract {
                from,
                to,
                voice: !pictures,
            }
        }
        A::Wait { at, len, none } => Do::Wait {
            at: time(&at)?,
            len: (!none).then_some(len),
        },
        A::Marks { from, to } => Do::Marks {
            from: from.as_deref().map(time).transpose()?,
            to: to.as_deref().map(time).transpose()?,
        },
        A::Marker {
            words,
            at,
            on,
            id,
            colour,
            len,
            remove,
        } => match (remove, id) {
            (true, Some(id)) => Do::Unmark { ids: vec![id] },
            (true, None) => return Err(usage("say which one with --id")),
            (false, id) => Do::Marker {
                note: ops::Note {
                    at: at.as_deref().map(time).transpose()?,
                    len,
                    words,
                    colour,
                },
                id,
                clip: on,
            },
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
pub(crate) fn stands(ctx: &mut Ctx, id: &str) -> Result<[f64; 3]> {
    let s = seq::load(&ctx.place).map_err(usage)?;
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
    edit::push(&ctx.place, why, vec![range], edit::Kind::Cut).map_err(usage)?;
    println!("Cut {:.2} s of what you said", range[1] - range[0]);
    Ok(ac_core::exit::OK)
}

/// From in to out, unless the command says where.
fn between(ctx: &mut Ctx, from: Option<String>, to: Option<String>) -> Result<(f64, f64)> {
    let seq::Sequence { marks, fps, .. } = seq::load(&ctx.place).map_err(usage)?;
    let bench = Bench {
        plan: &edit::plan_for(ctx).map_err(usage)?,
        recorded: ctx.master().map_err(usage)?.duration_s,
        source: &|_| None,
    };
    let at = |said: Option<String>, mark: Option<f64>| match said {
        Some(t) => time(&t, fps),
        None => (mark.map(|t| bench.edit(t)))
            .ok_or_else(|| usage("say --from and --to, or mark a stretch first")),
    };
    Ok((at(from, marks.from)?, at(to, marks.to)?))
}

/// What to add, as it is said: words, an asset (a123) or a file.
fn new(home: &Home, ctx: &Ctx, what: String, text: bool) -> Result<New> {
    if text {
        return Ok(New {
            text: what,
            ..New::default()
        });
    }
    let mut n = match what.strip_prefix('a').and_then(|n| n.parse().ok()) {
        Some(id) => asset_new(home, id)?,
        None => file_new(ctx, &what)?,
    };
    // As long as it is the way the project reads it.
    let key = ac_render::media::key(n.asset, n.file.as_deref());
    let pace = key.map_or(1.0, |k| ac_render::media::reading(&ctx.dir, &k).pace);
    n.len = n.len.map(|l| l / pace);
    Ok(n)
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
    let s = seq::load(&ctx.place).map_err(usage)?;
    let bench = Bench {
        plan: &edit::plan_for(ctx).map_err(usage)?,
        recorded: ctx.master().map_err(usage)?.duration_s,
        source: &|_| None,
    };
    for t in &s.tracks {
        let note = [(t.off, " off"), (t.lock, " locked")];
        let mut note: String = note.iter().filter(|n| n.0).map(|n| n.1).collect();
        if let Some(g) = s.group_of(t) {
            note.push_str(&format!(" in {}", g.id));
        }
        println!("{} {}{note}", t.id, t.name);
        let mut clips: Vec<&Clip> = s.clips.iter().filter(|c| c.track == t.id).collect();
        clips.sort_by(|a, b| a.start.total_cmp(&b.start));
        for c in clips {
            let (a, b) = (bench.edit(c.start), bench.edit(c.end));
            println!("  {:<10} {a:>9.3} {b:>9.3}  {}", c.id, c.name(60));
        }
    }
    for m in &s.markers {
        // One on a clip is at a second of what it plays.
        let clip = m
            .clip
            .as_ref()
            .and_then(|id| s.clips.iter().find(|c| c.id == *id));
        let at = clip.map_or(bench.edit(m.at), |c| bench.edit(c.start) + c.shown_at(m.at));
        let on = clip.map(|c| format!(" on {}", c.id)).unwrap_or_default();
        println!("{:<4} marker{on} {at:.3}  {}", m.id, m.words);
    }
    println!("{:.3} s in all", bench.length(&s));
    Ok(ac_core::exit::OK)
}
