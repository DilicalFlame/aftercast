//! The voice from its takes: the recording, the voice alone, without its echo, as from a studio,
//! each as loud as it is wanted, in step to the sample.

use ac_post::takes::Take;

use super::*;
use crate::seq::{Repairs, STEREO, slices::stamp};

/// How much of each take is heard, 0 to 1. Each goes over what the ones before it left.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct VoiceMix {
    /// None: all of it where it was made and the project wants it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub clean: Option<f64>,
    #[serde(default, skip_serializing_if = "crate::seq::is_zero")]
    pub dry: f64,
    #[serde(default, skip_serializing_if = "crate::seq::is_zero")]
    pub studio: f64,
}

/// A take, by what the page calls it: `recorded` is none of them.
pub const RECORDED: &str = "recorded";

struct One {
    name: &'static str,
    file: PathBuf,
    share: f64,
}

/// Every take there is, with its share in what is heard.
fn all(ctx: &Ctx) -> Result<(Vec<One>, Repairs)> {
    let seq = crate::seq::load(&ctx.place)?;
    let mix = seq.voice_mix;
    let mut out = vec![One {
        name: RECORDED,
        file: ctx.master_video()?,
        share: 1.0,
    }];
    for take in Take::ALL {
        let file = take.path(ctx);
        if !file.exists() {
            continue;
        }
        let much = match take {
            Take::Clean => (mix.clean).unwrap_or(f64::from(u8::from(ctx.config.post.clean))),
            Take::Dry => mix.dry,
            Take::Studio => mix.studio,
        }
        .clamp(0.0, 1.0);
        for o in &mut out {
            o.share *= 1.0 - much;
        }
        let name = take.name();
        out.push(One {
            name,
            file,
            share: much,
        });
    }
    Ok((out, Repairs::of(&seq.voice_chain)))
}

/// The sound the edit is cut from: one take as it is, or what they make together, which is
/// kept until one of them or its share changes.
pub fn source(ctx: &mut Ctx) -> Result<PathBuf> {
    let (mut takes, repairs) = all(ctx)?;
    takes.retain(|t| t.share > 0.0005);
    if takes.len() == 1 && repairs.is_none() {
        return Ok(takes.remove(0).file);
    }
    let out = ctx.made("spoken.flac");
    let key: Vec<String> = (takes.iter())
        .map(|t| format!("{} {:.3} {}", t.name, t.share, stamp(&t.file)))
        .collect();
    keep(ctx, &out, &format!("{key:?} {repairs:?}"), |ctx, part| {
        let (mut graph, files) = inputs(ctx, &takes, &repairs.voice())?;
        for (i, t) in takes.iter().enumerate() {
            graph += &format!("[t{i}]volume={:.5}[v{i}];\n", t.share);
        }
        let names: String = (0..takes.len()).map(|i| format!("[v{i}]")).collect();
        graph += &format!(
            "{names}amix=inputs={}:normalize=0:duration=first[out]",
            takes.len()
        );
        made(ctx, files, graph, &["-c:a", "flac"], part)
    })
}

/// What the page plays of the voice, when it is more than one file as it is: all takes side by
/// side in one, two channels each, so that they are mixed there in step. With the names of them.
pub fn side_by_side(ctx: &Ctx) -> Result<Option<(PathBuf, Vec<&'static str>)>> {
    let (takes, repairs) = all(ctx)?;
    if takes.len() == 1 && repairs.is_none() {
        return Ok(None);
    }
    let out = ctx.made("takes.webm");
    let fits = fs::read_to_string(out.with_extension("key")).unwrap_or_default()
        == beside_key(&takes, &repairs);
    Ok((fits && out.exists()).then(|| (out, takes.iter().map(|t| t.name).collect())))
}

/// The take that is heard most, as it is: what the page plays until they are side by side.
pub fn foremost(ctx: &Ctx) -> Result<PathBuf> {
    let (takes, _) = all(ctx)?;
    let most = takes.into_iter().max_by(|a, b| a.share.total_cmp(&b.share));
    Ok(most.expect("the recording at least").file)
}

