//! How loud it is all together: measured as the players measure it (EBU R 128), and brought to
//! the loudness that is wanted, with no peak above what they allow.

use super::*;

/// The loudest a peak may be, in dBTP. Below the -1 that is asked for: the file is packed after
/// it, and that lifts a peak a little.
const TOP: f64 = -1.8;
/// What is mixed for it is this much quieter, so that nothing is cut off before it is measured.
pub(crate) const ROOM: f64 = 12.0;

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Loud {
    /// LUFS over all of it, and its highest peak in dBTP.
    pub whole: f64,
    pub peak: f64,
}

/// What a file's sound measures after `filter`.
pub(crate) fn measure(ctx: &mut Ctx, file: &Path, filter: &str, length: f64) -> Result<Loud> {
    let filter = format!("{filter}ebur128=peak=true:framelog=quiet");
    let args: [OsString; 9] = [
        "-i".into(),
        file.into(),
        "-vn".into(),
        "-sn".into(),
        "-af".into(),
        filter.into(),
        "-f".into(),
        "null".into(),
        "-".into(),
    ];
    let said = tool::ffmpeg(ctx, args, length)?;
    read(&said).ok_or_else(|| "its loudness could not be measured".into())
}

/// The summary `ebur128` ends with: `I: -16.3 LUFS`, `Peak: -2.1 dBFS`.
fn read(said: &str) -> Option<Loud> {
    let (_, sum) = said.rsplit_once("Summary:")?;
    let after = |key: &str| -> Option<f64> {
        let (_, rest) = sum.split_once(key)?;
        rest.split_whitespace().next()?.parse().ok()
    };
    Some(Loud {
        whole: after("I:")?,
        peak: after("Peak:")?,
    })
}

/// Writes `file` to `out` with its sound at `target` LUFS: its picture, if it has one, is
/// copied. What it measured before (`room` dB louder than in the file) and after is returned.
pub(crate) fn bring(
    ctx: &mut Ctx,
    (file, room): (&Path, f64),
    target: f64,
    out: &Path,
    (length, bitrate): (f64, &str),
) -> Result<(Loud, Loud)> {
    let was = ctx.part(0.0, 0.3, |ctx| measure(ctx, file, "", length))?;
    // Silence stays silence.
    let mut gain = if was.whole <= -69.0 {
        0.0
    } else {
        target - was.whole
    };
    let mut now = Loud {
        whole: was.whole + gain,
        peak: was.peak + gain,
    };
    let limited = |gain: f64| {
        format!(
            "volume={gain:.2}dB,aresample=192000,alimiter=limit={:.4}:level=0:attack=5:release=60,aresample=48000,",
            factor(TOP)
        )
    };
    let mut filter = format!("volume={gain:.2}dB,");
    if now.peak > TOP {
        // Holding the peaks back takes some loudness away: put back, twice at the most.
        for _ in 0..2 {
            filter = limited(gain);
            now = ctx.part(0.3, 0.6, |ctx| measure(ctx, file, &filter, length))?;
            if (now.whole - target).abs() < 0.2 {
                break;
            }
            gain += target - now.whole;
            filter = limited(gain);
        }
    }
    let args: [OsString; 15] = [
        "-i".into(),
        file.into(),
        "-map".into(),
        "0:v?".into(),
        "-map".into(),
        "0:a".into(),
        "-c:v".into(),
        "copy".into(),
        "-af".into(),
        filter.trim_end_matches(',').into(),
        "-c:a".into(),
        "aac".into(),
        "-b:a".into(),
        bitrate.into(),
        "-movflags".into(),
    ];
    let rest: [OsString; 2] = ["+faststart".into(), out.into()];
    ctx.part(0.6, 1.0, |ctx| {
        tool::ffmpeg(ctx, args.into_iter().chain(rest), length)
    })?;
    let was = Loud {
        whole: was.whole + room,
        peak: was.peak + room,
    };
    Ok((was, now))
}

/// What the timeline's sound measured the last time it was asked or exported.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Measured {
    /// What it was measured of (see [`made_of`]): another timeline may be as loud as anything.
    pub of: String,
    pub was: Loud,
}

const KEPT: &str = "seq/loud.json";

