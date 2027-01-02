//! The picture made in pieces, so that only what changed is made again.

use super::*;

/// A stretch of the made video's picture on its own, `from` to `to` seconds of the edit.
#[derive(Debug, Clone)]
pub struct Slice {
    pub from: f64,
    pub to: f64,
    pub path: PathBuf,
}

/// The made video only where videos are cut from it, at full size: its scenes as they are
/// in the edit, and its sound. [`Slices::cut`] reads a stretch of the recording from them.
#[derive(Debug, Clone)]
pub struct Slices {
    pub width: u32,
    pub height: u32,
    pub fps: f64,
    /// What they are made from (see [`made_of`]).
    pub of: String,
    pub plan: Vec<Seg>,
    pub sound: PathBuf,
    pub files: Vec<Slice>,
}

/// How a stretch of the recording is read from [`Slices`]: `len` seconds from `at` of the
/// file and `sound_at` of the sound, and the filters that put them where they were recorded.
pub(crate) struct Read<'a> {
    pub path: &'a Path,
    pub at: f64,
    pub sound_at: f64,
    pub len: f64,
    /// It plays at the stretch's own speed already.
    pub paced: bool,
    pub seen: String,
    pub heard: String,
}

impl Slices {
    /// Where the edit cut something out of the stretch, its last frame holds in silence.
    /// Where the voice waits, what the edit shows there goes as it is.
    pub(crate) fn cut(&self, start: f64, end: f64, speed: f64) -> Result<Read<'_>> {
        // Read from a little before: a stretch that starts on what was cut out shows the
        // frame before it.
        const LEAD: f64 = 0.2;
        let (a, b) = (edit_at(&self.plan, start), edit_at(&self.plan, end));
        let file = self
            .files
            .iter()
            .find(|f| f.from <= a + 0.05 && f.to >= b - 0.05)
            .ok_or_else(|| format!("nothing was made at {start:.1} s"))?;
        // Another speed the edit has there too: made once, not slowed down and sped up again.
        let same = |s: &&Seg| s.start <= start + 0.011 && s.end >= end - 0.011;
        let same = speed != 1.0 && (self.plan.iter().find(same)).is_some_and(|s| s.speed == speed);
        if edit::waits(speed) || same {
            return Ok(Read {
                paced: true,
                path: &file.path,
                at: a - file.from,
                sound_at: a,
                len: b - a,
                seen: String::new(),
                heard: String::new(),
            });
        }
        let (mut e0, mut e1) = ((a - LEAD).max(file.from), (b + LEAD).min(file.to));
        let all = starts(&self.plan);
        // Not from where the voice waits: it stands on a moment of the recording, and sound
        // pressed into that comes out late.
        for (at, s) in all.iter().filter(|(_, s)| s.waits()) {
            let end = at + edit::length(&[**s]);
            if end < a + 0.001 {
                e0 = e0.max(end);
            } else if *at > b - 0.001 {
                e1 = e1.min(*at);
            }
        }
        let near: Vec<(f64, &Seg)> = all
            .into_iter()
            .filter(|(e, s)| *e < e1 && e + (s.end - s.start) / s.speed > e0)
            .collect();
        let (at, fps, len) = (recorded_at(&near, e0, start), self.fps, end - start);
        Ok(Read {
            path: &file.path,
            at: e0 - file.from,
            sound_at: e0,
            len: e1 - e0,
            paced: false,
            seen: format!(
                "setpts=PTS-STARTPTS,setpts='({at})/TB',fps={fps}:start_time=0,tpad=stop_mode=clone:stop=-1,trim=duration={len:.4}"
            ),
            heard: format!(
                "asetpts=PTS-STARTPTS,asetpts='({at})/TB',aresample=48000:async=1:first_pts=0,apad,atrim=duration={len:.4}"
            ),
        })
    }

    /// Removes the files: they are made anew for each export.
    pub fn remove(&self) {
        for p in self.files.iter().map(|f| &f.path).chain([&self.sound]) {
            let _ = fs::remove_file(p);
        }
    }
}

/// One input of a segment and the filter chain that makes its picture: `dur` seconds of a
/// shot, from `w0` seconds into its time on screen, which lasts `span`.
pub(super) struct Part {
    pub(super) args: Vec<String>,
    pub(super) chain: String,
    /// What the inputs are, for the cache.
    pub(super) stamp: String,
}