/// Whether there is more than one take, or one that is repaired: what [`make_beside`] is for.
pub fn several(ctx: &Ctx) -> Result<bool> {
    let (takes, repairs) = all(ctx)?;
    Ok(takes.len() > 1 || !repairs.is_none())
}

fn beside_key(takes: &[One], repairs: &Repairs) -> String {
    let files: Vec<String> = (takes.iter())
        .map(|t| format!("{} {}", t.name, stamp(&t.file)))
        .collect();
    format!("{files:?} {:?}", repairs.mended())
}

pub fn make_beside(ctx: &mut Ctx) -> Result<()> {
    let (takes, repairs) = all(ctx)?;
    let (out, key) = (ctx.made("takes.webm"), beside_key(&takes, &repairs));
    keep(ctx, &out, &key, |ctx, part| {
        let (mut graph, files) = inputs(ctx, &takes, &repairs.mended())?;
        let n = takes.len();
        let names: String = (0..n).map(|i| format!("[t{i}]")).collect();
        graph += &match n {
            1 => "[t0]anull[out]".to_owned(),
            // The layout only has to have room: each channel is a sound of its own.
            _ => format!("{names}amerge=inputs={n}[out]"),
        };
        let codec = ["-c:a", "libopus", "-mapping_family", "255", "-b:a"];
        let rate = format!("{}k", 192 * n);
        made(ctx, files, graph, &[&codec[..], &[&rate]].concat(), part)
    })
    .map(drop)
}

/// Each take as `[t0]`, `[t1]` and so on: two channels, repaired, in step with the recording.
fn inputs(ctx: &mut Ctx, takes: &[One], repairs: &str) -> Result<(String, Vec<PathBuf>)> {
    let mut graph = String::new();
    for (i, t) in takes.iter().enumerate() {
        let late = match t.name {
            RECORDED => 0,
            _ => late(ctx, &t.file)?,
        };
        let moved = match late {
            0 => String::new(),
            l if l > 0 => format!(",atrim=start_sample={l},asetpts=PTS-STARTPTS"),
            l => format!(",adelay={}S:all=1", -l),
        };
        // From nothing: a recording's sound may begin a moment after its picture.
        graph += &format!(
            "[{i}:a]aresample=48000:async=1:first_pts=0,{STEREO}{moved}{repairs},apad=whole_dur={:.3}[t{i}];\n",
            ctx.master()?.duration_s
        );
    }
    Ok((graph, takes.iter().map(|t| t.file.clone()).collect()))
}

const LATE: &str = "takes.json";

/// How many samples (48000 a second) a take comes after the recording, measured once.
fn late(ctx: &mut Ctx, take: &Path) -> Result<i64> {
    let (known, recorded) = (ctx.derived(LATE), ctx.master_video()?);
    let key = format!("{} {}", stamp(&recorded), stamp(take));
    let mut all: std::collections::BTreeMap<String, (String, i64)> =
        ac_post::read_json(&known).unwrap_or_default();
    let name = take
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned();
    if let Some((_, n)) = all.get(&name).filter(|k| k.0 == key) {
        return Ok(*n);
    }
    let at = loudest(&fs::read(ctx.speech()).unwrap_or_default());
    let a = heard(ctx, &recorded, at - EARLY_S, WITHIN_S + 2.0 * EARLY_S)?;
    let b = heard(ctx, take, at, WITHIN_S)?;
    let found = ac_core::time::find_lag(&a, &b, 48000);
    let off = (EARLY_S - found.lag_s) * 48000.0;
    // Nothing alike: it is left where it is.
    let n = match found.peak_ratio > 1.0 && a.iter().any(|v| *v != 0.0) {
        true => off.round() as i64,
        false => 0,
    };
    all.insert(name, (key, n));
    ac_post::write_json(&known, &all)?;
    Ok(n)
}

