//! `aftercast.toml`: typed config, loader and validation (specs/03-config.md).
//!
//! Validation happens during deserialization (enums, regexes, unknown keys), so every
//! error carries the file, line and column of the offending key or value.

mod overlay;
mod post;
mod write;

pub use overlay::*;
pub use post::*;
pub use write::*;

use std::collections::BTreeMap;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use regex::Regex;
use serde::{Deserialize, Deserializer, Serialize};

use crate::error::{Error, Result, parse_toml};

#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    pub channel: Channel,
    pub paths: Paths,
    pub youtube: Youtube,
    pub obs: Obs,
    pub stream: Stream,
    pub readme: Readme,
    /// Free-form values available to templates as `{{ vars.key }}`.
    pub vars: toml::Table,
    pub bot: Bot,
    pub overlay: Overlay,
    /// `[plugins.<id>]`: installed overlay plugins (specs/2026-11-23-overlay-plugins.md).
    pub plugins: BTreeMap<String, PluginCfg>,
    /// `[plugin_registry]`: where `plugin search` and `plugin add <id>` look, and whose packages to trust.
    pub plugin_registry: PluginRegistry,
    pub captions: LiveCaptions,
    pub capture: Capture,
    pub hotkeys: Hotkeys,
    pub post: Post,
    pub render: Render,
    pub external: External,
    pub tui: Tui,
    pub notify: Notify,
    pub record: Record,
    /// `[app]`: the desktop app itself.
    pub app: App,
    /// `[keys]`: which keys the apps have, and those you changed (`action`).
    pub keys: crate::action::Keys,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct App {
    /// Look on GitHub for a newer version after a start and once a day, and bring it down. It
    /// is put in only when you say so.
    pub updates: bool,
    /// Times in the editor as hours, minutes, seconds and frames, in place of seconds.
    pub timecode: bool,
}

impl Default for App {
    fn default() -> Self {
        Self {
            updates: true,
            timecode: false,
        }
    }
}

/// `[record]`: recording without streaming (`aftercast record`).
#[derive(Debug, Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Record {
    /// What the retake key `x` cuts: the last this many seconds (1 to 120).
    pub retake_s: u32,
    /// Seconds counted down before the recording starts (0 starts at once).
    pub countdown_s: u32,
    /// Warn when the mic stays silent this many seconds while recording (0 is off).
    pub silent_mic_s: u32,
}

impl Default for Record {
    fn default() -> Self {
        Self {
            retake_s: 10,
            countdown_s: 3,
            silent_mic_s: 10,
        }
    }
}

/// `[plugin_registry]`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct PluginRegistry {
    /// Registry files: `{ "plugins": [{ "id", "name", "source", "sha256", ... }] }`, as URLs or paths.
    pub urls: Vec<String>,
    /// Publishers you trust: `"name:base64-public-key"` (see `aftercast plugin keygen`).
    pub trusted_keys: Vec<String>,
    /// Refuse a plugin package that is not signed by a trusted key.
    pub require_signed: bool,
}

/// `[plugins.<id>]`: where an overlay plugin sits and what its settings are. Frame fields
/// that are not set come from the plugin's manifest.
#[derive(Debug, Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct PluginCfg {
    pub enabled: bool,
    /// The plugin's own skin; empty wears the pack (`[overlay] skin`).
    pub skin: String,
    pub x: Option<i16>,
    pub y: Option<i16>,
    pub width: Option<u16>,
    pub height: Option<u16>,
    pub size: Option<u16>,
    pub rotate: Option<i16>,
    pub align: Option<Align>,
    pub bg: Option<String>,
    pub opacity: Option<u8>,
    /// Shows in the status bar instead of its own frame (only for a plugin whose manifest has
    /// `[dock]`).
    pub dock: bool,
    /// Docked: stays in its place while the others scroll like a ticker.
    pub pin: bool,
    /// `[plugins.<id>.params]`: the values of the plugin's `[[param]]`s.
    pub params: toml::Table,
    /// `[plugins.<id>.parts.<skin>.<part>]`: where the user dragged the plugin's movable parts,
    /// for each skin (each skin lays itself out differently).
    pub parts: BTreeMap<String, BTreeMap<String, PartPos>>,
}

