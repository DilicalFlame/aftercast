//! Stages 2 to 4 and 6: VOD download, VOD calibration, 16 kHz audio, silence detection.

use std::ffi::OsString;
use std::fs;
use std::path::Path;

use ac_core::time::find_lag;
use serde::Serialize;
use serde_json::json;

use crate::ctx::write_json;
use crate::{Ctx, Result, tool};

/// Calibration rate (spec 05: 8 kHz mono).
const CAL_RATE: u32 = 8000;
/// VOD audio compared: its first 10 minutes.
const VOD_PROBE_S: f64 = 600.0;
/// Master audio searched: 15 minutes around where the VOD should start.
const MASTER_WINDOW_S: f64 = 900.0;
/// Below this peak ratio the calibration is rejected.
const MIN_PEAK_RATIO: f64 = 3.0;

/// The sound of the start of YouTube's copy: all that calibration compares.
const VOD: &str = "vod.m4a";

/// Stage 2: fetches the sound of the first minutes of the YouTube VOD. Not the whole video:
/// nothing but calibration reads it. yt-dlp streams the sound and ffmpeg keeps the start,
/// then the download is ended (yt-dlp's own `--download-sections` fails on a stream that
/// has just ended).
pub fn vod(ctx: &mut Ctx) -> Result<()> {
    tool::note_version(ctx, "yt-dlp");
    let url = format!(
        "https://www.youtube.com/watch?v={}",
        ctx.session.meta.video_id
    );
    // What an earlier run left: the whole video, or the parts of one that was stopped.
    if let Ok(files) = fs::read_dir(ctx.media("")) {
        for f in files.filter_map(|f| f.ok()) {
            if f.file_name().to_string_lossy().starts_with("vod.") {
                let _ = fs::remove_file(f.path());
            }
        }
    }
    let out = ctx.media(VOD);
    let mut from = std::process::Command::new("yt-dlp");
    from.args([
        "-q",
        "--no-warnings",
        "-f",
        "ba[ext=m4a]/ba/b",
        "-o",
        "-",
        &url,
    ]);
    let mut to = std::process::Command::new("ffmpeg");
    to.args(["-hide_banner", "-v", "error", "-y", "-i", "pipe:0", "-t"])
        .arg(format!("{VOD_PROBE_S}"))
        .args(["-vn", "-c:a", "copy"])
        .arg(&out);
    let got = tool::pipe(ctx, &mut from, &mut to);
    if got.as_ref().is_err_and(|e| e == tool::STOPPED) {
        return got;
    }
    // ponytail: no waiting for YouTube's processing (spec: poll up to 6 h); if the VOD is
    // not ready the stage fails and a later `aftercast post` resumes here.
    if got.is_err() || fs::metadata(&out).map_or(0, |m| m.len()) < 10_000 {
        let _ = fs::remove_file(&out);
        return Err(format!(
            "could not fetch the start of the video from YouTube{} (not ready yet, or private: see docs)",
            got.err().map(|e| format!(": {e}")).unwrap_or_default()
        ));
    }
    Ok(())
}

#[derive(Serialize)]
struct Calibration {
    /// Master seconds where VOD 0:00 lies.
    lag_s: f64,
    peak_ratio: f64,
    accepted: bool,
    vod_offset_ms: i64,
}