#[allow(clippy::too_many_arguments)]
pub(super) fn part(
    clip: Option<&Clip>,
    shot: &Shot,
    media: Option<&(Media, Fit, Move)>,
    base: Option<&Path>,
    w0: f64,
    dur: f64,
    span: f64,
    look: &Look,
    n: usize,
) -> Part {
    let (w, h, fps) = (look.w, look.h, look.fps);
    let d = format!("{dur:.4}");
    let Some((m, fit, motion)) = media else {
        // A gap: the recording's own picture there, or black.
        return match base {
            Some(b) => Part {
                args: vec![
                    "-ss".into(),
                    format!("{:.4}", shot.from + w0),
                    "-t".into(),
                    d.clone(),
                    "-i".into(),
                    b.to_string_lossy().into_owned(),
                ],
                chain: format!(
                    "[{n}:v]fps={fps},scale={w}:{h}:force_original_aspect_ratio=increase,crop={w}:{h}{},setsar=1,{ONE_FORMAT},tpad=stop_mode=clone:stop_duration={d},trim=duration={d},setpts=PTS-STARTPTS[p{n}]",
                    closer(shot.close, w, h)
                ),
                stamp: format!(
                    "{} {:.4} {stamp}",
                    b.display(),
                    shot.from + w0,
                    stamp = stamp(b)
                ),
            },
            None => Part {
                args: vec![
                    "-f".into(),
                    "lavfi".into(),
                    "-i".into(),
                    format!("color=c=black:s={w}x{h}:r={fps}:d={d}"),
                ],
                chain: format!("[{n}:v]setsar=1,{ONE_FORMAT}[p{n}]"),
                stamp: "black".into(),
            },
        };
    };
    let runs = matches!(m.kind, MediaKind::Video | MediaKind::Audio);
    let rate = clip
        .filter(|_| runs)
        .map_or(1.0, |c| c.rate() * m.read.pace);
    // A way in that begins before the cut shows what comes before its part, or holds its first.
    let begin = m.from + (w0 - shot.lead) * rate;
    let hold = if runs { (-begin / rate).max(0.0) } else { 0.0 };
    let begin = begin.max(0.0);
    let mut args: Vec<String> = match m.kind {
        MediaKind::Image => vec![
            "-loop".into(),
            "1".into(),
            "-framerate".into(),
            fps.to_string(),
        ],
        MediaKind::Gif => vec!["-ignore_loop".into(), "0".into()],
        MediaKind::Video | MediaKind::Audio => {
            vec!["-ss".into(), format!("{begin:.4}")]
        }
    };
    args.extend([
        "-t".into(),
        format!("{:.4}", dur * rate),
        "-i".into(),
        m.path.to_string_lossy().into_owned(),
    ]);
    let k = if *motion == Move::None {
        1
    } else {
        look.over()
    };
    // Moved, sized or turned: made at its box's size, then laid on black.
    let boxed = clip.filter(|c| c.place.is_some() || c.rotate != 0.0 || c.tilt != [0.0; 2]);
    let [px, py, pw, ph] = boxed.and_then(|c| c.place).unwrap_or([0.0, 0.0, 1.0, 1.0]);
    let (fw, fh) = (even(pw, w), even(if ph > 0.0 { ph } else { pw }, h));
    let (bw, bh) = (fw * k, fh * k);
    let fitted = match fit {
        Fit::Cover => {
            format!("scale={bw}:{bh}:force_original_aspect_ratio=increase,crop={bw}:{bh}")
        }
        Fit::Contain => format!(
            "split[a{n}][b{n}];[a{n}]scale={bw}:{bh}:force_original_aspect_ratio=increase,crop={bw}:{bh},boxblur=24:2[g{n}];[b{n}]scale={bw}:{bh}:force_original_aspect_ratio=decrease[f{n}];[g{n}][f{n}]overlay=(W-w)/2:(H-h)/2"
        ),
    };
    let mut pace = m.read.filters() + &paced(rate);
    if hold > 0.0 {
        let _ = write!(
            pace,
            "setpts=PTS-STARTPTS,tpad=start_mode=clone:start_duration={hold:.4},"
        );
    }
    let mv = moving(*motion, w0, span, fps, fw, fh);
    let grade = clip.map_or_else(String::new, |c| c.grade.filters(w));
    let cut = clip.map_or_else(String::new, cut_and_flip);
    let end = format!(
        "setsar=1,{ONE_FORMAT},tpad=stop_mode=clone:stop_duration={d},trim=duration={d},setpts=PTS-STARTPTS[p{n}]"
    );
    let chain = match boxed {
        None => format!("[{n}:v]{pace}fps={fps}{cut},{fitted}{mv}{grade},{end}"),
        Some(c) => {
            let turn = tilted(c.tilt, (fw, fh)) + &turned(c.rotate);
            let (x, y) = (
                (px * f64::from(w)).round() + f64::from(fw) / 2.0,
                (py * f64::from(h)).round() + f64::from(fh) / 2.0,
            );
            format!(
                "[{n}:v]{pace}fps={fps}{cut},{fitted}{mv}{grade}{turn}[q{n}];color=c=black:s={w}x{h}:r={fps}[k{n}];[k{n}][q{n}]overlay=x={x}-w/2:y={y}-h/2:shortest=1,{end}"
            )
        }
    };
    Part {
        args,
        chain,
        stamp: format!(
            "{} {:.4} {:?} {:?} {:.4} {:.4} {}",
            m.path.display(),
            begin - hold,
            fit,
            motion,
            w0,
            span,
            stamp(&m.path)
        ),
    }
}