/// Where a movable part sits in its plugin's frame, in the frame's own pixels.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct PartPos {
    pub x: Option<i16>,
    pub y: Option<i16>,
    pub w: Option<u16>,
}

impl Default for PluginCfg {
    fn default() -> Self {
        Self {
            enabled: true,
            skin: String::new(),
            x: None,
            y: None,
            width: None,
            height: None,
            size: None,
            rotate: None,
            align: None,
            bg: None,
            opacity: None,
            dock: false,
            pin: false,
            params: toml::Table::new(),
            parts: BTreeMap::new(),
        }
    }
}

/// `[notify]`: notifications on the desktop (Windows toasts), even while another app has focus.
#[derive(Debug, Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Notify {
    /// A Super Chat, Super Sticker or membership pops up with who and how much.
    pub supporters: bool,
    /// With Windows' notification sound.
    pub sound: bool,
}

impl Default for Notify {
    fn default() -> Self {
        Self {
            supporters: true,
            sound: true,
        }
    }
}

/// `[tui]`: how the terminal UI looks; changed from its settings page (`,`).
#[derive(Debug, Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Tui {
    /// Wrap every chat message, Inbox item and log event instead of cutting it.
    pub wrap_lines: bool,
    /// Pulsing dots, spinners and gliding panes; off keeps everything still.
    pub animations: bool,
    /// Every chat author gets their own color.
    pub name_colors: bool,
    /// How Home arranges its sections.
    pub home_layout: HomeLayout,
}

impl Default for Tui {
    fn default() -> Self {
        Self {
            wrap_lines: false,
            animations: true,
            name_colors: true,
            home_layout: HomeLayout::Columns,
        }
    }
}

/// How Home arranges its cards (Checks, Status, Audio, On air) under the primary card
/// (`tui.home_layout`; `v` on Home cycles them).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum HomeLayout {
    /// A 2 by 2 grid: Checks and Status on top, On air and Audio below. Layouts that
    /// were removed load as this one.
    #[serde(alias = "page", alias = "row", alias = "classic")]
    Columns,
    /// Three tabs: Checks (with Status), Audio, On air.
    Tabs,
}

impl HomeLayout {
    pub const ALL: [HomeLayout; 2] = [HomeLayout::Columns, HomeLayout::Tabs];

    pub fn name(self) -> &'static str {
        match self {
            HomeLayout::Columns => "columns",
            HomeLayout::Tabs => "tabs",
        }
    }
}

impl Config {
    /// Loads and validates the config file.
    pub fn load(path: &Path) -> Result<Self> {
        match fs::read_to_string(path) {
            Ok(text) => parse_toml(path, &text),
            Err(e) if e.kind() == ErrorKind::NotFound => {
                Err(Error::ConfigMissing(path.to_path_buf()))
            }
            Err(e) => Err(Error::io(path)(e)),
        }
    }
}

/// True for `"keyring:<name>"` / `"env:<NAME>"` references and empty values.
pub fn is_secret_ref(value: &str) -> bool {
    value.is_empty() || value.starts_with("keyring:") || value.starts_with("env:")
}

#[derive(Debug, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Channel {
    pub series: String,
    pub short: String,
    pub episode_prefix: String,
    pub episode_pad: usize,
    pub title_mode: TitleMode,
    pub title_format: String,
}