pub(crate) fn keep(ctx: &Ctx, was: Loud) -> Result<()> {
    let of = made_of(&ctx.place);
    ac_post::write_json(&ctx.made(KEPT), &Measured { of, was })
}

/// What the sound of the timeline measures as it stands, if that is known.
pub fn measured(ctx: &Ctx) -> Option<Loud> {
    let m: Measured = ac_post::read_json(&ctx.made(KEPT)).ok()?;
    (m.of == made_of(&ctx.place)).then_some(m.was)
}

/// Mixes the timeline's sound and measures it: what an export would start from.
pub fn hear(ctx: &mut Ctx, resolve: &dyn Fn(&Clip) -> Option<Media>) -> Result<Loud> {
    let _alone = edit::alone(ctx)?;
    let seq = load(&ctx.place)?.sounded();
    let (raw, _) = ctx.part(0.0, 0.4, edit::voice_raw)?;
    let plan = with_tail(edit::plan_for(ctx)?, ctx.master()?.duration_s, seq.tail);
    let length = edit::length(&plan);
    let (media, _) = prepare(ctx, &seq, seq.size[0], resolve)?;
    ctx.begin_task("loudness", ctx.derived("logs/seq.log"));
    let out = ctx.made("seq/heard.flac");
    let r = (|| {
        fs::create_dir_all(out.parent().expect("has a parent")).map_err(|e| e.to_string())?;
        let of = (&seq, &plan[..], length);
        ctx.part(0.4, 0.8, |ctx| {
            blend(ctx, of, &media, &raw, true, &[], &out)
        })?;
        ctx.part(0.8, 1.0, |ctx| measure(ctx, &out, "", length))
    })();
    ctx.end();
    let _ = fs::remove_file(&out);
    let m = r?;
    let was = Loud {
        whole: m.whole + ROOM,
        peak: m.peak + ROOM,
    };
    keep(ctx, was)?;
    Ok(was)
}

/// The side all the sound of a file is on, when the other one is silent: `left` or `right`.
pub fn one_side(ctx: &mut Ctx, file: &Path) -> Result<Option<&'static str>> {
    ctx.begin_task("sides", ctx.derived("logs/sides.log"));
    let filter = "astats=measure_perchannel=RMS_level:measure_overall=none";
    let args: [OsString; 11] = [
        "-t".into(),
        "180".into(),
        "-i".into(),
        file.into(),
        "-vn".into(),
        "-sn".into(),
        "-af".into(),
        filter.into(),
        "-f".into(),
        "null".into(),
        "-".into(),
    ];
    let said = tool::ffmpeg(ctx, args, 0.0);
    ctx.end();
    Ok(lonely(&said?))
}

fn lonely(said: &str) -> Option<&'static str> {
    let levels: Vec<f64> = (said.lines())
        .filter_map(|l| l.split_once("RMS level dB:"))
        .map(|(_, v)| v.trim().parse().unwrap_or(f64::NEG_INFINITY))
        .collect();
    match levels[..] {
        [l, r] if l > -60.0 && r < l - 30.0 => Some("left"),
        [l, r] if r > -60.0 && l < r - 30.0 => Some("right"),
        _ => None,
    }
}

#[test]
fn a_silent_side_is_told() {
    let said = |l: &str, r: &str| {
        format!("[a] Channel: 1\n[a] RMS level dB: {l}\n[a] RMS level dB: {r}\n")
    };
    assert_eq!(lonely(&said("-22.1", "-inf")), Some("left"));
    assert_eq!(lonely(&said("-80.2", "-21")), Some("right"));
    assert_eq!(lonely(&said("-22.1", "-30")), None);
    assert_eq!(lonely("[a] RMS level dB: -20\n"), None);
}

#[test]
fn the_summary_is_read() {
    let said = "[x] Summary:\n\n  Integrated loudness:\n    I:         -23.4 LUFS\n    Threshold: -33.6 LUFS\n\n  Loudness range:\n    LRA:         5.1 LU\n\n  True peak:\n    Peak:       -3.2 dBFS\n";
    let l = read(said).unwrap();
    assert_eq!((l.whole, l.peak), (-23.4, -3.2));
}