/// Stage 3: finds where the VOD starts on the master by audio cross-correlation and stores
/// `vod_offset_ms` (spec 05, "Calibration").
pub fn calibrate(ctx: &mut Ctx) -> Result<()> {
    let start = ctx
        .session
        .meta
        .anchors
        .yt_actual_start
        .ok_or("the session has no YouTube start time (yt_actual_start)")?;
    let master = ctx.master()?;
    let expected = ctx
        .rec(start)
        .ok_or("the stream started outside the recording")?;
    let from = (expected - MASTER_WINDOW_S / 2.0).max(0.0);
    let video = ctx.master_video()?;
    let reference = pcm(ctx, &video, from, MASTER_WINDOW_S, "cal-master.raw")?;
    // Sessions from before only the start was fetched hold the whole video.
    let copy = Some(ctx.media(VOD))
        .filter(|p| p.exists())
        .unwrap_or_else(|| ctx.media("vod.mp4"));
    let probe = pcm(ctx, &copy, 0.0, VOD_PROBE_S, "cal-vod.raw")?;
    if reference.len() <= probe.len() {
        return Err(format!(
            "the master ({:.0} s) is too short to calibrate against the VOD",
            master.duration_s
        ));
    }
    let lag = find_lag(&reference, &probe, CAL_RATE);
    let lag_s = from + lag.lag_s;
    let accepted = lag.peak_ratio >= MIN_PEAK_RATIO;
    let anchors = &mut ctx.session.meta.anchors;
    if accepted {
        anchors.vod_offset_ms = ((expected - lag_s) * 1000.0).round() as i64;
        ctx.session.save().map_err(|e| e.to_string())?;
    } else {
        tracing::warn!(
            "calibration rejected (peak ratio {:.2} < {MIN_PEAK_RATIO})",
            lag.peak_ratio
        );
    }
    write_json(
        &ctx.derived("calibration.json"),
        &Calibration {
            lag_s,
            peak_ratio: lag.peak_ratio,
            accepted,
            vod_offset_ms: ctx.session.meta.anchors.vod_offset_ms,
        },
    )
}

/// Mono f32 samples at [`CAL_RATE`] of `len` seconds from `from`.
fn pcm(ctx: &mut Ctx, input: &Path, from: f64, len: f64, name: &str) -> Result<Vec<f32>> {
    let out = ctx.derived(name);
    let args: Vec<OsString> = vec![
        "-ss".into(),
        format!("{from:.3}").into(),
        "-t".into(),
        format!("{len:.3}").into(),
        "-i".into(),
        input.into(),
        "-vn".into(),
        "-ac".into(),
        "1".into(),
        "-ar".into(),
        CAL_RATE.to_string().into(),
        "-f".into(),
        "f32le".into(),
        out.clone().into(),
    ];
    tool::ffmpeg(ctx, args, len)?;
    let bytes = fs::read(&out).map_err(|e| format!("{}: {e}", out.display()))?;
    let _ = fs::remove_file(&out);
    Ok(bytes
        .chunks_exact(4)
        .map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]))
        .collect())
}

/// Stage 4: 16 kHz mono WAV for transcription and silence detection.
pub fn audio(ctx: &mut Ctx) -> Result<()> {
    let master = ctx.master()?;
    let video = ctx.master_video()?;
    let args: Vec<OsString> = vec![
        "-i".into(),
        video.into(),
        "-vn".into(),
        "-ac".into(),
        "1".into(),
        "-ar".into(),
        "16000".into(),
        "-c:a".into(),
        "pcm_s16le".into(),
        ctx.media("audio16k.wav").into(),
    ];
    tool::ffmpeg(ctx, args, master.duration_s)?;
    Ok(())
}

/// clean.py's model arguments: where the models are, which, and how they are combined.
pub fn clean_args(home: &ac_core::Home, post: &ac_core::config::Post) -> Vec<OsString> {
    let mut args: Vec<OsString> = vec![
        "--models".into(),
        home.models_dir().join("uvr").into(),
        "--algorithm".into(),
        post.clean_algorithm.clone().into(),
    ];
    for m in &post.clean_models {
        args.extend(["--model".into(), m.into()]);
    }
    args
}

/// Stage `clean`: the voice alone, `vocals.flac` (separation models in an ensemble, as
/// Ultimate Vocal Remover does; python/clean.py) and `vocals16k.wav` to listen to.
pub fn clean(ctx: &mut Ctx) -> Result<()> {
    let models = ctx.config.post.clean_models.join(" + ");
    ctx.note_tool("clean", models);
    let args = clean_args(&ctx.home, &ctx.config.post);
    let (video, out) = (ctx.master_video()?, ctx.media("vocals.flac"));
    separate(ctx, &video, args, &out)?;
    let master = ctx.master()?;
    let args: Vec<OsString> = vec![
        "-i".into(),
        out.into(),
        "-ac".into(),
        "1".into(),
        "-ar".into(),
        "16000".into(),
        "-c:a".into(),
        "pcm_s16le".into(),
        ctx.media("vocals16k.wav").into(),
    ];
    tool::ffmpeg(ctx, args, master.duration_s)?;
    Ok(())
}