impl Default for Channel {
    fn default() -> Self {
        Self {
            series: "Insomnia Driven Development".into(),
            short: "IDD".into(),
            episode_prefix: "ep".into(),
            episode_pad: 3,
            title_mode: TitleMode::Keep,
            title_format: "{{ channel.short }} #{{ stream.episode_padded }} · {% if quest is defined %}{{ quest.title }}{% else %}Live coding{% endif %}".into(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TitleMode {
    Keep,
    Format,
}

#[derive(Debug, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Paths {
    pub sessions: PathBuf,
    pub templates: PathBuf,
    pub editor: String,
    pub ffmpeg: PathBuf,
    pub ffprobe: PathBuf,
    pub yt_dlp: PathBuf,
    pub python: PathBuf,
    pub whisper_cli: PathBuf,
    pub tesseract: PathBuf,
}

impl Default for Paths {
    fn default() -> Self {
        Self {
            sessions: "sessions".into(),
            templates: "templates".into(),
            editor: "code".into(),
            ffmpeg: "ffmpeg".into(),
            ffprobe: "ffprobe".into(),
            yt_dlp: "yt-dlp".into(),
            python: "python".into(),
            whisper_cli: "whisper-cli".into(),
            tesseract: "tesseract".into(),
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Youtube {
    pub client_secret_file: PathBuf,
    pub token_profile: String,
    pub push_on_start: bool,
    pub push_on_end: bool,
    pub live_autosync: bool,
    pub autosync_debounce_s: u64,
    pub autosync_min_interval_s: u64,
    pub daily_quota_reserve: u32,
    /// Longest wait before reopening chat after YouTube closed it with no new messages
    /// (each reopen costs 5 units; YouTube closes the stream about every 10 s).
    pub chat_idle_max_s: u64,
    pub bot_profile: Option<String>,
    /// Quota cost overrides by API method name, e.g. `"videos.update" = 50`.
    pub costs: BTreeMap<String, u32>,
}

impl Default for Youtube {
    fn default() -> Self {
        Self {
            client_secret_file: "state/client_secret.json".into(),
            token_profile: "main".into(),
            push_on_start: true,
            push_on_end: true,
            live_autosync: false,
            autosync_debounce_s: 5,
            autosync_min_interval_s: 90,
            daily_quota_reserve: 1500,
            chat_idle_max_s: 30,
            bot_profile: None,
            costs: BTreeMap::new(),
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Obs {
    pub url: String,
    /// Secret: `"keyring:<name>"`, `"env:<NAME>"` or a plain value.
    pub password: String,
    pub require_recording: bool,
    /// While a session runs, OBS records into its `media` folder (the previous folder is
    /// restored on exit), so the master lives with the session and a quit draft keeps none.
    pub record_into_session: bool,
    /// Start OBS when it is not running (its WebSocket on this computer), never in safe mode.
    pub launch: bool,
    /// While the broadcast waits for Go Live, OBS starts streaming by itself (YouTube sees the
    /// video, then Go Live takes the broadcast live at once). Tried once per session.
    pub auto_stream: bool,
    /// Leaving the privacy scene is a cut, not your transition (a stinger): while the privacy
    /// scene is on air OBS uses its Cut transition, and your own comes back afterwards.
    pub privacy_cut: bool,
    /// `obs64.exe`; empty finds it in Program Files.
    pub path: PathBuf,
    pub scenes: ObsScenes,
    pub facecam: Facecam,
}

/// `[obs.facecam]`: the camera source hides while the mouse pointer is over its place on
/// the screen, so what is under it can be read, and comes back when the pointer leaves.
#[derive(Debug, Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Facecam {
    pub enabled: bool,
    /// Read where the camera is from OBS (it can sit elsewhere in each scene). `x`, `y`,
    /// `width` and `height` below are used until OBS answers, or when this is off.
    pub auto: bool,
    /// The OBS source to hide (in the scene on air).
    pub source: String,
    /// The screen the pointer moves on: `\\.\DISPLAYn` as Windows Settings numbers it
    /// (1, 2, ...). 0 takes the monitor the on-air scene's display capture shows (the
    /// primary screen when it has none).
    pub monitor: u8,
    /// Where the camera sits on the 1920x1080 canvas, which is the screen OBS captures
    /// (the pointer is scaled from the primary screen to it).
    pub x: u16,
    pub y: u16,
    pub width: u16,
    pub height: u16,
    /// Pixels around the camera that count as over it.
    pub margin: u16,
    /// The camera returns this long after the pointer left (so it does not flicker).
    pub return_ms: u32,
}

impl Facecam {
    /// The configured place: left, top, width, height.
    pub fn rect(&self) -> [f32; 4] {
        [self.x, self.y, self.width, self.height].map(f32::from)
    }

    /// Whether the canvas point is over `rect` (left, top, width, height) or its margin.
    pub fn over(&self, rect: [f32; 4], px: f32, py: f32) -> bool {
        let m = f32::from(self.margin);
        let [x, y, w, h] = rect;
        px >= x - m && px <= x + w + m && py >= y - m && py <= y + h + m
    }
}

impl Default for Facecam {
    fn default() -> Self {
        Self {
            enabled: false,
            auto: true,
            monitor: 0,
            source: "Video Capture Device".into(),
            x: 1360,
            y: 680,
            width: 560,
            height: 400,
            margin: 40,
            return_ms: 600,
        }
    }
}

impl Default for Obs {
    fn default() -> Self {
        Self {
            url: "ws://127.0.0.1:4455".into(),
            password: "keyring:obs".into(),
            require_recording: true,
            record_into_session: true,
            launch: true,
            auto_stream: true,
            privacy_cut: false,
            path: PathBuf::new(),
            scenes: ObsScenes::default(),
            facecam: Facecam::default(),
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ObsScenes {
    pub main: String,
    pub brb: String,
    pub privacy: String,
    pub starting: String,
    pub ending: String,
}

impl ObsScenes {
    /// The settings that name `scene`, each with what it is for.
    pub fn roles(&self, scene: &str) -> Vec<(&'static str, &'static str)> {
        let all = [
            (&self.main, "obs.scenes.main", "main"),
            (&self.brb, "obs.scenes.brb", "break"),
            (&self.privacy, "obs.scenes.privacy", "privacy"),
            (&self.starting, "obs.scenes.starting", "starting"),
            (&self.ending, "obs.scenes.ending", "ending"),
        ];
        all.into_iter()
            .filter(|(name, ..)| *name == scene)
            .map(|(_, key, word)| (key, word))
            .collect()
    }

    pub fn all(&self) -> [&str; 5] {
        [
            &self.main,
            &self.brb,
            &self.privacy,
            &self.starting,
            &self.ending,
        ]
    }
}

impl Default for ObsScenes {
    fn default() -> Self {
        Self {
            main: "Code".into(),
            brb: "BRB".into(),
            privacy: "Privacy".into(),
            starting: "Starting Soon".into(),
            ending: "Ending".into(),
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Stream {
    pub default_latency_s: f64,
    pub first_chapter_title: String,
    /// Chapter while the starting scene is on air; `first_chapter_title` begins when it leaves.
    pub starting_chapter_title: String,
    /// Chapter while the ending scene is on air.
    pub ending_chapter_title: String,
    pub chapter_on_quest_change: bool,
    pub chapter_on_brb: bool,
    pub chapter_on_question: bool,
    /// Wrap a `:latency` measurement in a "Latency check" chapter, so viewers can skip it.
    pub chapter_on_latency: bool,
    /// Measure the latency by itself while live: a small counter stays on the `latency`
    /// overlay and its frame is read from the public stream (needs yt-dlp, ffmpeg, GLM-OCR).
    pub auto_latency: bool,
    /// Seconds between automatic measurements (60 to 3600).
    pub auto_latency_interval_s: u32,
    /// OBS shows cameras, captures and audio this late (0 to 500 ms), so live captions land
    /// on the words; overlays and scene switches wait as long. 0 is off.
    pub delay_ms: u32,
    /// `:end` first shows the `ending` scene, asking how long (prefilled with
    /// `end_screen_s`), then stops streaming, recording and the virtual camera.
    pub end_screen: bool,
    /// Seconds of end screen `:end` offers (1 to 600).
    pub end_screen_s: u32,
    /// `:end` also completes the broadcast on YouTube. Off: only OBS stops, YouTube is left
    /// as it is (it may still end by itself when the encoder drops).
    pub end_on_youtube: bool,
    /// Go Live opens on the `starting` scene (with the starting overlay counting up); Enter
    /// in the TUI moves on to the main scene.
    pub starting_screen: bool,
}

impl Default for Stream {
    fn default() -> Self {
        Self {
            default_latency_s: 5.0,
            first_chapter_title: "Start".into(),
            starting_chapter_title: "Starting Soon".into(),
            ending_chapter_title: "Ending".into(),
            chapter_on_quest_change: true,
            chapter_on_brb: true,
            chapter_on_question: false,
            chapter_on_latency: true,
            auto_latency: false,
            auto_latency_interval_s: 300,
            delay_ms: 0,
            end_screen: true,
            end_screen_s: 30,
            end_on_youtube: false,
            starting_screen: true,
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Readme {
    pub seed_template: String,
    pub max_chars: usize,
    pub expose_env: Vec<String>,
    pub link_style: LinkStyle,
}

impl Default for Readme {
    fn default() -> Self {
        Self {
            seed_template: "session-readme.md".into(),
            max_chars: 5000,
            expose_env: Vec::new(),
            link_style: LinkStyle::TextColonUrl,
        }
    }
}

/// How `[text](url)` is written in the plain-text description.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LinkStyle {
    /// `text: url`
    TextColonUrl,
    /// `text (url)`
    TextParenUrl,
}

#[derive(Debug, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Bot {
    pub enabled: bool,
    pub prefix: String,
    pub global_cooldown_s: u64,
    pub user_cooldown_s: u64,
    pub default_reply: ReplyMode,
    pub max_chat_replies_per_hour: u32,
    /// Channel ids (UC...) that get owner commands, like a second account on a phone.
    pub owner_accounts: Vec<String>,
    pub commands: BTreeMap<String, BotCommand>,
    pub moderation: Moderation,
}

impl Default for Bot {
    fn default() -> Self {
        Self {
            enabled: true,
            prefix: "!".into(),
            global_cooldown_s: 3,
            user_cooldown_s: 20,
            default_reply: ReplyMode::Overlay,
            max_chat_replies_per_hour: 30,
            owner_accounts: Vec::new(),
            commands: BTreeMap::new(),
            moderation: Moderation::default(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ReplyMode {
    Overlay,
    Chat,
    Both,
}

/// A custom static chat command (`[bot.commands]`).
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BotCommand {
    pub text: String,
    /// `None` uses `bot.default_reply`.
    pub reply: Option<ReplyMode>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Moderation {
    pub delete_links_from_non_mods: bool,
    pub banned_words: Vec<String>,
}

/// `[captions]`: live captions from the microphone on the `captions` overlay.
#[derive(Debug, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct LiveCaptions {
    pub enabled: bool,
    /// Microphone name as ffmpeg lists it (`ffmpeg -list_devices true -f dshow -i dummy`).
    pub device: String,
    /// faster-whisper model; runs on the GPU next to OBS.
    pub model: String,
}

impl Default for LiveCaptions {
    fn default() -> Self {
        Self {
            enabled: false,
            device: String::new(),
            model: "large-v3-turbo".into(),
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Capture {
    pub keys: bool,
    /// Editors and terminals: typed text is kept without asking Windows whether the focused
    /// field is a password box (which would switch Electron apps into screen reader mode).
    #[serde(alias = "keys_allow_apps")]
    pub keys_trusted_apps: Vec<String>,
    /// Apps where nothing is recorded or shown (password managers, Windows sign-in prompts).
    pub keys_deny_apps: Vec<String>,
    pub keys_deny_title_patterns: Vec<Pattern>,
    pub shell: bool,
    pub shell_spool: PathBuf,
    pub secret_patterns: Vec<Pattern>,
    pub git_roots: Vec<PathBuf>,
    pub git_max_depth: usize,
}

impl Default for Capture {
    fn default() -> Self {
        Self {
            keys: true,
            keys_trusted_apps: [
                "Code.exe",
                "Code - Insiders.exe",
                "Cursor.exe",
                "Zed.exe",
                "WindowsTerminal.exe",
                "wezterm-gui.exe",
                "alacritty.exe",
                "nvim.exe",
                "nvim-qt.exe",
                "neovide.exe",
                "pwsh.exe",
                "powershell.exe",
                "conhost.exe",
            ]
            .map(String::from)
            .into(),
            keys_deny_apps: [
                "Bitwarden.exe",
                "1Password.exe",
                "KeePass.exe",
                "KeePassXC.exe",
                "Dashlane.exe",
                "NordPass.exe",
                "Enpass.exe",
                "Proton Pass.exe",
                "CredentialUIBroker.exe",
                "consent.exe",
                "LogonUI.exe",
                "LockApp.exe",
            ]
            .map(String::from)
            .into(),
            keys_deny_title_patterns: patterns(DENY_TITLES),
            shell: true,
            shell_spool: "state/shell-spool.jsonl".into(),
            secret_patterns: patterns(SECRETS),
            git_roots: Vec::new(),
            git_max_depth: 3,
        }
    }
}

const DENY_TITLES: &[&str] = &[
    "(?i)passw",
    "(?i)passcode",
    "(?i)bitwarden",
    "(?i)1password",
    "(?i)keepass",
    r"(?i)\.env",
    "(?i)secret",
    "(?i)credential",
    "(?i)log ?in",
    "(?i)sign ?in",
    "(?i)sign ?up",
    "(?i)two-factor|2fa|verification code|one-time code",
    "(?i)incognito|inprivate|private browsing",
];
const SECRETS: &[&str] = &[
    "sk-[A-Za-z0-9_-]{20,}",
    "ghp_[A-Za-z0-9]{30,}",
    "github_pat_[A-Za-z0-9_]{30,}",
    "AKIA[0-9A-Z]{16}",
    "AIza[0-9A-Za-z_-]{35}",
    "xox[baprs]-[A-Za-z0-9-]{10,}",
    "-----BEGIN [A-Z ]*PRIVATE KEY-----",
];

/// A regex of the config. Compiling takes far longer than reading the whole config, and most
/// that read it look for nothing: one of ours is compiled when it is first asked, any other
/// when the config is loaded, so that a mistake in it is told.
#[derive(Debug, Clone)]
pub struct Pattern {
    src: String,
    regex: OnceLock<Regex>,
}

impl std::ops::Deref for Pattern {
    type Target = Regex;

    fn deref(&self) -> &Regex {
        self.regex
            .get_or_init(|| Regex::new(&self.src).expect("checked when it was read"))
    }
}

impl<'de> Deserialize<'de> for Pattern {
    fn deserialize<D: Deserializer<'de>>(d: D) -> std::result::Result<Self, D::Error> {
        let src = String::deserialize(d)?;
        if DENY_TITLES.contains(&&*src) || SECRETS.contains(&&*src) {
            return Ok(Self::ours(&src));
        }
        let compiled = Regex::new(&src).map_err(|e| {
            // regex errors span several lines; the last one names the problem.
            let msg = e.to_string();
            let reason = msg.lines().last().unwrap_or_default();
            serde::de::Error::custom(format!(
                "invalid regex {src:?}: {}",
                reason.trim_start_matches("error: ")
            ))
        })?;
        Ok(Self {
            src,
            regex: compiled.into(),
        })
    }
}

impl Pattern {
    fn ours(src: &str) -> Self {
        Self {
            src: src.to_owned(),
            regex: OnceLock::new(),
        }
    }
}

fn patterns(sources: &[&str]) -> Vec<Pattern> {
    sources.iter().map(|s| Pattern::ours(s)).collect()
}

#[derive(Debug, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Hotkeys {
    pub mark: String,
    pub checkpoint: String,
    pub privacy: String,
    pub brb: String,
}

impl Default for Hotkeys {
    fn default() -> Self {
        Self {
            mark: "Ctrl+Alt+M".into(),
            checkpoint: "Ctrl+Alt+C".into(),
            privacy: "Ctrl+Alt+P".into(),
            brb: "Ctrl+Alt+B".into(),
        }
    }
}

#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct External {
    /// Current quest JSON written by an external app; empty = none.
    pub current_quest_file: PathBuf,
}

#[cfg(test)]
mod tests;
