//! `[overlay]`: what the overlays show, where, and in what look.

use super::*;

#[derive(Debug, Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Overlay {
    pub port: u16,
    pub font_mono: String,
    pub font_sans: String,
    pub bg: String,
    pub accent: String,
    pub fg: String,
    pub muted: String,
    /// Overlay names from front to back, as OBS stacks their sources (see [`Overlay::order`]).
    #[serde(deserialize_with = "overlay_order")]
    pub order: Vec<String>,
    /// The skin pack: every overlay wears this skin unless `[overlay.<name>] skin` says
    /// otherwise. Built in: `nvim`, `clean`, `broadcast`, `glass`, `minimal`; more from
    /// `<home>/overlays/skins/<overlay>/<skin>.css`.
    #[serde(deserialize_with = "skin_pack")]
    pub skin: String,
    /// Picture on the starting screen: a file in `<home>/overlays` (the aftercast mark when
    /// it is missing).
    pub avatar: String,
    /// `[overlay.<name>]`: each overlay's frame on the 1920x1080 canvas.
    pub now: Framed<0>,
    pub question: Framed<1>,
    pub toast: Framed<2>,
    pub brb: Framed<3>,
    pub latency: Framed<4>,
    pub chapters: Framed<5>,
    pub keys: Framed<6>,
    pub captions: Framed<7>,
    /// The starting screen: full canvas, behind everything.
    pub starting: Framed<8>,
    /// A thin bar where `dock`ed overlays share the space.
    pub status: Framed<9>,
    /// The animation that plays for a Super Chat.
    pub alert: Framed<10>,
    /// `[overlay.bar]`: what the status bar does with its segments.
    pub bar: Bar,
    /// `[overlay.brb_screen]`: the picture, QR code and texts of the BRB screen.
    pub brb_screen: BrbScreen,
    /// `[overlay.sound]`: sound effects of the alert.
    pub sound: Sound,
}

/// `[overlay.brb_screen]`: what the BRB screen shows besides its title and music.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct BrbScreen {
    /// Your picture (`[overlay] avatar`).
    pub pfp: bool,
    pub pfp_shape: PfpShape,
    /// Picture size in pixels (80 to 700).
    pub pfp_size: u16,
    /// The QR code.
    pub qr: bool,
    /// QR size in pixels (120 to 800).
    pub qr_size: u16,
    /// What the QR code holds: any URL or text. Empty: your UPI id (`[vars.support] upi`).
    pub qr_link: String,
    /// The words under the QR code.
    pub qr_caption: String,
    /// Your own lines of text under the title (a handle, a link, ...).
    pub text: Vec<String>,
    /// Where each part stands (top left, pixels in the frame) once moved by hand; unset: it
    /// takes its place in the layout. Parts: `title` (with the timer), `text`, `music`, `pfp`, `qr`.
    pub title_x: Option<i16>,
    pub title_y: Option<i16>,
    pub text_x: Option<i16>,
    pub text_y: Option<i16>,
    pub music_x: Option<i16>,
    pub music_y: Option<i16>,
    pub pfp_x: Option<i16>,
    pub pfp_y: Option<i16>,
    pub qr_x: Option<i16>,
    pub qr_y: Option<i16>,
    /// Width of the music card once it is moved by hand (300 to 1800; unset: 1100).
    pub music_w: Option<u16>,
    /// What a skin changes (`[overlay.brb_screen.skins.<skin>]`): the places and sizes above,
    /// so each skin has its own arrangement.
    pub skins: BTreeMap<String, BrbLook>,
}

/// One skin's arrangement of the BRB screen; unset fields fall back to `[overlay.brb_screen]`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct BrbLook {
    pub pfp_size: Option<u16>,
    pub qr_size: Option<u16>,
    pub music_w: Option<u16>,
    pub title_x: Option<i16>,
    pub title_y: Option<i16>,
    pub text_x: Option<i16>,
    pub text_y: Option<i16>,
    pub music_x: Option<i16>,
    pub music_y: Option<i16>,
    pub pfp_x: Option<i16>,
    pub pfp_y: Option<i16>,
    pub qr_x: Option<i16>,
    pub qr_y: Option<i16>,
}

