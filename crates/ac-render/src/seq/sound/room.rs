//! The sound of the room, for where the voice has none at all: where it waits, where it is
//! silenced, and at the cuts. A quiet moment of the recording, made so that it can go round.

use super::*;

const KEPT: &str = "room.wav";
/// How its end goes over into its start, in seconds.
const ROUND_S: f64 = 0.1;
/// How softly it comes and goes.
const SOFT_S: f64 = 0.02;

/// The room's sound, looked for and made when there is none yet. None: the recording has no
/// quiet moment to take it from.
pub fn room(ctx: &mut Ctx) -> Result<Option<PathBuf>> {
    let (out, source) = (ctx.derived(KEPT), edit::source(ctx)?);
    let changed = |p: &Path| fs::metadata(p).and_then(|m| m.modified()).ok();
    if out.exists() && changed(&out) >= changed(&source) {
        return Ok(Some(out));
    }
    let speech = fs::read(ctx.speech()).map_err(|e| format!("the recording's sound: {e}"))?;
    let words: Vec<(f64, f64)> = ac_post::read_json::<edit::Chunks>(&ctx.derived("chunks.json"))
        .map(|c| c.chunks.iter().map(|c| (c.start, c.end)).collect())
        .unwrap_or_default();
    let Some((at, len)) = quietest(samples(&speech), &words) else {
        return Ok(None);
    };
    let part = ctx.derived("room.part.wav");
    let graph = format!(
        "[0:a]aresample=48000,{STEREO},asplit[a][b];[a]atrim=start={ROUND_S},asetpts=PTS-STARTPTS[x];[b]atrim=end={ROUND_S}[y];[x][y]acrossfade=d={ROUND_S}:c1=qsin:c2=qsin[out]"
    );
    let mut args: Vec<OsString> = vec!["-ss".into(), format!("{at:.3}").into()];
    args.extend(["-t".into(), format!("{len:.3}").into(), "-i".into()]);
    args.extend([source.into(), "-filter_complex".into(), graph.into()]);
    args.extend(["-map", "[out]", "-c:a", "pcm_s16le"].map(OsString::from));
    args.push(part.clone().into());
    ctx.begin_task("room", ctx.derived("logs/sound.log"));
    let r = tool::ffmpeg(ctx, args, 0.0);
    ctx.end();
    finish(r.map(drop), &part, &out)?;
    Ok(Some(out))
}

/// The samples of a 16 kHz wav of one side.
pub(crate) fn samples(wav: &[u8]) -> Vec<f32> {
    let data = wav.windows(4).take(4096).position(|w| w == b"data");
    let body = data.map_or(&[][..], |i| wav.get(i + 8..).unwrap_or_default());
    let one = |b: &[u8]| f32::from(i16::from_le_bytes([b[0], b[1]]));
    body.chunks_exact(2).map(one).collect()
}

/// Where the quietest moment is and how long: the longest of a few lengths that is about as quiet
/// as the shortest. Not where words are, and not where there is no sound at all.
fn quietest(pcm: Vec<f32>, words: &[(f64, f64)]) -> Option<(f64, f64)> {
    const STEP: usize = 1600;
    let tenths: Vec<f64> = pcm
        .chunks_exact(STEP)
        .map(|c| c.iter().map(|v| f64::from(*v).powi(2)).sum::<f64>() / STEP as f64)
        .collect();
    let said = |t: f64| words.iter().any(|w| t + 0.1 > w.0 - 0.1 && t < w.1 + 0.1);
    let free: Vec<bool> = (0..tenths.len())
        .map(|i| tenths[i] > 0.0 && !said(i as f64 / 10.0))
        .collect();
    let best = |n: usize| -> Option<(f64, usize)> {
        (0..(tenths.len() + 1).saturating_sub(n))
            .filter(|i| free[*i..i + n].iter().all(|f| *f))
            .map(|i| (tenths[i..i + n].iter().sum::<f64>() / n as f64, i))
            .min_by(|a, b| a.0.total_cmp(&b.0))
    };
    let (least, at) = best(5)?;
    let longer = [20, 10].into_iter().find_map(|n| {
        let (power, i) = best(n)?;
        (power < least * 2.0).then_some((i as f64 / 10.0, n as f64 / 10.0))
    });
    Some(longer.unwrap_or((at as f64 / 10.0, 0.5)))
}

/// How much of it is heard, 0 to 1, over the edit: all of it where the voice is silent, and a
/// breath of it across each cut.
pub(super) fn holes(place: &Path, plan: &[Seg]) -> Vec<Pt> {
    let muted = edit::load(place).map_or(Vec::new(), |c| edit::muted(&c));
    let mut all: Vec<(f64, f64)> = Vec::new();
    let (mut at, mut last) = (0.0, None::<&Seg>);
    for s in plan {
        let end = at + (s.end - s.start) / s.speed;
        if s.waits() {
            all.push((at, end));
        }
        if last.is_some_and(|l| (l.end - s.start).abs() > 0.001) {
            all.push((at - SOFT_S / 2.0, at + SOFT_S / 2.0));
        }
        for m in &muted {
            let (a, b) = (m[0].max(s.start), m[1].min(s.end));
            if b > a {
                all.push((at + (a - s.start) / s.speed, at + (b - s.start) / s.speed));
            }
        }
        (at, last) = (end, Some(s));
    }
    all.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut out: Vec<Pt> = Vec::new();
    for (a, b) in all {
        // Near the one before, it goes on.
        if let Some(l) = out.last_mut().filter(|l| a - SOFT_S <= l.at) {
            let to = l.at.max(b + SOFT_S);
            out.truncate(out.len() - 2);
            out.extend([pt(to - SOFT_S, 1.0), pt(to, 0.0)]);
            continue;
        }
        out.extend([
            pt(a - SOFT_S, 0.0),
            pt(a, 1.0),
            pt(b, 1.0),
            pt(b + SOFT_S, 0.0),
        ]);
    }
    out
}

#[test]
fn the_quietest_moment_is_found_between_words() {
    // Ten seconds: loud, but quiet from 4 to 6.5, quieter still in a word, and nothing at all
    // for the last second.
    let level = |t: f64| match t {
        t if t >= 9.0 => 0.0,
        t if (1.0..2.0).contains(&t) => 1.0,
        t if (4.0..6.5).contains(&t) => 20.0,
        _ => 900.0,
    };
    let pcm: Vec<f32> = (0..160_000)
        .map(|i| (level(f64::from(i) / 16_000.0) * if i % 2 == 0 { 1.0 } else { -1.0 }) as f32)
        .collect();
    let (at, len) = quietest(pcm, &[(1.0, 2.0)]).unwrap();
    assert!((4.0..=4.5).contains(&at) && len == 2.0, "{at} {len}");
    assert_eq!(quietest(vec![0.0; 32_000], &[]), None);
}