/// How much of a take is held against the recording, and how far apart they may be.
const WITHIN_S: f64 = 8.0;
const EARLY_S: f64 = 0.25;

/// Where the recording is loudest for a while, by its 16 kHz sound.
fn loudest(wav: &[u8]) -> f64 {
    const STEP: usize = 16000;
    let pcm = crate::seq::samples(wav);
    let power = |c: &[f32]| c.iter().map(|v| f64::from(*v).powi(2)).sum::<f64>();
    let seconds: Vec<f64> = pcm.chunks(STEP).map(power).collect();
    let n = WITHIN_S as usize;
    let sums = seconds.windows(n).map(|w| w.iter().sum::<f64>());
    let best = sums.enumerate().max_by(|a, b| a.1.total_cmp(&b.1));
    best.map_or(0.0, |(i, _)| i as f64).max(EARLY_S)
}

/// `len` seconds of a file from `at`, one channel at 48000 a second.
fn heard(ctx: &mut Ctx, file: &Path, at: f64, len: f64) -> Result<Vec<f32>> {
    let out = ctx.derived("lag.f32");
    ctx.begin_task("takes", ctx.derived("logs/sound.log"));
    let graph = format!(
        "aresample=48000:async=1:first_pts=0,{STEREO},pan=mono|c0=0.5*c0+0.5*c1,atrim=start={at:.3}:duration={len:.3}"
    );
    let mut args: Vec<OsString> = vec!["-i".into(), file.into(), "-vn".into(), "-af".into()];
    args.extend([graph.into(), "-t".into(), format!("{:.3}", at + len).into()]);
    args.extend(["-f", "f32le"].map(OsString::from));
    args.push(out.clone().into());
    let r = tool::ffmpeg(ctx, args, at + len);
    ctx.end();
    r?;
    let bytes = fs::read(&out).map_err(|e| e.to_string())?;
    let _ = fs::remove_file(&out);
    let one = |b: &[u8]| f32::from_le_bytes([b[0], b[1], b[2], b[3]]);
    Ok(bytes.chunks_exact(4).map(one).collect())
}

/// `out` as `make` writes it, made again only when `key` is another.
pub(crate) fn keep(
    ctx: &mut Ctx,
    out: &Path,
    key: &str,
    make: impl FnOnce(&mut Ctx, &Path) -> Result<()>,
) -> Result<PathBuf> {
    let known = out.with_extension("key");
    if out.exists() && fs::read_to_string(&known).is_ok_and(|k| k == key) {
        return Ok(out.to_owned());
    }
    let ext = out.extension().unwrap_or_default().to_string_lossy();
    let part = out.with_extension(format!("part.{ext}"));
    fs::create_dir_all(out.parent().expect("has a parent")).map_err(|e| e.to_string())?;
    if let Err(e) = make(ctx, &part) {
        let _ = fs::remove_file(&part);
        return Err(e);
    }
    let _ = fs::remove_file(&known);
    fs::rename(&part, out).map_err(|e| format!("{}: {e}", out.display()))?;
    fs::write(&known, key).map_err(|e| e.to_string())?;
    Ok(out.to_owned())
}

/// The graph over `files` written to `out`.
fn made(
    ctx: &mut Ctx,
    files: Vec<PathBuf>,
    graph: String,
    codec: &[&str],
    out: &Path,
) -> Result<()> {
    let length = ctx.master()?.duration_s;
    ctx.begin_task("takes", ctx.derived("logs/sound.log"));
    let mut args: Vec<OsString> = Vec::new();
    for f in files {
        args.extend(["-i".into(), f.into()]);
    }
    args.extend(["-filter_complex".into(), graph.into()]);
    args.extend(["-map", "[out]"].map(OsString::from));
    args.extend(codec.iter().map(OsString::from));
    args.extend(["-t".into(), format!("{length:.3}").into(), out.into()]);
    let r = tool::ffmpeg(ctx, args, length).map(drop);
    ctx.end();
    r
}