impl BrbScreen {
    /// The options as the skin worn sees them, as JSON (its own fields over the common ones).
    pub fn effective(&self, skin: &str) -> serde_json::Value {
        let mut v = serde_json::to_value(self).unwrap_or_default();
        if let (Some(own), Some(map)) = (self.skins.get(skin), v.as_object_mut())
            && let Ok(serde_json::Value::Object(own)) = serde_json::to_value(own)
        {
            for (k, x) in own.into_iter().filter(|(_, x)| !x.is_null()) {
                map.insert(k, x);
            }
        }
        v
    }
}

impl Default for BrbScreen {
    fn default() -> Self {
        Self {
            pfp: true,
            pfp_shape: PfpShape::Circle,
            pfp_size: 320,
            qr: true,
            qr_size: 360,
            qr_link: String::new(),
            qr_caption: "Scan to support".into(),
            text: Vec::new(),
            title_x: None,
            title_y: None,
            text_x: None,
            text_y: None,
            music_x: None,
            music_y: None,
            pfp_x: None,
            pfp_y: None,
            qr_x: None,
            qr_y: None,
            music_w: None,
            skins: BTreeMap::new(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PfpShape {
    Circle,
    Rounded,
    Square,
}

/// `[overlay.bar]`: the status bar's segments.
#[derive(Debug, Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Bar {
    /// Segments from left to right (docked overlays only; the rest are not shown).
    #[serde(deserialize_with = "bar_order")]
    pub order: Vec<String>,
    /// Segments slide in and out, and a changed value flashes.
    pub animate: bool,
    /// The segments scroll left forever, like a ticker.
    pub marquee: bool,
    /// Ticker speed in pixels per second.
    pub speed: u16,
    /// Extra segments at the right end, from `viewers`.
    #[serde(deserialize_with = "bar_extras")]
    pub extras: Vec<String>,
}

impl Default for Bar {
    fn default() -> Self {
        Self {
            order: DOCKABLE.map(String::from).to_vec(),
            animate: true,
            marquee: false,
            speed: 60,
            extras: Vec::new(),
        }
    }
}

/// The segments the bar has besides docked overlays.
pub const BAR_EXTRAS: [&str; 1] = ["viewers"];

pub(super) fn bar_extras<'de, D: Deserializer<'de>>(
    d: D,
) -> std::result::Result<Vec<String>, D::Error> {
    use serde::de::Error as _;
    let mut list = Vec::<String>::deserialize(d)?;
    // The old built-in clock is a plugin now (examples/user-plugins/clock); configs that still
    // name it keep loading.
    list.retain(|n| n != "clock");
    match list.iter().find(|n| !BAR_EXTRAS.contains(&n.as_str())) {
        Some(bad) => Err(D::Error::custom(format!(
            "{bad:?} in the bar extras: only {}",
            BAR_EXTRAS.join(", ")
        ))),
        None => Ok(list),
    }
}

/// `[overlay.bar] order`: names of dockable overlays, or of plugins (which may dock).
pub(super) fn bar_order<'de, D: Deserializer<'de>>(
    d: D,
) -> std::result::Result<Vec<String>, D::Error> {
    use serde::de::Error as _;
    let order = Vec::<String>::deserialize(d)?;
    let bad = order.iter().find(|n| {
        !DOCKABLE.contains(&n.as_str())
            && (FRAMES.iter().any(|f| f.0 == n.as_str()) || !skin_name_ok(n))
    });
    if let Some(bad) = bad {
        return Err(D::Error::custom(format!(
            "{bad:?} in the bar order: only {} and plugins can dock",
            DOCKABLE.join(", ")
        )));
    }
    Ok(order)
}

/// `[overlay.sound]`.
#[derive(Debug, Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Sound {
    pub enabled: bool,
    /// 0 to 100.
    pub volume: u8,
    /// The sound skin: a folder in `<home>/overlays/sounds/` with the alert's sound files
    /// (`coins.wav` for the coin shower, `alert.wav` for any), see the README.
    #[serde(deserialize_with = "skin_pack")]
    pub skin: String,
    /// The BRB's music fades in and out over this many seconds at the start and end of each track.
    pub brb_fade: u8,
    /// The BRB plays this many seconds of each track, from a random place in it (0: the whole
    /// track; a shorter track plays in full).
    pub brb_clip: u16,
}

impl Default for Sound {
    fn default() -> Self {
        Self {
            enabled: true,
            volume: 70,
            skin: "default".into(),
            brb_fade: 5,
            brb_clip: 30,
        }
    }
}

impl Default for Overlay {
    fn default() -> Self {
        Self {
            port: 7878,
            font_mono: "JetBrains Mono".into(),
            font_sans: "Inter".into(),
            bg: "#303030".into(),
            accent: "#FF5555".into(),
            fg: "#FFFFFF".into(),
            muted: "#9A9A9A".into(),
            order: Vec::new(),
            skin: "nvim".into(),
            avatar: "logo.jpg".into(),
            now: Framed::default(),
            question: Framed::default(),
            toast: Framed::default(),
            brb: Framed::default(),
            latency: Framed::default(),
            chapters: Framed::default(),
            keys: Framed::default(),
            captions: Framed::default(),
            starting: Framed::default(),
            status: Framed::default(),
            alert: Framed::default(),
            bar: Bar::default(),
            brb_screen: BrbScreen::default(),
            sound: Sound::default(),
        }
    }
}

impl Overlay {
    /// Every overlay's name, frontmost first: `order` as set (plugin ids included), then
    /// the built-in ones that it does not name.
    pub fn order(&self) -> Vec<String> {
        let mut order: Vec<String> = Vec::new();
        for name in self
            .order
            .iter()
            .chain(DEFAULT_ORDER.map(String::from).iter())
        {
            let known = FRAMES.iter().any(|f| f.0 == name) || self.order.contains(name);
            if known && !order.contains(name) {
                order.push(name.clone());
            }
        }
        order
    }

    /// Every overlay's name and frame, in [`FRAMES`] order.
    pub fn frames(&self) -> [(&'static str, &Frame); 11] {
        [
            (FRAMES[0].0, &self.now),
            (FRAMES[1].0, &self.question),
            (FRAMES[2].0, &self.toast),
            (FRAMES[3].0, &self.brb),
            (FRAMES[4].0, &self.latency),
            (FRAMES[5].0, &self.chapters),
            (FRAMES[6].0, &self.keys),
            (FRAMES[7].0, &self.captions),
            (FRAMES[8].0, &self.starting),
            (FRAMES[9].0, &self.status),
            (FRAMES[10].0, &self.alert),
        ]
    }
}

/// Overlays from front to back when `[overlay] order` does not say.
pub const DEFAULT_ORDER: [&str; 11] = [
    "toast", "alert", "status", "question", "keys", "captions", "now", "chapters", "brb",
    "latency", "starting",
];

/// Overlays that can `dock` in the status bar instead of showing in their own frame.
pub const DOCKABLE: [&str; 5] = ["now", "brb", "latency", "chapters", "toast"];

/// `[overlay] order`: names of built-in overlays only.
/// A skin name: lowercase letters, digits, `-` and `_` (it names a file).
/// A sound file's name as the overlay server serves it.
pub fn sound_file_ok(name: &str) -> bool {
    !name.is_empty()
        && !name.contains("..")
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
}

pub fn skin_name_ok(name: &str) -> bool {
    (1..=32).contains(&name.len())
        && name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'_')
}

/// `[overlay] skin`: the pack every overlay without its own skin wears.
pub(super) fn skin_pack<'de, D: Deserializer<'de>>(d: D) -> std::result::Result<String, D::Error> {
    use serde::de::Error as _;
    let skin = String::deserialize(d)?;
    if !skin_name_ok(&skin) {
        return Err(D::Error::custom(format!(
            "skin {skin:?}: lowercase letters, digits, - and _"
        )));
    }
    Ok(skin)
}

pub(super) fn overlay_order<'de, D: Deserializer<'de>>(
    d: D,
) -> std::result::Result<Vec<String>, D::Error> {
    use serde::de::Error as _;
    let order = Vec::<String>::deserialize(d)?;
    // Built-in names, or the id of an installed plugin (which the config cannot know).
    if let Some(bad) = order
        .iter()
        .find(|n| !FRAMES.iter().any(|f| f.0 == n.as_str()) && !skin_name_ok(n))
    {
        return Err(D::Error::custom(format!(
            "unknown overlay {bad:?} in order"
        )));
    }
    Ok(order)
}

/// Built-in frame per overlay: name, `x`, `y`, `width`, `height`, `align`. Where the
/// content sits up and down in its frame is the overlay's own (keys and questions at the
/// bottom, `now` and toasts at the top, ...; see overlay.css).
pub const FRAMES: [(&str, i16, i16, u16, u16, Align); 11] = [
    ("now", 40, 40, 900, 80, Align::Left),
    ("question", 360, 680, 1200, 340, Align::Center),
    ("toast", 1180, 40, 700, 200, Align::Right),
    ("brb", 0, 0, 1920, 1080, Align::Center),
    ("latency", 460, 390, 1000, 300, Align::Center),
    ("chapters", 40, 960, 900, 80, Align::Left),
    ("keys", 1400, 120, 480, 520, Align::Center),
    ("captions", 260, 740, 1400, 200, Align::Left),
    ("starting", 0, 0, 1920, 1080, Align::Center),
    ("status", 0, 1044, 1920, 36, Align::Left),
    ("alert", 360, 860, 1200, 170, Align::Center),
];

/// Where an overlay sits and how it looks: a box on the canvas the overlay lays its
/// content out in, like a frame in a design tool.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Frame {
    /// Top left corner in canvas pixels; may be off the canvas.
    pub x: i16,
    pub y: i16,
    /// The box the content lays out in, before `size` scales it.
    pub width: u16,
    pub height: u16,
    /// Scale in percent (text and all), from the top left corner.
    pub size: u16,
    /// Degrees clockwise around the frame's center.
    pub rotate: i16,
    /// Content lines up left, center or right in the frame.
    pub align: Align,
    /// Card or bubble color, `#RRGGBB` or `#RGB`; empty uses `[overlay] bg`.
    pub bg: String,
    /// Background opacity in percent.
    pub opacity: u8,
    /// This overlay's own skin; empty wears the pack (`[overlay] skin`).
    pub skin: String,
    /// Shows in the status bar instead of its own frame (see [`DOCKABLE`]).
    pub dock: bool,
    /// Hidden while any of these overlays is on screen, e.g. keys while a question shows.
    pub hide_when: Vec<String>,
    /// Plays no sound (the alert's file, the BRB's music).
    pub mute: bool,
    /// No longer used (the BRB plays `<home>/overlays/sounds/brb/`); still read so old files load.
    pub playlist: String,
    /// The alert's sound: a file in a folder of `<home>/overlays/sounds/` as `folder/file.mp3`
    /// (empty: the sound folder in `[overlay.sound]`, files named after the animations).
    pub sound: String,
    /// The BRB's playlist plays in a random order.
    pub shuffle: bool,
    /// Docked in the status bar: stays in its place while the others scroll like a ticker.
    pub pin: bool,
    /// What each skin changes in the frame, by skin name (`[overlay.<name>.skins.<skin>]`): the
    /// frame is edited per skin, so scaling the coin shower leaves the other animations alone.
    pub skins: BTreeMap<String, SkinFrame>,
}

/// The frame fields a skin may change; what it leaves out comes from the overlay's own frame.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SkinFrame {
    pub x: Option<i16>,
    pub y: Option<i16>,
    pub width: Option<u16>,
    pub height: Option<u16>,
    pub size: Option<u16>,
    pub rotate: Option<i16>,
    pub align: Option<Align>,
    pub bg: Option<String>,
    pub opacity: Option<u8>,
}

