//! What an export is to be: a preset (`presets/*.toml`, and the owner's own in the home
//! folder), what was asked beside it, and the last step that writes the file as it says.

use super::*;

mod about;
mod chapters;
pub mod encoders;
mod guess;
mod notes;
mod places;

pub use about::About;
pub use chapters::Chapter;
pub use encoders::Codec;
pub(crate) use guess::note;
pub use guess::{Guess, frame_of, guess, last_took};
pub(crate) use notes::over as notes_over;
pub use places::{Place, places};

/// How sound is packed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Sound {
    #[default]
    Aac,
    Opus,
    Mp3,
    Flac,
    /// As it is, 24 bits.
    Pcm,
    None,
}

/// The file an export makes, and for what.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Preset {
    /// The name of its file.
    #[serde(default)]
    pub id: String,
    pub name: String,
    /// What it is for, in one line.
    #[serde(rename = "for", default)]
    pub what: String,
    /// The ending of the file.
    pub file: String,
    /// None: sound alone.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub picture: Option<Codec>,
    /// Lower is finer, as H.264 counts it; else `render.cq`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quality: Option<u32>,
    /// At most so many kilobits a second of picture.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rate: Option<u32>,
    /// The short side in pixels; else as large as it is.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fps: Option<f64>,
    #[serde(default)]
    pub sound: Sound,
    /// Kilobits a second of sound.
    #[serde(default = "sound_rate")]
    pub sound_rate: u32,
    /// How loud, where the project does not say.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub loudness: Option<f64>,
    /// Shown under More.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub more: bool,
    /// The time, the name and the version lie over the picture.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub notes: bool,
    /// Whether the app itself can play it.
    #[serde(default = "yes")]
    pub plays: bool,
    /// The owner's own.
    #[serde(default, skip_deserializing)]
    pub own: bool,
}

fn sound_rate() -> u32 {
    192
}

const OURS: [(&str, &str); 18] = [
    ("youtube", include_str!("../presets/youtube.toml")),
    ("short", include_str!("../presets/short.toml")),
    ("podcast", include_str!("../presets/podcast.toml")),
    ("send", include_str!("../presets/send.toml")),
    ("master", include_str!("../presets/master.toml")),
    ("notes", include_str!("../presets/notes.toml")),
    ("h265", include_str!("../presets/h265.toml")),
    ("av1", include_str!("../presets/av1.toml")),
    ("webm", include_str!("../presets/webm.toml")),
    ("mov", include_str!("../presets/mov.toml")),
    ("mkv", include_str!("../presets/mkv.toml")),
    ("prores", include_str!("../presets/prores.toml")),
    ("dnxhr", include_str!("../presets/dnxhr.toml")),
    ("gif", include_str!("../presets/gif.toml")),
    ("pictures", include_str!("../presets/pictures.toml")),
    ("wav", include_str!("../presets/wav.toml")),
    ("flac", include_str!("../presets/flac.toml")),
    ("mp3", include_str!("../presets/mp3.toml")),
];

/// The files an export can end in, those its presets name.
const FILES: [&str; 10] = [
    "mp4", "mov", "mkv", "webm", "gif", "png", "m4a", "mp3", "wav", "flac",
];

fn read_preset(id: &str, text: &str) -> Result<Preset> {
    let mut p: Preset = toml::from_str(text).map_err(|e| format!("preset {id}: {e}"))?;
    if !FILES.contains(&p.file.as_str()) {
        return Err(format!("preset {id}: there is no kind of file {}", p.file));
    }
    id.clone_into(&mut p.id);
    Ok(p)
}

/// The owner's own files of a kind, by name.
fn owned(home: &ac_core::Home, folder: &str) -> Vec<PathBuf> {
    let all = fs::read_dir(home.join(folder))
        .into_iter()
        .flatten()
        .flatten();
    let all = all.map(|e| e.path());
    let mut own: Vec<PathBuf> = all
        .filter(|p| p.extension().is_some_and(|e| e == "toml"))
        .collect();
    own.sort();
    own
}

/// The presets there are: ours, then the owner's (`<home>/presets/*.toml`), which stand in for
/// ours of the same name.
pub fn presets(home: &ac_core::Home) -> Vec<Preset> {
    let ours = OURS.iter().map(|(id, text)| read_preset(id, text));
    let mut all: Vec<Preset> = ours.filter_map(Result::ok).collect();
    for path in owned(home, "presets") {
        let id = path.file_stem().unwrap_or_default().to_string_lossy();
        let text = fs::read_to_string(&path).unwrap_or_default();
        let Ok(mut p) = read_preset(&id, &text) else {
            continue; // `aftercast edit presets` says what is wrong with it
        };
        p.own = true;
        match all.iter_mut().find(|o| o.id == p.id) {
            Some(o) => *o = p,
            None => all.push(p),
        }
    }
    all
}

