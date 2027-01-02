//! Which encoders work on this computer, found by trying them once, and how each is asked for
//! a quality.

use std::process::{Command, Stdio};
use std::sync::{Mutex, PoisonError};

use ac_core::config::Encoder;
use serde::{Deserialize, Serialize};

use super::*;

/// How a picture is packed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Codec {
    H264,
    H265,
    Av1,
    Vp9,
    /// For cutting in another editor: large, every frame on its own.
    Prores,
    Dnxhr,
    Gif,
    /// A PNG of every frame.
    Pictures,
}

impl Codec {
    /// The encoders of graphics cards: NVIDIA, Intel, AMD.
    fn cards(self) -> &'static [&'static str] {
        match self {
            Self::H264 => &["h264_nvenc", "h264_qsv", "h264_amf"],
            Self::H265 => &["hevc_nvenc", "hevc_qsv", "hevc_amf"],
            Self::Av1 => &["av1_nvenc", "av1_qsv", "av1_amf"],
            _ => &[],
        }
    }

    fn processor(self) -> &'static str {
        match self {
            Self::H264 => "libx264",
            Self::H265 => "libx265",
            Self::Av1 => "libsvtav1",
            Self::Vp9 => "libvpx-vp9",
            Self::Prores => "prores_ks",
            Self::Dnxhr => "dnxhd",
            Self::Gif => "gif",
            Self::Pictures => "png",
        }
    }

    /// Whether what is made on the way can be in it: joined in pieces and put in any file.
    pub(crate) fn joins(self) -> bool {
        matches!(self, Self::H264 | Self::H265 | Self::Av1 | Self::Vp9)
    }
}

/// What was tried, and with which driver and ffmpeg.
#[derive(Debug, Default, Clone, Serialize, Deserialize)]
struct Tried {
    of: String,
    works: Vec<String>,
}

static KNOWN: Mutex<Option<Tried>> = Mutex::new(None);

fn file(home: &ac_core::Home) -> PathBuf {
    home.join("state/encoders.json")
}

fn said(program: &str, args: &[&str]) -> String {
    let mut c = Command::new(program);
    let out = quiet(c.args(args).stdin(Stdio::null())).output();
    out.map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
        .unwrap_or_default()
}

/// No window of its own on Windows.
fn quiet(c: &mut Command) -> &mut Command {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000);
    }
    c
}

/// The ffmpeg and the graphics drivers there are: with others, all is tried again.
fn driver(ffmpeg: &str) -> String {
    let version = said(ffmpeg, &["-version"]);
    let version = version.lines().next().unwrap_or_default();
    // The class of display adapters, each with the version of its driver.
    const CARDS: &str =
        r"HKLM\SYSTEM\CurrentControlSet\Control\Class\{4d36e968-e325-11ce-bfc1-08002be10318}";
    let cards = match cfg!(windows) {
        true => said("reg", &["query", CARDS, "/s", "/v", "DriverVersion"]),
        false => String::new(),
    };
    let cards = cards.lines().filter(|l| l.contains("REG_SZ"));
    let cards: Vec<&str> = cards.filter_map(|l| l.split_whitespace().last()).collect();
    format!("{version} {}", cards.join(" "))
}