impl Frame {
    /// The frame as `skin` wears it: its changes over this one.
    pub fn for_skin(&self, skin: &str) -> Frame {
        let mut f = self.clone();
        if let Some(s) = self.skins.get(skin) {
            f.x = s.x.unwrap_or(f.x);
            f.y = s.y.unwrap_or(f.y);
            f.width = s.width.unwrap_or(f.width);
            f.height = s.height.unwrap_or(f.height);
            f.size = s.size.unwrap_or(f.size);
            f.rotate = s.rotate.unwrap_or(f.rotate);
            f.align = s.align.unwrap_or(f.align);
            f.bg = s.bg.clone().unwrap_or(f.bg);
            f.opacity = s.opacity.unwrap_or(f.opacity);
        }
        f
    }
}

/// An overlay's [`Frame`]; the index picks its defaults in [`FRAMES`], so a table that
/// sets only `x` keeps that overlay's own size and alignment.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Framed<const I: usize>(pub Frame);

impl<const I: usize> std::ops::Deref for Framed<I> {
    type Target = Frame;
    fn deref(&self) -> &Frame {
        &self.0
    }
}

impl<const I: usize> Default for Framed<I> {
    fn default() -> Self {
        let (_, x, y, width, height, align) = FRAMES[I];
        Self(Frame {
            x,
            y,
            width,
            height,
            size: 100,
            rotate: 0,
            align,
            bg: String::new(),
            opacity: 100,
            skin: String::new(),
            dock: false,
            hide_when: Vec::new(),
            mute: false,
            playlist: String::new(),
            sound: String::new(),
            shuffle: true,
            pin: false,
            skins: BTreeMap::new(),
        })
    }
}