/// Keeps a preset of the owner's under a name made from its own.
pub fn keep_preset(home: &ac_core::Home, p: &Preset) -> Result<String> {
    let id = ac_core::series::slugify(&p.name);
    if id.is_empty() || OURS.iter().any(|o| o.0 == id) {
        return Err("Give it another name".into());
    }
    let dir = home.join("presets");
    fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let p = Preset {
        id: String::new(),
        more: false,
        ..p.clone()
    };
    let mut value = toml::Table::try_from(&p).map_err(|e| e.to_string())?;
    value.remove("id");
    value.remove("own");
    let text = toml::to_string(&value).map_err(|e| e.to_string())?;
    read_preset(&id, &text)?;
    ac_core::write_atomic(&dir.join(format!("{id}.toml")), text.as_bytes())
        .map_err(|e| e.to_string())?;
    Ok(id)
}

/// Takes one of the owner's away.
pub fn drop_preset(home: &ac_core::Home, id: &str) -> Result<()> {
    let known = presets(home).iter().any(|p| p.own && p.id == id);
    if !known {
        return Err(format!("There is no preset {id} of your own"));
    }
    fs::remove_file(home.join("presets").join(format!("{id}.toml"))).map_err(|e| e.to_string())
}

/// What is asked of an export: a preset by its name, and what differs from it.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Ask {
    pub preset: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub size: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fps: Option<f64>,
    /// Below the preset's number the picture is finer, and the file larger.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub quality: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rate: Option<u32>,
    /// Only this part, in seconds of the video.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub from: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub to: Option<f64>,
    /// One picture, of the frame at `from`.
    pub frame: bool,
    /// Each track as a WAV of its own, in place of one file.
    pub tracks: bool,
    /// The chapters stay out of the file.
    pub no_chapters: bool,
    /// For notes: words across the picture, such as "Draft".
    #[serde(skip_serializing_if = "String::is_empty")]
    pub mark: String,
    /// For notes: which version it is.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub version: Option<u32>,
    pub about: About,
}

/// An export as it is made: the preset with what was asked of it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Plan {
    pub preset: Preset,
    pub ask: Ask,
    /// Seconds of the recording, each with its name and its picture.
    pub chapters: Vec<Chapter>,
}

impl Plan {
    /// The preset `ask` names, as it asks for it.
    pub fn new(home: &ac_core::Home, ask: Ask, chapters: Vec<Chapter>) -> Result<Self> {
        let id = match ask.preset.as_str() {
            "" => "youtube",
            id => id,
        };
        let mut preset = match id {
            // Made to be looked through, and taken away again.
            "check" => read_preset(id, crate::check::SMALL)?,
            "check-sound" => read_preset(id, crate::check::HEARD)?,
            _ => (presets(home).into_iter())
                .find(|p| p.id == id)
                .ok_or_else(|| format!("There is no preset {id}"))?,
        };
        if ask.tracks {
            (preset.picture, preset.sound) = (None, Sound::Pcm);
            preset.file = "wav".into();
        }
        if ask.frame {
            preset.picture = Some(Codec::Pictures);
            (preset.file, preset.sound) = ("png".into(), Sound::None);
        }
        preset.size = ask.size.or(preset.size);
        preset.fps = ask.fps.or(preset.fps);
        preset.quality = ask.quality.or(preset.quality);
        preset.rate = ask.rate.or(preset.rate);
        if preset.size.is_some_and(|s| !(64..=4320).contains(&s)) {
            return Err("The size is between 64 and 4320 lines".into());
        }
        if preset.fps.is_some_and(|f| !(1.0..=120.0).contains(&f)) {
            return Err("Frames a second are between 1 and 120".into());
        }
        if ask.from.zip(ask.to).is_some_and(|(a, b)| b - a < 0.02) {
            return Err("The part ends before it begins".into());
        }
        Ok(Self {
            preset,
            ask,
            chapters,
        })
    }

    pub fn sound_only(&self) -> bool {
        self.preset.picture.is_none()
    }

    /// What is made on the way is to be as fine as it gets.
    pub fn asked(&self, ctx: &mut Ctx) {
        ctx.config.render.asked = config::Asked {
            fine: true,
            loudness: self.preset.loudness,
            size: None,
            fps: self.preset.fps,
        };
    }

