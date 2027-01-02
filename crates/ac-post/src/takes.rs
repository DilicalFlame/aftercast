//! The voice again in other ways: without noise, without echo, as from a studio. Each is a job
//! that makes one file beside the recording, and how much of each is heard is said later.

use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};

use crate::models::{self, Model};
use crate::{Ctx, Result, media, tool};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Take {
    /// The voice alone (stage `clean`).
    Clean,
    /// Without its echo.
    Dry,
    /// Noise and room gone.
    Studio,
}

impl Take {
    pub const ALL: [Self; 3] = [Self::Clean, Self::Dry, Self::Studio];

    pub fn name(self) -> &'static str {
        match self {
            Self::Clean => "clean",
            Self::Dry => "dry",
            Self::Studio => "studio",
        }
    }

    pub fn named(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|t| t.name() == name)
    }

    pub fn path(self, ctx: &Ctx) -> PathBuf {
        ctx.media(match self {
            Self::Clean => "vocals.flac",
            Self::Dry => "dry.flac",
            Self::Studio => "studio.flac",
        })
    }

    /// The model it is made with.
    pub fn model(self) -> Model {
        models::named(match self {
            Self::Clean => "clean",
            Self::Dry => "echo",
            Self::Studio => "studio",
        })
        .expect("our own list")
    }
}

/// Makes a take. Its model is fetched first when it is not here.
pub fn make(ctx: &mut Ctx, take: Take) -> Result<()> {
    let model = take.model();
    // The owner's own choice of cleaning models is clean.py's to look after.
    if take != Take::Clean && model.path(&ctx.home).is_none() {
        ctx.begin_task("fetching", ctx.derived("logs/models.log"));
        let (home, stop) = (ctx.home.clone(), ctx.stop.clone());
        let got = ctx.part(0.0, 0.4, |ctx| {
            model.get(&home, stop, |f| ctx.set_progress(f))
        });
        ctx.end();
        got?;
    }
    ctx.begin_task(
        take.name(),
        ctx.derived(&format!("logs/{}.log", take.name())),
    );
    let made = match take {
        Take::Clean => media::clean(ctx),
        Take::Dry => dry(ctx, &model),
        Take::Studio => studio(ctx, &model),
    };
    ctx.end();
    made
}

/// What the others are made from: the voice alone when there is one, else the recording.
fn from(ctx: &Ctx) -> Result<PathBuf> {
    let clean = Take::Clean.path(ctx);
    match ctx.config.post.clean && clean.exists() {
        true => Ok(clean),
        false => ctx.master_video(),
    }
}

fn dry(ctx: &mut Ctx, model: &Model) -> Result<()> {
    let file = model.path(&ctx.home).ok_or("The echo model is missing")?;
    let name = file.file_name().expect("a file").to_owned();
    let mut args: Vec<OsString> = vec!["--models".into(), ctx.home.models_dir().join("uvr").into()];
    args.extend(["--model".into(), name, "--stem".into(), "No Reverb".into()]);
    let (src, out) = (from(ctx)?, Take::Dry.path(ctx));
    media::separate(ctx, &src, args, &out)
}

/// How much the studio hears at once, and how much of it again, in seconds: it keeps all of a
/// file in memory, and needs a moment to learn what is noise.
const PIECE_S: f64 = 600.0;
const AGAIN_S: f64 = 2.0;

fn studio(ctx: &mut Ctx, model: &Model) -> Result<()> {
    let program = model.path(&ctx.home).ok_or("The studio is missing")?;
    let (src, out) = (from(ctx)?, Take::Studio.path(ctx));
    let length = ctx.master()?.duration_s;
    let dir = ctx.derived("studio");
    let err = |e: std::io::Error| format!("{}: {e}", dir.display());
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join("out")).map_err(err)?;
    let made = pieces(ctx, &program, &src, &dir, length)
        .and_then(|n| ctx.part(0.95, 1.0, |ctx| joined(ctx, &dir, n, length, &out)));
    let _ = fs::remove_dir_all(&dir);
    made
}

fn pieces(ctx: &mut Ctx, program: &Path, src: &Path, dir: &Path, length: f64) -> Result<usize> {
    let n = (length / PIECE_S).ceil().max(1.0) as usize;
    for i in 0..n {
        let part = (i as f64 / n as f64, (i + 1) as f64 / n as f64);
        ctx.part(part.0 * 0.95, part.1 * 0.95, |ctx| {
            let lead = if i == 0 { 0.0 } else { AGAIN_S };
            let at = i as f64 * PIECE_S - lead;
            let name = format!("{i:04}.wav");
            let mut args: Vec<OsString> = vec!["-ss".into(), format!("{at:.3}").into()];
            args.extend(["-t".into(), format!("{:.3}", PIECE_S + lead).into()]);
            args.extend(["-i".into(), src.into()]);
            args.extend(["-vn", "-ac", "2", "-ar", "48000", "-c:a", "pcm_s16le"].map(Into::into));
            args.push(dir.join(&name).into());
            ctx.part(0.0, 0.1, |ctx| tool::ffmpeg(ctx, args, PIECE_S))?;
            let mut args: Vec<OsString> = vec!["-D".into(), "-o".into(), dir.join("out").into()];
            args.push(dir.join(&name).into());
            tool::run_lines(ctx, &program.to_string_lossy(), args, |_| {})?;
            ctx.set_progress(1.0);
            let _ = fs::remove_file(dir.join(&name));
            Ok::<_, String>(())
        })?;
    }
    Ok(n)
}

/// The pieces as one file, each without what it heard again.
fn joined(ctx: &mut Ctx, dir: &Path, n: usize, length: f64, out: &Path) -> Result<()> {
    let list: String = (0..n)
        .map(|i| match i {
            0 => format!("file 'out/{i:04}.wav'\n"),
            _ => format!("file 'out/{i:04}.wav'\ninpoint {AGAIN_S}\n"),
        })
        .collect();
    let (path, part) = (dir.join("list.txt"), out.with_extension("part.flac"));
    fs::write(&path, list).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut args: Vec<OsString> = ["-f", "concat", "-safe", "0", "-i"].map(Into::into).into();
    args.extend([
        path.into(),
        "-c:a".into(),
        "flac".into(),
        part.clone().into(),
    ]);
    tool::ffmpeg(ctx, args, length)?;
    fs::rename(&part, out).map_err(|e| format!("{}: {e}", out.display()))
}