/// What clean.py keeps of `from` with the models in `args`, written to `out`.
pub(crate) fn separate(
    ctx: &mut Ctx,
    from: &Path,
    models: Vec<OsString>,
    out: &Path,
) -> Result<()> {
    let python = ctx.home.voice_python();
    if !python.exists() {
        return Err(format!(
            "{} is missing: run aftercast setup (or set post.clean = false)",
            python.display()
        ));
    }
    let master = ctx.master()?;
    // The models work at 44.1 kHz stereo.
    let wav = ctx.media("clean.in.wav");
    let args: Vec<OsString> = vec![
        "-i".into(),
        from.into(),
        "-vn".into(),
        "-ac".into(),
        "2".into(),
        "-ar".into(),
        "44100".into(),
        wav.clone().into(),
    ];
    tool::ffmpeg(ctx, args, master.duration_s)?;
    let mut args: Vec<OsString> = vec![tool::write_helpers(&ctx.home)?.join("clean.py").into()];
    args.extend(models);
    args.extend([
        "--in".into(),
        wav.clone().into(),
        "--out".into(),
        out.into(),
    ]);
    let ran = tool::run_lines(ctx, &python.to_string_lossy(), args, |line| {
        if let Some(f) = line
            .strip_prefix("progress ")
            .and_then(|f| f.trim().parse().ok())
        {
            ctx.set_progress(f);
        }
    });
    let _ = fs::remove_file(&wav);
    ran
}

/// Stage 6: silent ranges from ffmpeg's `silencedetect`.
pub fn silence(ctx: &mut Ctx) -> Result<()> {
    let master = ctx.master()?;
    let p = &ctx.config.post;
    let filter = format!(
        "silencedetect=noise={}dB:d={}",
        p.silence_db, p.silence_min_s
    );
    let args: Vec<OsString> = vec![
        "-i".into(),
        ctx.speech().into(),
        "-af".into(),
        filter.into(),
        "-f".into(),
        "null".into(),
        "-".into(),
    ];
    let stderr = tool::ffmpeg(ctx, args, master.duration_s)?;
    let ranges = parse_silence(&stderr, master.duration_s);
    let list: Vec<_> = ranges
        .iter()
        .map(|(s, e)| json!({ "start": round_ms(*s), "end": round_ms(*e) }))
        .collect();
    write_json(&ctx.derived("silence.json"), &list)
}

/// `silence_start: 12.3` / `silence_end: 18.9 | silence_duration: ...` pairs; an open start
/// runs to `duration`.
fn parse_silence(stderr: &str, duration: f64) -> Vec<(f64, f64)> {
    let value = |line: &str, key: &str| -> Option<f64> {
        let rest = &line[line.find(key)? + key.len()..];
        rest.split_whitespace().next()?.parse().ok()
    };
    let mut out = Vec::new();
    let mut open = None;
    for line in stderr.lines() {
        if let Some(s) = value(line, "silence_start: ") {
            open = Some(s.max(0.0));
        } else if let Some(e) = value(line, "silence_end: ")
            && let Some(s) = open.take()
        {
            out.push((s, e.min(duration)));
        }
    }
    if let Some(s) = open {
        out.push((s, duration));
    }
    out
}

pub fn round_ms(s: f64) -> f64 {
    (s * 1000.0).round() / 1000.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_silencedetect_output() {
        let stderr = "[silencedetect @ 0x1] silence_start: -0.01\n\
                      [silencedetect @ 0x1] silence_end: 4.5 | silence_duration: 4.5\n\
                      size=N/A time=00:00:10.00\n\
                      [silencedetect @ 0x1] silence_start: 52.25\n";
        assert_eq!(parse_silence(stderr, 60.0), [(0.0, 4.5), (52.25, 60.0)]);
    }
}