    /// The frame it is written in, for a video `frame` large.
    pub(crate) fn frame(&self, (w, h): (u32, u32)) -> (u32, u32) {
        let Some(size) = self.preset.size.filter(|_| w > 0 && h > 0) else {
            return (w, h);
        };
        // A preset makes it no larger than it is: only the owner does.
        let size = match self.ask.size {
            Some(asked) => asked,
            None => size.min(w.min(h)),
        };
        let k = f64::from(size) / f64::from(w.min(h));
        let even = |v: u32| ((f64::from(v) * k / 2.0).round() as u32).max(1) * 2;
        (even(w), even(h))
    }

    /// Whether the last picture made on the way can be in its codec already: it is then not
    /// packed again at the end.
    pub(crate) fn direct(&self) -> Option<Codec> {
        self.preset.picture.filter(|c| c.joins())
    }

    pub(crate) fn codec(&self, ctx: &Ctx) -> Vec<String> {
        let codec = self.preset.picture.unwrap_or(Codec::H264);
        let quality = self.preset.quality.unwrap_or(ctx.config.render.cq);
        encoders::args(ctx, codec, quality, self.preset.rate, false)
    }

    /// Its folder in that of a video: each preset and each part has one of its own, so that one
    /// export leaves another alone. What goes to YouTube stays where it always was.
    pub fn folder(&self, dir: &Path) -> PathBuf {
        if self.preset.id.starts_with("check") {
            // `out/<kind>/<video>` of a project: nothing of it is the owner's.
            let root = dir.ancestors().nth(3).unwrap_or(dir);
            return root.join("derived/check");
        }
        // A short is made as one either way; of a wide video it is another file.
        let short = dir.parent().is_some_and(|p| p.ends_with("shorts"));
        let mut name = match self.preset.id.as_str() {
            "youtube" => String::new(),
            "short" if short => String::new(),
            id => id.to_owned(),
        };
        if self.ask.tracks {
            name = "tracks".into();
        }
        if self.ask.frame {
            name = "pictures".into();
        }
        let at = |t: f64| format!("{}m{:05.2}", (t / 60.0) as u32, t % 60.0);
        if let Some(a) = self.ask.from {
            let to = self.ask.to.map_or(String::new(), |b| format!("-{}", at(b)));
            let part = format!(
                "{}{}",
                at(a),
                if self.ask.frame { String::new() } else { to }
            );
            name = [name, part]
                .into_iter()
                .filter(|s| !s.is_empty())
                .collect::<Vec<_>>()
                .join(" ");
        }
        match name.is_empty() {
            true => dir.to_owned(),
            false => dir.join(name),
        }
    }

    /// The video with only the part that is asked for.
    pub(crate) fn within(&self, c: &Checked) -> Result<Checked> {
        let mut c = c.clone();
        let whole = c.out_len();
        let from = self.ask.from.unwrap_or(0.0).max(0.0);
        let to = match self.ask.frame {
            // The picture is its first: what lies over it needs a moment to be there.
            true => (from + 0.5).min(whole),
            false => self.ask.to.unwrap_or(whole).min(whole),
        };
        if from >= whole {
            return Err("The part begins after the video ends".into());
        }
        if (from, to) == (0.0, whole) {
            return Ok(c);
        }
        let (mut cuts, mut ranges, mut at) = (Vec::new(), Vec::new(), 0.0);
        for (k, r) in c.cuts.iter().zip(&c.item.ranges) {
            let end = at + k.out_len();
            let (a, b) = (from.max(at), to.min(end));
            if b - a > 0.001 {
                let rec = |t: f64| k.start + (t - at) * k.speed;
                let (start, stop) = (rec(a), rec(b).min(k.end));
                cuts.push(Cut {
                    start,
                    end: stop,
                    ..k.clone()
                });
                ranges.push(Range {
                    start,
                    end: stop,
                    ..r.clone()
                });
            }
            at = end;
        }
        (c.cuts, c.item.ranges) = (cuts, ranges);
        Ok(c)
    }
}

/// How sound is packed in a file, as arguments.
fn sound_args(p: &Preset) -> Vec<String> {
    let rate = format!("{}k", p.sound_rate);
    let args: &[&str] = match p.sound {
        Sound::Aac => &["-c:a", "aac", "-b:a", &rate],
        Sound::Opus => &["-c:a", "libopus", "-b:a", &rate],
        Sound::Mp3 => &["-c:a", "libmp3lame", "-b:a", &rate, "-id3v2_version", "3"],
        Sound::Flac => &["-c:a", "flac"],
        Sound::Pcm => &["-c:a", "pcm_s24le"],
        Sound::None => &["-an"],
    };
    args.iter().map(|a| (*a).to_owned()).collect()
}

