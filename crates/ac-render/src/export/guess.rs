//! How large an export will be and how long it takes: a few stretches of the picture are packed
//! as it would be, and the last exports on this computer say the rest.

use super::*;

/// What an export took, kept for the next guess.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct Took {
    /// The preset and the encoder it was made with.
    how: String,
    /// Seconds of video, and how many pixels one has.
    seconds: f64,
    pixels: f64,
    bytes: u64,
    took: f64,
}

const KEPT: usize = 60;

fn file(home: &ac_core::Home) -> PathBuf {
    home.join("state/exports.json")
}

fn how(ctx: &Ctx, plan: &Plan) -> String {
    let codec = plan.preset.picture;
    let by = codec.map_or(String::new(), |c| encoders::encoder(ctx, c));
    format!("{} {by}", plan.preset.id)
}

/// Seconds of video times pixels a second: what an encoder has to go through.
fn pixels((w, h): (u32, u32), fps: f64) -> f64 {
    (f64::from(w) * f64::from(h) * fps).max(1.0)
}

/// Writes down what an export took.
pub(crate) fn note(
    ctx: &Ctx,
    plan: &Plan,
    frame: (u32, u32),
    fps: f64,
    (seconds, bytes, took): (f64, u64, f64),
) {
    let path = file(&ctx.home);
    let mut all: Vec<Took> = read_json(&path).unwrap_or_default();
    all.push(Took {
        how: how(ctx, plan),
        seconds,
        pixels: pixels(frame, fps),
        bytes,
        took,
    });
    let more = all.len().saturating_sub(KEPT);
    all.drain(..more);
    let _ = write_json(&path, &all);
}

/// How many seconds of work a second of such a video was the last time; none: never made.
pub fn last_took(ctx: &Ctx, plan: &Plan, frame: (u32, u32), fps: f64) -> Option<f64> {
    let all: Vec<Took> = read_json(&file(&ctx.home)).ok()?;
    let how = how(ctx, plan);
    let last = all.iter().rev().find(|t| t.how == how && t.seconds > 1.0)?;
    Some(last.took / last.seconds * pixels(frame, fps) / last.pixels)
}