/// A picture that plays at this speed, before its frames are taken.
pub(super) fn paced(rate: f64) -> String {
    match rate {
        1.0 => String::new(),
        _ => format!("setpts=(PTS-STARTPTS)/{rate:.4},"),
    }
}

/// A file's size and time, so the cache sees a file that changed.
pub(crate) fn stamp(p: &Path) -> String {
    fs::metadata(p)
        .map(|m| format!("{} {:?}", m.len(), m.modified().ok()))
        .unwrap_or_default()
}

pub(crate) fn hash(text: &str) -> String {
    Sha256::digest(text)
        .iter()
        .take(12)
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// What a video is made from, the timeline and the edit, to tell when it no longer is.
pub fn made_of(place: &Path) -> String {
    let read = |f: PathBuf| fs::read_to_string(f).unwrap_or_default();
    let mut seq = read(films::file(place));
    // Marks and markers are not seen: the file as it is without them.
    if seq.contains("\"mark") {
        seq = load(place)
            .and_then(|s| ac_post::json_text(&s.plain()))
            .unwrap_or(seq);
    }
    hash(&(seq + &cuts_of(place)))
}

/// The cuts as they are written; a video's own are in its timeline.
fn cuts_of(place: &Path) -> String {
    match films::own(place) {
        true => String::new(),
        false => fs::read_to_string(place.join(".trash/cuts.json")).unwrap_or_default(),
    }
}

/// What of it is seen: the edit and the video tracks.
pub(super) fn seen_of(place: &Path) -> String {
    let seq = load(place).unwrap_or_default();
    let tracks: Vec<&Track> = seq
        .tracks
        .iter()
        .filter(|t| t.kind == TrackKind::Video && !t.off)
        .collect();
    let clips: Vec<&Clip> = seq
        .clips
        .iter()
        .filter(|c| tracks.iter().any(|t| t.id == c.track))
        .collect();
    let cuts = match &seq.cut {
        Some(c) => serde_json::to_string(c).unwrap_or_default(),
        None => cuts_of(place),
    };
    let seen =
        serde_json::to_string(&(seq.size, seq.fps, seq.tail, tracks, clips)).unwrap_or_default();
    hash(&(seen + &cuts))
}

/// Whether the made video looks different from the timeline now: not so when only sounds
/// changed, which the editor plays beside it (an export still makes it again first).
pub fn picture_stale(ctx: &Ctx) -> bool {
    made_stale(ctx)
        && fs::read_to_string(ctx.made("seq/picture.json")).is_ok_and(|t| {
            serde_json::from_str::<serde_json::Value>(&t)
                .is_ok_and(|p| p["seen"] != seen_of(&ctx.place).as_str())
        })
}

/// Whether the made video that is the picture of a recording of sound alone (see
/// [`Ctx::shown`]) is of the timeline or the edit as they were: a track muted since is
/// still heard in it.
pub fn made_stale(ctx: &Ctx) -> bool {
    ctx.master().is_ok_and(|m| m.width == 0)
        && fs::read_to_string(ctx.made("seq/picture.json")).is_ok_and(|t| {
            serde_json::from_str::<serde_json::Value>(&t)
                .is_ok_and(|p| p["of"] != made_of(&ctx.place).as_str())
        })
}