// By hand: serde's derive does not take const generics.
impl<'de, const I: usize> Deserialize<'de> for Framed<I> {
    fn deserialize<D: Deserializer<'de>>(d: D) -> std::result::Result<Self, D::Error> {
        use serde::de::Error as _;
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Raw {
            x: Option<i16>,
            y: Option<i16>,
            width: Option<u16>,
            height: Option<u16>,
            size: Option<u16>,
            rotate: Option<i16>,
            align: Option<Align>,
            bg: Option<String>,
            opacity: Option<u8>,
            skin: Option<String>,
            dock: Option<bool>,
            hide_when: Option<Vec<String>>,
            mute: Option<bool>,
            playlist: Option<String>,
            sound: Option<String>,
            shuffle: Option<bool>,
            pin: Option<bool>,
            skins: Option<BTreeMap<String, RawSkin>>,
        }
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct RawSkin {
            x: Option<i16>,
            y: Option<i16>,
            width: Option<u16>,
            height: Option<u16>,
            size: Option<u16>,
            rotate: Option<i16>,
            align: Option<Align>,
            bg: Option<String>,
            opacity: Option<u8>,
        }
        let raw = Raw::deserialize(d)?;
        let def = Self::default().0;
        let f = Frame {
            x: raw.x.unwrap_or(def.x),
            y: raw.y.unwrap_or(def.y),
            width: raw.width.unwrap_or(def.width),
            height: raw.height.unwrap_or(def.height),
            size: raw.size.unwrap_or(def.size),
            rotate: raw.rotate.unwrap_or(def.rotate),
            align: raw.align.unwrap_or(def.align),
            bg: raw.bg.unwrap_or(def.bg),
            opacity: raw.opacity.unwrap_or(def.opacity),
            skin: raw.skin.unwrap_or(def.skin),
            dock: raw.dock.unwrap_or(def.dock),
            hide_when: raw.hide_when.unwrap_or(def.hide_when),
            mute: raw.mute.unwrap_or(def.mute),
            playlist: raw.playlist.unwrap_or(def.playlist),
            sound: raw.sound.unwrap_or(def.sound),
            shuffle: raw.shuffle.unwrap_or(def.shuffle),
            pin: raw.pin.unwrap_or(def.pin),
            skins: raw
                .skins
                .unwrap_or_default()
                .into_iter()
                .map(|(name, s)| {
                    if !skin_name_ok(&name) {
                        return Err(D::Error::custom(format!(
                            "skin {name:?}: lowercase letters, digits, - and _"
                        )));
                    }
                    if s.bg
                        .as_deref()
                        .is_some_and(|b| !b.is_empty() && rgb(b).is_none())
                    {
                        return Err(D::Error::custom("bg: use #RRGGBB, #RGB or \"\""));
                    }
                    if s.opacity.is_some_and(|o| o > 100) {
                        return Err(D::Error::custom("opacity is a percent, 0 to 100"));
                    }
                    if s.size.is_some_and(|z| !(10..=400).contains(&z)) {
                        return Err(D::Error::custom("size is a percent, 10 to 400"));
                    }
                    if s.width == Some(0) || s.height == Some(0) {
                        return Err(D::Error::custom("width and height must be above 0"));
                    }
                    Ok((
                        name,
                        SkinFrame {
                            x: s.x,
                            y: s.y,
                            width: s.width,
                            height: s.height,
                            size: s.size,
                            rotate: s.rotate,
                            align: s.align,
                            bg: s.bg,
                            opacity: s.opacity,
                        },
                    ))
                })
                .collect::<std::result::Result<_, _>>()?,
        };
        if !f.playlist.is_empty() && !skin_name_ok(&f.playlist) {
            return Err(D::Error::custom(format!(
                "playlist {:?}: lowercase letters, digits, - and _",
                f.playlist
            )));
        }
        if !f.sound.is_empty()
            && !f
                .sound
                .split_once('/')
                .is_some_and(|(dir, file)| skin_name_ok(dir) && sound_file_ok(file))
        {
            return Err(D::Error::custom(format!(
                "sound {:?}: folder/file.mp3 (letters, digits, . - and _)",
                f.sound
            )));
        }
        let own = FRAMES[I].0;
        if f.dock && !DOCKABLE.contains(&own) {
            return Err(D::Error::custom(format!(
                "{own} cannot dock in the status bar (only {})",
                DOCKABLE.join(", ")
            )));
        }
        if let Some(bad) = f.hide_when.iter().find(|n| {
            n.as_str() == own || (!FRAMES.iter().any(|fr| fr.0 == n.as_str()) && !skin_name_ok(n))
        }) {
            return Err(D::Error::custom(format!(
                "hide_when {bad:?}: name another overlay"
            )));
        }
        if !f.bg.is_empty() && rgb(&f.bg).is_none() {
            return Err(D::Error::custom(format!(
                "bg {:?}: use #RRGGBB, #RGB or \"\" for the theme color",
                f.bg
            )));
        }
        if !f.skin.is_empty() && !skin_name_ok(&f.skin) {
            return Err(D::Error::custom(format!(
                "skin {:?}: lowercase letters, digits, - and _, or \"\" for the pack",
                f.skin
            )));
        }
        if f.opacity > 100 {
            return Err(D::Error::custom("opacity is a percent, 0 to 100"));
        }
        if !(10..=400).contains(&f.size) {
            return Err(D::Error::custom("size is a percent, 10 to 400"));
        }
        if f.width == 0 || f.height == 0 {
            return Err(D::Error::custom("width and height must be above 0"));
        }
        Ok(Self(f))
    }
}

/// `#RRGGBB` or `#RGB` as red, green, blue.
pub fn rgb(hex: &str) -> Option<(u8, u8, u8)> {
    let h = hex.strip_prefix('#')?;
    let digit = |i: usize, n: usize| u8::from_str_radix(h.get(i..i + n)?, 16).ok();
    match h.len() {
        6 => Some((digit(0, 2)?, digit(2, 2)?, digit(4, 2)?)),
        3 => Some((digit(0, 1)? * 17, digit(1, 1)? * 17, digit(2, 1)? * 17)),
        _ => None,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Align {
    Left,
    Center,
    Right,
}

impl Align {
    pub fn name(self) -> &'static str {
        match self {
            Align::Left => "left",
            Align::Center => "center",
            Align::Right => "right",
        }
    }
}