/// Ten small frames, thrown away.
fn tries(ffmpeg: &str, encoder: &str) -> bool {
    let mut c = Command::new(ffmpeg);
    c.args(["-v", "error", "-f", "lavfi", "-i"])
        .args(["testsrc2=s=640x360:r=30", "-frames:v", "10", "-c:v"])
        .args([encoder, "-pix_fmt", "yuv420p", "-f", "null", "-"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    quiet(&mut c).status().is_ok_and(|s| s.success())
}

/// The graphics card's encoders that work here.
pub fn works(ctx: &Ctx) -> Vec<String> {
    let mut known = KNOWN.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(k) = &*known {
        return k.works.clone();
    }
    let ffmpeg = ctx.config.paths.ffmpeg.to_string_lossy().into_owned();
    let (of, path) = (driver(&ffmpeg), file(&ctx.home));
    let kept = read_json::<Tried>(&path).ok().filter(|t| t.of == of);
    let tried = kept.unwrap_or_else(|| {
        let all = [Codec::H264, Codec::H265, Codec::Av1];
        let all: Vec<&str> = all.iter().flat_map(|c| c.cards()).copied().collect();
        let works = std::thread::scope(|s| {
            let of = |e: &&'static str| {
                (
                    *e,
                    s.spawn({
                        let (f, e) = (&ffmpeg, *e);
                        move || tries(f, e)
                    }),
                )
            };
            let all: Vec<_> = all.iter().map(of).collect();
            (all.into_iter())
                .filter_map(|(e, t)| t.join().unwrap_or(false).then(|| e.to_owned()))
                .collect()
        });
        let tried = Tried { of, works };
        let _ = write_json(&path, &tried);
        tried
    });
    let works = tried.works.clone();
    *known = Some(tried);
    works
}

/// Does `work`, and once more when it failed by a graphics card's encoder that works no more:
/// by the next one there is, in the end the processor's. What gave up is said in the notes.
pub fn with_another<T>(ctx: &mut Ctx, mut work: impl FnMut(&mut Ctx) -> Result<T>) -> Result<T> {
    loop {
        let why = match work(ctx) {
            Err(why) if !ctx.stopping() && why != tool::STOPPED => why,
            done => return done,
        };
        let gone = broke(ctx);
        if gone.is_empty() {
            return Err(why);
        }
        let gone = gone.join(", ");
        ctx.notes.push(format!(
            "the graphics card did not encode ({gone}): made another way"
        ));
    }
}

/// Which of the card's encoders work no more. They are left alone until Aftercast is started
/// again: a card may only have been busy.
fn broke(ctx: &Ctx) -> Vec<String> {
    let was = works(ctx);
    if ctx.config.render.encoder == Encoder::Processor || was.is_empty() {
        return Vec::new();
    }
    let ffmpeg = ctx.config.paths.ffmpeg.to_string_lossy().into_owned();
    let (still, gone): (Vec<String>, Vec<String>) =
        was.into_iter().partition(|e| tries(&ffmpeg, e));
    let mut known = KNOWN.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(k) = known.as_mut().filter(|_| !gone.is_empty()) {
        k.works = still;
    }
    gone
}

/// The encoder for `codec`: the card's by `render.encoder` and where it works, else the
/// processor's.
pub fn encoder(ctx: &Ctx, codec: Codec) -> String {
    let own = codec.processor().to_owned();
    if ctx.config.render.encoder == Encoder::Processor || codec.cards().is_empty() {
        return own;
    }
    let works = works(ctx);
    let card = codec.cards().iter().find(|e| works.iter().any(|w| w == *e));
    card.map_or(own, |e| (*e).to_owned())
}

/// The arguments for a picture in `codec` at `quality`, lower being finer (as H.264 counts it),
/// at most `rate` kilobits a second, and quick and rough with `draft`.
pub(crate) fn args(
    ctx: &Ctx,
    codec: Codec,
    quality: u32,
    rate: Option<u32>,
    draft: bool,
) -> Vec<String> {
    let name = encoder(ctx, codec);
    // The same picture has another number in each codec.
    let q = |more: i32| (quality as i32 + more).clamp(1, 51).to_string();
    let mut out = vec!["-c:v".to_owned(), name.clone()];
    let mut add = |s: &str| out.extend(s.split(' ').map(str::to_owned));
    let speed = |slow: &'static str, quick: &'static str| if draft { quick } else { slow };
    match name.rsplit_once('_').map_or(&*name, |n| n.1) {
        "nvenc" => {
            let cq = q(match codec {
                Codec::H265 => 3,
                Codec::Av1 => 13,
                _ => 0,
            });
            let preset = speed("p5", "p1");
            add(&format!("-preset {preset} -rc vbr -cq {cq} -b:v 0"));
        }
        "qsv" => {
            let preset = speed("medium", "veryfast");
            add(&format!("-preset {preset} -global_quality {}", q(2)));
        }
        "amf" => {
            let way = speed("quality", "speed");
            // Its AV1 counts to 255.
            let q = match codec {
                Codec::Av1 => (quality.clamp(1, 50) + 1) * 9 / 2,
                _ => quality.clamp(1, 50) + 1,
            };
            // It knows no quality with a limit: with one it comes near the limit always.
            add(&match rate {
                Some(r) => format!("-quality {way} -rc vbr_peak -b:v {r}k"),
                None => format!("-quality {way} -rc cqp -qp_i {q} -qp_p {q}"),
            });
        }
        "libx264" => add(&format!(
            "-preset {} -crf {}",
            speed("medium", "veryfast"),
            q(-1)
        )),
        "libx265" => add(&format!(
            "-preset {} -crf {} -x265-params log-level=error",
            speed("medium", "veryfast"),
            q(2)
        )),
        "libsvtav1" => add(&format!("-preset {} -crf {}", speed("8", "11"), q(11))),
        "vp9" | "libvpx-vp9" => add(&format!("-crf {} -b:v 0 -row-mt 1 -cpu-used 3", q(12))),
        "ks" => add("-profile:v 2 -vendor apl0"),
        "dnxhd" => add("-profile:v dnxhr_hq"),
        _ => {}
    }
    if let Some(r) = rate.filter(|_| codec.joins()) {
        add(&format!("-maxrate {r}k -bufsize {}k", r * 2));
    }
    match codec {
        Codec::Prores => add("-pix_fmt yuv422p10le"),
        Codec::Dnxhr => add("-pix_fmt yuv422p"),
        Codec::Gif | Codec::Pictures => {}
        Codec::H265 => add("-pix_fmt yuv420p"),
        _ => add("-pix_fmt yuv420p"),
    }
    out
}