/// The frame of a video before any preset.
pub fn frame_of(ctx: &Ctx, c: &Checked) -> (u32, u32) {
    match c.item.upright() {
        Some(_) => UPRIGHT,
        None => ctx.shown().map_or((0, 0), |m| (m.width, m.height)),
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Guess {
    pub bytes: u64,
    /// Seconds until it is made; none: nothing like it was made here yet.
    pub took: Option<f64>,
    /// The frame it is written in, none of sound alone.
    pub size: Option<(u32, u32)>,
    /// What packs it, as ffmpeg calls it.
    pub encoder: String,
    /// A frame as it is, and as it would be: two JPEGs.
    pub look: Option<[PathBuf; 2]>,
}

/// Seconds of each stretch tried, and how many.
const TRY_S: f64 = 3.0;
const TRIES: usize = 5;

/// A picture packed in pieces starts anew every so many frames.
const GOP: f64 = 250.0;

/// Guesses the export of `c` by `plan`. The picture is tried without what lies over it.
pub fn guess(ctx: &mut Ctx, c: &Checked, plan: &Plan) -> Result<Guess> {
    let m = ctx.shown()?;
    let asked = &plan.preset;
    let fps = asked.fps.unwrap_or(m.fps);
    let c = plan.within(c)?;
    let total = c.out_len();
    let rate = |p: &Preset| match p.sound {
        Sound::None => 0.0,
        // Half of what it would be as it is.
        Sound::Flac => 1_150_000.0,
        Sound::Pcm => 2_304_000.0,
        _ => f64::from(p.sound_rate) * 1000.0,
    };
    let mut guess = Guess {
        bytes: (rate(asked) / 8.0 * total) as u64,
        took: None,
        size: None,
        encoder: String::new(),
        look: None,
    };
    let Some(codec) = asked.picture.filter(|_| m.width > 0) else {
        guess.took = last_took(ctx, plan, (1, 1), 1.0).map(|t| t * total);
        return Ok(guess);
    };
    let (w, h) = plan.frame(frame_of(ctx, &c));
    guess.size = Some((w, h));
    guess.encoder = encoders::encoder(ctx, codec);
    guess.took = last_took(ctx, plan, (w, h), fps).map(|t| t * total);
    let video = ctx.shown_video()?;
    let recorded = ctx.master()?.duration_s;
    let dir = ctx.derived("guess");
    fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    ctx.begin_task("guess", ctx.derived("logs/guess.log"));
    let mut sizes = Vec::new();
    let n = ((total / TRY_S).ceil() as usize).clamp(1, TRIES);
    for i in 0..n {
        let at = (i as f64 + 0.5) / n as f64 * total;
        let from = crate::reading::recorded(&c.cuts, (at - TRY_S / 2.0).max(0.0));
        let from = from.min(recorded - 0.1).max(0.0);
        let part = dir.join("try.mkv");
        let filter =
            format!("fps={fps},scale={w}:{h}:force_original_aspect_ratio=increase,crop={w}:{h}");
        let filter = match codec {
            Codec::Gif => filter + ",split[a][b];[a]palettegen=stats_mode=diff[p];[b][p]paletteuse",
            _ => filter,
        };
        let to = match codec {
            Codec::Gif => dir.join("try.gif"),
            Codec::Prores | Codec::Dnxhr => dir.join("try.mov"),
            _ => part,
        };
        let mut args: Vec<OsString> = vec![
            "-ss".into(),
            format!("{from:.3}").into(),
            "-i".into(),
            video.clone().into(),
            "-t".into(),
            format!("{:.3}", TRY_S.min(total)).into(),
            "-an".into(),
            "-vf".into(),
            filter.clone().into(),
        ];
        args.extend(plan.codec(ctx).iter().map(OsString::from));
        args.push(to.clone().into());
        let made = tool::ffmpeg(ctx, args, 0.0);
        if let Err(e) = made {
            ctx.end();
            return Err(e);
        }
        sizes.extend(frames(ctx, &to)?);
        if i == n / 2 && codec != Codec::Gif {
            guess.look = looks(ctx, &dir, (&video, from), &filter, &to).ok();
        }
        let _ = fs::remove_file(&to);
    }
    ctx.end();
    guess.bytes += (a_second(&sizes, fps) * total) as u64;
    Ok(guess)
}

/// The bytes of every frame of a file, and whether it stands on its own.
fn frames(ctx: &Ctx, file: &Path) -> Result<Vec<(f64, bool)>> {
    let probe = ctx.config.paths.ffmpeg.with_file_name("ffprobe");
    let args = ["-v", "error", "-select_streams", "v:0", "-show_entries"];
    let args = args
        .into_iter()
        .chain(["packet=size,flags", "-of", "csv=p=0"]);
    let args = args.map(OsString::from).chain([file.into()]);
    let said = tool::run(ctx, &probe.to_string_lossy(), args)?;
    let of = |l: &str| {
        let (size, flags) = l.split_once(',')?;
        Some((size.parse().ok()?, flags.starts_with('K')))
    };
    Ok(said.lines().filter_map(of).collect())
}

/// Bytes a second. Each stretch begins with a whole frame, which is large: in the video there
/// are fewer of those.
fn a_second(frames: &[(f64, bool)], fps: f64) -> f64 {
    let mean = |whole: bool| {
        let of: Vec<f64> = (frames.iter().filter(|f| f.1 == whole))
            .map(|f| f.0)
            .collect();
        (!of.is_empty()).then(|| of.iter().sum::<f64>() / of.len() as f64)
    };
    match (mean(false), mean(true)) {
        (Some(p), Some(k)) => fps * (p + (k - p).max(0.0) / GOP),
        (one, other) => fps * one.or(other).unwrap_or(0.0),
    }
}

/// The frame a second into what was tried, and the same as it is.
fn looks(
    ctx: &mut Ctx,
    dir: &Path,
    (video, from): (&Path, f64),
    filter: &str,
    tried: &Path,
) -> Result<[PathBuf; 2]> {
    let all = [
        (video, from + 1.0, filter, "as-it-is.jpg"),
        (tried, 1.0, "null", "as-exported.jpg"),
    ];
    let mut out = Vec::new();
    for (file, at, filter, name) in all {
        let to = dir.join(name);
        let args: [OsString; 9] = [
            "-ss".into(),
            format!("{at:.3}").into(),
            "-i".into(),
            file.into(),
            "-frames:v".into(),
            "1".into(),
            "-vf".into(),
            filter.into(),
            "-q:v".into(),
        ];
        let rest: [OsString; 2] = ["2".into(), to.clone().into()];
        tool::ffmpeg(ctx, args.into_iter().chain(rest), 0.0)?;
        out.push(to);
    }
    <[PathBuf; 2]>::try_from(out).map_err(|_| "no frame".into())
}

#[test]
fn a_stretch_has_more_whole_frames_than_the_video() {
    // A whole frame of 100 and 89 of 10: in the video one in 250 is whole.
    let all: Vec<(f64, bool)> = (0..90)
        .map(|i| (if i == 0 { 100.0 } else { 10.0 }, i == 0))
        .collect();
    assert!((a_second(&all, 30.0) - 30.0 * (10.0 + 90.0 / 250.0)).abs() < 1e-6);
    // Where every frame is whole.
    assert_eq!(a_second(&[(50.0, true), (50.0, true)], 30.0), 1500.0);
}