/// Writes `from`, in the folder `dir`, as the preset says: its picture as it is where it is in
/// the right codec already. The names of what was made, the file itself first.
pub(crate) fn finish(
    ctx: &mut Ctx,
    dir: &Path,
    from: &str,
    plan: &Plan,
    cuts: &[Cut],
    commands: &mut Vec<String>,
) -> Result<Vec<String>> {
    let p = &plan.preset;
    let total: f64 = cuts.iter().map(Cut::out_len).sum();
    if p.picture == Some(Codec::Pictures) {
        fs::create_dir_all(dir.join("pictures")).map_err(|e| e.to_string())?;
    }
    let out = match p.picture {
        Some(Codec::Pictures) if plan.ask.frame => "picture.png".to_owned(),
        Some(Codec::Pictures) => "pictures/%05d.png".to_owned(),
        _ => format!("clip.{}", p.file),
    };
    let marks = match plan.ask.no_chapters || plan.ask.frame {
        true => Vec::new(),
        false => chapters::within(&plan.chapters, cuts),
    };
    let chaptered = marks.len() > 1 && !matches!(p.file.as_str(), "wav" | "gif" | "png");
    let mut args: Vec<String> = vec!["-i".into(), from.into()];
    if chaptered {
        write(&dir.join("chapters.txt"), &chapters::listed(&marks, total))?;
        args.extend(["-i", "chapters.txt"].map(String::from));
    }
    // Sound alone shows the picture of its first chapter.
    let pictures = match plan.sound_only() && chaptered {
        true => chapters::pictures(ctx, dir, &marks),
        false => Vec::new(),
    };
    let cover = pictures.iter().flatten().next().cloned();
    if let Some(c) = &cover {
        args.extend(["-i".into(), c.to_string_lossy().into_owned()]);
    }
    // Nothing of what was made on the way; for all at once, the chapters would lose their names.
    args.extend(["-map_metadata:g", "-1", "-map_metadata:s", "-1"].map(String::from));
    if chaptered {
        args.extend(["-map_chapters", "1"].map(String::from));
    }
    match p.picture {
        None => {
            args.extend(["-map", "0:a:0"].map(String::from));
            if cover.is_some() {
                args.extend(
                    ["-map", "2:v:0", "-c:v", "copy", "-disposition:v:0", "attached_pic"]
                        .map(String::from),
                );
            }
        }
        Some(Codec::Gif) => args.extend(
            [
                "-filter_complex",
                // Colours of its own, and few of them where little moves.
                "[0:v]split[a][b];[a]palettegen=stats_mode=diff[p];[b][p]paletteuse=dither=bayer:bayer_scale=4:diff_mode=rectangle[v]",
                "-map",
                "[v]",
            ]
            .map(String::from),
        ),
        Some(c) => {
            args.extend(["-map", "0:v:0", "-map", "0:a:0?"].map(String::from));
            match plan.direct() {
                Some(_) => args.extend(["-c:v", "copy"].map(String::from)),
                None => args.extend(plan.codec(ctx)),
            }
            if c == Codec::H265 && matches!(p.file.as_str(), "mp4" | "mov") {
                // Players by Apple ask for this name.
                args.extend(["-tag:v", "hvc1"].map(String::from));
            }
            if plan.ask.frame {
                args.extend(["-frames:v", "1", "-update", "1"].map(String::from));
            }
        }
    }
    args.extend(sound_args(p));
    args.extend(plan.ask.about.args(&p.file));
    if matches!(p.file.as_str(), "mp4" | "mov" | "m4a") {
        args.extend(["-movflags", "+faststart"].map(String::from));
    }
    args.push(out.clone());
    ffmpeg(ctx, dir, &args, total, commands)?;
    let file = dir.join(&out);
    if p.file == "mp3" && chaptered {
        chapters::into_mp3(&file, &marks, &pictures, total)?;
    }
    for made in pictures.into_iter().flatten() {
        let _ = fs::remove_file(made);
    }
    let _ = fs::remove_file(dir.join("chapters.txt"));
    if plan.ask.frame {
        about::into_png(&file, &plan.ask.about)?;
    }
    Ok(vec![match p.picture {
        Some(Codec::Pictures) if !plan.ask.frame => "pictures/00001.png".to_owned(),
        _ => out,
    }])
}

/// Everything an export may leave in its folder.
pub(crate) fn clear(dir: &Path) {
    for kind in FILES {
        let _ = fs::remove_file(dir.join(format!("clip.{kind}")));
    }
    for name in ["picture.png", "film.mkv", "chapters.txt"] {
        let _ = fs::remove_file(dir.join(name));
    }
    let _ = fs::remove_dir_all(dir.join("pictures"));
    for e in fs::read_dir(dir).into_iter().flatten().flatten() {
        if e.path().extension().is_some_and(|e| e == "wav") {
            let _ = fs::remove_file(e.path());
        }
    }
}

#[cfg(test)]
mod tests;
