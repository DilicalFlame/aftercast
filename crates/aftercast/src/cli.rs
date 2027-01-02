//! Command line interface (specs/02-cli-and-tui.md).

use std::path::PathBuf;

use clap::{ArgAction, Args, Parser, Subcommand, ValueEnum};

#[derive(Debug, Parser)]
#[command(
    name = "aftercast",
    version,
    about = "Stream, record and edit your coding sessions from the command line"
)]
pub struct Cli {
    /// Stream link or 11-char video id; omit to choose between a livestream, a recording and a project
    pub link: Option<String>,

    /// Home folder (overrides AFTERCAST_HOME)
    #[arg(long, global = true, value_name = "PATH")]
    pub home: Option<PathBuf>,

    /// Config file (default: <home>/aftercast.toml)
    #[arg(long, global = true, value_name = "PATH")]
    pub config: Option<PathBuf>,

    /// Increase log verbosity (-v, -vv)
    #[arg(short, long, global = true, action = ArgAction::Count)]
    pub verbose: u8,

    /// Use canned YouTube/OBS/chat fixtures instead of the network
    #[arg(long, global = true, value_name = "FIXTURE_DIR")]
    pub mock: Option<PathBuf>,

    /// Run the live session without the TUI (commands from --script or stdin)
    #[arg(long)]
    pub no_tui: bool,

    /// Command script for --no-tui, e.g. lines like `+5s checkpoint "Parser"`
    #[arg(long, value_name = "FILE", requires = "no_tui")]
    pub script: Option<PathBuf>,

    /// Series for a new session (slug, short or full name); default: the one used last
    #[arg(long)]
    pub series: Option<String>,

    /// Accept a broadcast that already ended (to finalize after the fact)
    #[arg(long)]
    pub allow_ended: bool,

    /// With --no-tui, keep a new session a draft until a `begin` script line, as the TUI
    /// does until Enter on Home (for tests)
    #[arg(long, hide = true, requires = "no_tui")]
    pub draft: bool,

    /// Run the session for the desktop app: no TUI, commands and the view over the local API
    #[arg(long, hide = true, conflicts_with = "no_tui")]
    pub serve: bool,

    #[command(subcommand)]
    pub command: Option<Command>,
}

#[derive(Debug, Subcommand)]
pub enum Command {
    /// Create the home folder with default config and templates
    Init,
    /// Rename or move the home folder (a bare name renames it in place) and update the
    /// paths that name it: files inside, AFTERCAST_HOME, the PowerShell shell hook
    MoveHome { to: PathBuf },
    /// YouTube OAuth
    Auth {
        #[command(subcommand)]
        action: AuthAction,
    },
    /// Check tools, config, clock and keyring
    Doctor,
    /// Practice with real OBS and overlays: no YouTube broadcast, a demo chat, and overlay
    /// files reload in OBS when saved
    Rehearse,
    /// Record with OBS into a series, with the TUI: nothing is streamed, no YouTube
    Record,
    /// Install the transcriber (Python, faster-whisper, CUDA libraries, model) under <home>/tools with uv
    Setup,
    /// What each part of Aftercast has learnt from: which models are on this computer, how big
    /// they are, and what uses them
    Models {
        #[command(subcommand)]
        action: Option<ModelsAction>,
    },
    /// List sessions: series, status, length and how far the after-stream steps got
    Sessions {
        #[arg(long)]
        series: Option<String>,
        /// From this day on: 2026-11-20, 7d, 2w
        #[arg(long)]
        since: Option<String>,
        #[arg(long)]
        until: Option<String>,
        /// created, live, ended, finalized or posted
        #[arg(long)]
        status: Option<String>,
        /// Include rehearse sessions
        #[arg(long)]
        all: bool,
        #[arg(long)]
        json: bool,
    },
    /// Videos and audio made outside a stream: an episode of a series from your own files
    Project {
        #[command(subcommand)]
        action: ProjectAction,
    },
    /// Series (playlists) of episodes: list, make, switch, prune
    Series {
        #[command(subcommand)]
        action: Option<SeriesAction>,
    },
    /// Move one episode to another series: renumbered and its folder renamed
    Mv {
        /// Folder name, episode number or path
        session: String,
        /// Series slug, short name or full name
        series: String,
    },
    /// Delete one episode's folder from disk (asks first)
    Rm {
        /// Folder name, episode number or path
        session: String,
        /// Do not ask
        #[arg(long, short = 'y')]
        yes: bool,
    },
    /// Search sessions and everything in them (speech, chat, typing, shell, screen text...)
    Find {
        /// What to look for; also series:rdd kind:chat since:2w until:today (docs/search.md)
        query: Vec<String>,
        #[arg(long)]
        series: Option<String>,
        /// From this day on: 2026-11-20, 7d, 2w, today, yesterday
        #[arg(long)]
        since: Option<String>,
        /// Up to this day
        #[arg(long)]
        until: Option<String>,
        /// Only these kinds, comma separated: spoken chat question typed shell screen commit chapter note quest
        #[arg(long, value_delimiter = ',')]
        kind: Vec<String>,
        /// What to search by
        #[arg(long, value_enum, default_value_t = crate::search::Mode::All)]
        mode: crate::search::Mode,
        #[arg(long, default_value_t = 20)]
        limit: usize,
        #[arg(long)]
        json: bool,
    },
    /// Search in a full-screen browser: type, filter, read around a hit
    Browse {
        /// Start with this search
        query: Vec<String>,
    },
    /// Template files, variables, checks and previews (docs/templates.md)
    Template {
        #[command(subcommand)]
        action: TemplateAction,
    },
    /// Run the post-stream pipeline (default: latest session)
    Post {
        session: Option<String>,
        /// Re-run from this stage onward
        #[arg(long, value_name = "STAGE")]
        from: Option<String>,
        /// Run only this stage
        #[arg(long, value_name = "STAGE", conflicts_with = "from")]
        only: Option<String>,
        /// Re-run stages even when their inputs are unchanged
        #[arg(long)]
        force: bool,
        /// Transcription language for this run (en, hi, auto)
        #[arg(long)]
        language: Option<String>,
    },
    /// Render the items of ai/suggestions.json (default: latest session)
    Render {
        session: Option<String>,
        /// Comma-separated suggestion ids, e.g. 001,T01
        #[arg(long, value_delimiter = ',')]
        ids: Vec<String>,
        /// Validate and show the adjusted ranges without rendering
        #[arg(long)]
        dry_run: bool,
        /// Re-render items even when their inputs are unchanged
        #[arg(long)]
        force: bool,
        /// Keystroke overlay (default: render.keys_overlay)
        #[arg(long)]
        keys: Option<KeysMode>,
        /// Captions (default: render.captions)
        #[arg(long)]
        captions: Option<CaptionsMode>,
    },
    /// Words Whisper was unsure of, to check by ear (default: latest session)
    Words {
        session: Option<String>,
        /// Show words with a confidence under this (0 to 1)
        #[arg(long, default_value_t = 0.5)]
        below: f64,
        /// JSON instead of lines
        #[arg(long)]
        json: bool,
    },
    /// A storyboard (ai/storyboard.json) made into the timeline: pictures, sounds and music
    /// found in the library or online, then rendered over the edit
    Board {
        /// Session folder, episode or `latest` (default: latest session)
        #[arg(long, global = true)]
        session: Option<String>,
        #[command(subcommand)]
        action: BoardAction,
    },
    /// Change the clips of the timeline, as the editor does: split, move, add, remove
    Clip {
        /// Session folder, episode or `latest` (default: latest session)
        #[arg(long, global = true)]
        session: Option<String>,
        /// The video whose timeline this is, by the number `clip timelines` shows (default: the
        /// whole video)
        #[arg(long, global = true)]
        timeline: Option<String>,
        #[command(subcommand)]
        action: ClipAction,
    },
    /// Draw shapes and paths, merged as in a design tool: to a picture or onto the timeline
    Shape {
        /// Session folder, episode or `latest` (default: latest session)
        #[arg(long, global = true)]
        session: Option<String>,
        #[command(subcommand)]
        action: ShapeAction,
    },
    /// Clips kept to use again, on any project: list, save, put on, remove
    Favorite {
        /// Session folder, episode or `latest` (default: latest session)
        #[arg(long, global = true)]
        session: Option<String>,
        #[command(subcommand)]
        action: FavoriteAction,
    },
    /// The videos cut from a recording (ai/suggestions.json): look at one, frame its layers,
    /// set how they move, and make a frame of it to look at
    Video {
        /// Session folder, episode or `latest` (default: latest session)
        #[arg(long, global = true)]
        session: Option<String>,
        #[command(subcommand)]
        action: Option<VideoAction>,
    },
    /// The chapters of a stream: list them, add, move, rename or remove one
    Chapter {
        /// Session folder, episode or `latest` (default: latest session)
        #[arg(long, global = true)]
        session: Option<String>,
        #[command(subcommand)]
        action: Option<ChapterAction>,
    },
    /// Edit a project into one file in out/: cuts undo, the source is never touched
    Edit {
        /// Session folder, episode or `latest` (default: latest session)
        #[arg(long, global = true)]
        session: Option<String>,
        #[command(subcommand)]
        action: EditAction,
    },
    /// The exports that wait, of every project: the app makes them, or `jobs run`
    Jobs {
        #[command(subcommand)]
        action: Option<JobsAction>,
    },
    /// Open a project in the app's editor: every line, pause and detection, cut by hand and
    /// heard at once
    Editor {
        /// Project to open: folder, episode or `latest` (default: Home, with all of them)
        session: Option<String>,
    },
    /// Open the desktop app at a place: `editor/ep042/spelling`, `settings/obs`, `live`
    Open {
        /// A place or an aftercast:// link (default: home)
        place: Option<String>,
        /// List the places
        #[arg(long)]
        list: bool,
    },
    /// Render the description; --push uploads it
    Desc {
        session: Option<String>,
        #[arg(long)]
        push: bool,
    },
    /// Cross-session index
    Library {
        #[command(subcommand)]
        action: LibraryAction,
    },
    /// The asset library: pictures, videos, GIFs and sounds to make videos from
    Assets {
        #[command(subcommand)]
        action: AssetsAction,
    },
    /// Animations built as code: a page drawn frame by frame, with sound on its beats
    Motion {
        #[command(subcommand)]
        action: MotionAction,
    },
    /// aftercast's Claude Code skills (edit, clips, motion), installed for every folder
    Skills {
        #[command(subcommand)]
        action: SkillsAction,
    },
    /// Look after OBS until no aftercast is left (started by aftercast itself)
    #[command(hide = true)]
    KeepObs { ours: Option<u32> },
    /// Run the MCP stdio server
    Mcp,
    /// Print the shell integration snippet
    ShellHook { shell: Shell },
    /// The scenes of OBS: list, put on, make, copy, rename, delete, and how they come on
    Scene {
        #[command(subcommand)]
        action: SceneAction,
    },
    /// Make overlays (specs/2026-11-23-overlay-plugins.md)
    Overlay {
        #[command(subcommand)]
        action: OverlayAction,
    },
    /// Install, list and remove overlay plugins
    Plugin {
        #[command(subcommand)]
        action: PluginAction,
    },
}

#[derive(Debug, Subcommand)]
pub enum TemplateAction {
    /// Which template files apply to a series, and where each comes from
    List {
        #[arg(long)]
        series: Option<String>,
    },
    /// Every variable a template can use, with its value
    Vars {
        /// Folder name, episode or path (default: the last session, or the next one when none exists)
        session: Option<String>,
        /// A made-up session instead of a real one
        #[arg(long)]
        sample: bool,
        /// Series of the made-up session (default: the current one)
        #[arg(long)]
        series: Option<String>,
        #[arg(long)]
        json: bool,
    },
    /// Render every template, README, bot command and the title format; list the errors
    Check {
        session: Option<String>,
        #[arg(long)]
        sample: bool,
        #[arg(long)]
        series: Option<String>,
    },
    /// Show what a README renders to (the YouTube description); nothing is saved or pushed
    Preview {
        /// Folder name, episode or path (default: the last session, or the next one when none exists)
        session: Option<String>,
        #[arg(long)]
        sample: bool,
        #[arg(long)]
        series: Option<String>,
        /// Preview this template file instead of the session's README
        #[arg(long, value_name = "PATH")]
        file: Option<std::path::PathBuf>,
        /// Show the markdown instead of the plain description
        #[arg(long)]
        markdown: bool,
        /// Print it instead of opening the pager (also what happens when piped)
        #[arg(long)]
        no_pager: bool,
    },
}

#[derive(Debug, Subcommand)]
pub enum SeriesAction {
    /// List the series (the current one is starred)
    List {
        #[arg(long)]
        json: bool,
    },
    /// Make a series and switch to it
    New {
        name: String,
        /// Short form, e.g. IDD (default: the name's initials)
        #[arg(long)]
        short: Option<String>,
        /// Folder name prefix before the episode number (default: <slug>-ep)
        #[arg(long)]
        prefix: Option<String>,
        /// Do not switch to it
        #[arg(long)]
        keep_current: bool,
    },
    /// Make this the series commands use when none is named
    Use { series: String },
    /// Delete every episode of a series from disk and start its numbering over
    Prune {
        series: String,
        /// Also forget the series itself
        #[arg(long)]
        drop: bool,
        /// Do not ask (for scripts)
        #[arg(long, short = 'y')]
        yes: bool,
    },
}

#[derive(Debug, Subcommand)]
pub enum BoardAction {
    /// Turn a video or sound clip backwards in place, or forwards again
    Reverse { id: String },
    /// The timeline, a line a clip
    Show,
    /// Have a clip play another asset of the library: its times, place and looks stay
    Swap { clip: String, asset: i64 },
    /// The transitions and moves a scene may name
    Transitions,
    /// Find each scene's picture and sounds, and the music, into the timeline
    Fill {
        /// Find every scene again (clips added by hand stay)
        #[arg(long)]
        again: bool,
        /// Only the library: download nothing
        #[arg(long)]
        offline: bool,
        /// Also look for videos online (bigger, slower)
        #[arg(long)]
        videos: bool,
    },
    /// Copy a part of another file or project (its picture and sound) onto this timeline:
    /// how to add an ending, or a moment from another episode
    Paste {
        /// A video or sound file, or a project (folder name, episode or path)
        source: String,
        /// Where the part starts in it: seconds, or 1:02:03 (default: its start)
        #[arg(long)]
        from: Option<String>,
        /// Where it ends (default: its end)
        #[arg(long)]
        to: Option<String>,
        /// Where it goes, in seconds of this recording, or `end` (default)
        #[arg(long)]
        at: Option<String>,
    },
    /// Have the video go on this many seconds after the recording ends (0: end with it)
    Tail { seconds: f64 },
    /// Render the timeline over the edit: --draft for a quick low resolution one
    Render {
        #[arg(long)]
        draft: bool,
    },
}

#[derive(Debug, Subcommand)]
pub enum TimelineAction {
    /// One more, of all the recording
    New {
        title: String,
        /// Upright, for phones
        #[arg(long)]
        upright: bool,
    },
    /// A copy of one: its number, or `full`
    Copy {
        id: String,
        title: Option<String>,
    },
    Rename {
        id: String,
        title: String,
    },
    /// Take one away, to the project's `.trash/`
    Remove {
        id: String,
    },
}

#[derive(Debug, Subcommand)]
pub enum ShapeAction {
    /// How a drawing is written
    Format,
    /// A drawing (a JSON file, or the JSON itself) as a PNG with a clear background
    Make {
        drawing: String,
        #[arg(long)]
        out: PathBuf,
    },
    /// A drawing onto the project's timeline, over the picture
    Add {
        drawing: String,
        /// Second of the video where it comes on
        #[arg(long)]
        at: f64,
        #[arg(long = "for", default_value_t = 5.0)]
        seconds: f64,
        /// A video track (default: the top one)
        #[arg(long)]
        track: Option<String>,
        /// Its middle across the frame, 0 to 1
        #[arg(long, default_value_t = 0.5)]
        x: f64,
        /// Its middle down the frame, 0 to 1
        #[arg(long, default_value_t = 0.5)]
        y: f64,
        #[arg(long, default_value_t = 1.0)]
        scale: f64,
    },
}

#[derive(Debug, Subcommand)]
pub enum FavoriteAction {
    List,
    /// Keep clips of the timeline, by their ids
    Save {
        name: String,
        #[arg(required = true)]
        ids: Vec<String>,
    },
    /// Put a favourite on the timeline
    Add {
        name: String,
        /// Second of the video where it comes on
        #[arg(long)]
        at: f64,
    },
    Remove {
        name: String,
    },
}

/// Rectangles are `x,y,w,h` as fractions (0 to 1) of the picture or of the upright frame,
/// x and y being the top left corner.
#[derive(Debug, Subcommand)]
pub enum VideoAction {
    /// One line per video: its id, kind, length and title
    List,
    /// A video's stretches, and its layers with their keys, in the editor's own terms
    Show { id: String },
    /// Set a layer of an upright video; one that is not there is made (give --cut and --place)
    Layer {
        id: String,
        /// The layer's name: screen, camera
        name: String,
        /// This stretch only (1 is the first), with layers of its own; without it, the video's layers
        #[arg(long)]
        range: Option<usize>,
        /// The part of the picture it shows, as the stretch begins
        #[arg(long)]
        cut: Option<String>,
        /// Where it sits in the upright frame
        #[arg(long)]
        place: Option<String>,
        /// Painted over wherever another layer's cut covers it (for the camera): true or false
        #[arg(long)]
        hide_in_others: Option<bool>,
        /// Seconds over which it appears as the stretch begins
        #[arg(long)]
        fade_in: Option<f64>,
        /// Seconds over which it goes as the stretch ends
        #[arg(long)]
        fade_out: Option<f64>,
        /// Blurred, in pixels of the 1080 wide frame
        #[arg(long)]
        blur: Option<f64>,
        /// Take the layer out
        #[arg(long)]
        remove: bool,
    },
    /// Set a key of a layer: how it is at a moment of the stretch. The layer glides from key to key
    Key {
        id: String,
        /// The layer's name
        layer: String,
        /// When: seconds into the stretch, or a share of it as 40%. 0 is the layer as it begins
        #[arg(long)]
        at: String,
        /// This stretch only (1 is the first), with layers of its own
        #[arg(long)]
        range: Option<usize>,
        /// How close, in percent of the layer as it begins: 100 the same, 200 twice as close
        #[arg(long)]
        zoom: Option<f64>,
        /// The middle of the view across the picture, in percent
        #[arg(long)]
        x: Option<f64>,
        /// The middle of the view down the picture, in percent
        #[arg(long)]
        y: Option<f64>,
        /// The part of the picture then, in place of zoom, x and y
        #[arg(long)]
        cut: Option<String>,
        /// Its place in the upright frame then: it slides or grows there
        #[arg(long)]
        place: Option<String>,
        /// How it comes here from the key before: smooth, linear, in, out, cut
        #[arg(long)]
        ease: Option<String>,
        /// Turned, in degrees
        #[arg(long)]
        turn: Option<f64>,
        /// Darker or lighter: -1 to 1
        #[arg(long, allow_hyphen_values = true)]
        light: Option<f64>,
        /// How much colour: 0 grey, 1 as it is
        #[arg(long)]
        colour: Option<f64>,
        /// Take the key at this moment out
        #[arg(long)]
        remove: bool,
    },
    /// Make the layers fill the upright frame: each the full width, one under another, the cuts
    /// reshaped to their places. A layer hidden in the others keeps its cut
    Fill {
        id: String,
        #[arg(long)]
        range: Option<usize>,
    },
    /// One frame of the video as it will export, as a picture to look at (ai/frames/)
    Frame {
        id: String,
        /// Seconds into the video; left out, a sheet of every stretch's start, middle and end
        #[arg(long)]
        at: Option<f64>,
    },
}

#[derive(Debug, Subcommand)]
pub enum ChapterAction {
    /// One line per chapter: its id, where it starts in the recording and on the video
    List,
    /// A new chapter
    Add {
        /// Where it starts in the recording: seconds, or 1:02:03
        #[arg(long)]
        at: String,
        title: String,
    },
    /// Start a chapter somewhere else
    Move {
        id: String,
        /// Where it starts in the recording: seconds, or 1:02:03
        #[arg(long)]
        at: String,
    },
    Rename {
        id: String,
        title: String,
    },
    Rm {
        id: String,
    },
}

#[derive(Debug, Subcommand)]
pub enum EditAction {
    /// The edit as it stands, one chunk (speech between two pauses) a line: `C12 7:18.0 text`
    Text {
        /// First chunk, e.g. C40
        #[arg(long)]
        from: Option<String>,
        /// Last chunk, e.g. C60
        #[arg(long)]
        to: Option<String>,
    },
    /// Places the speaker started again: cutting each keeps the later take
    Retakes {
        /// JSON instead of lines
        #[arg(long)]
        json: bool,
    },
    /// Words said while thinking (um, like, matlab), where they stand alone
    Fillers {
        /// Cut those that mean nothing for sure
        #[arg(long)]
        cut: bool,
        /// With --cut: the others too
        #[arg(long, requires = "cut")]
        all: bool,
    },
    /// Split the audio at pauses and transcribe each chunk on its own (done on first use)
    Chunks {
        /// Make them again
        #[arg(long)]
        redo: bool,
    },
    /// Split one chunk at its short pauses, for a retake that starts inside it
    Split { chunk: String },
    /// Keep every pause between speech (breath and noise included) at most --max long:
    /// a setting of the edit, applied again at every render
    Silences {
        /// Longest pause kept, in seconds
        #[arg(long, default_value_t = 0.6)]
        max: f64,
        /// Leave the pauses as recorded
        #[arg(long)]
        off: bool,
        /// Play what lies beyond --max this many times faster, where the default drops it
        #[arg(long)]
        speed: Option<f64>,
    },
    /// Measure how loud it is, or say how loud an export is to be: -14 for YouTube, -16 for a
    /// podcast, -23 for television, `off` for as it is
    Loudness {
        #[arg(allow_negative_numbers = true)]
        target: Option<String>,
    },
    /// Put right what is wrong with the voice. Each takes how much, 0 to 1 (0: not at all);
    /// with none of them, what the recording seems to need is said
    Repair(RepairArgs),
    /// Cut ranges: chunks (C12, C12-C14) or times (7:18.0-7:30.9, 438.0-450.9)
    Cut {
        #[arg(required = true)]
        ranges: Vec<String>,
        /// Why, e.g. retake, stumble, off topic (names the piece kept in .trash/)
        #[arg(long)]
        why: String,
    },
    /// Undo the last edit, or edit ID
    Undo { id: Option<u32> },
    /// The edits so far, and the lengths before and after
    Log,
    /// Find words in the lines, captions, titles, markers, names and descriptions
    Find {
        what: String,
        /// Inside other words too
        #[arg(long)]
        part: bool,
    },
    /// Write something else for them, everywhere at once. Words beside them keep their times
    Replace {
        what: String,
        to: String,
        /// Inside other words too
        #[arg(long)]
        part: bool,
        /// Only these: line, caption, title, marker, name, description
        #[arg(long, value_delimiter = ',')]
        only: Vec<String>,
        /// Only say what would change
        #[arg(long)]
        dry: bool,
    },
    /// Find out who says each line, by their voices, on this computer. Once that is known:
    /// who there is, and what is said about them
    Who(WhoArgs),
    /// Put the lines into other languages, for captions: only those not done yet or changed
    Translate {
        /// en, hi, ta and so on; with none, the languages there are
        codes: Vec<String>,
        /// Who does it
        #[arg(long, value_enum, default_value_t = By::Claude)]
        by: By,
        /// Write this line (C12) by hand, with --text
        #[arg(long, requires = "text")]
        line: Option<String>,
        #[arg(long, requires = "line")]
        text: Option<String>,
        /// Take these languages out of the project
        #[arg(long)]
        rm: bool,
    },
    /// Find laughter, applause, music, a door, rain, to write them down as [laughter]
    Sounds {
        /// Write these down: their numbers in the list, or `all`
        #[arg(long, value_delimiter = ',')]
        take: Vec<String>,
        /// Do not offer these again
        #[arg(long, value_delimiter = ',')]
        leave: Vec<String>,
        /// Listen again
        #[arg(long)]
        again: bool,
    },
    /// Render out/ again from the source and the edits; with a preset or a part, export the video
    /// as the app does
    Render(ExportArgs),
    /// What may be wrong before it is exported: black, silence, missing files, titles over the
    /// edge, keys on the screen and more
    Check {
        #[arg(long)]
        json: bool,
        /// Only what is known without looking through the video
        #[arg(long)]
        quick: bool,
        /// Another video of the project that has a timeline of its own
        #[arg(long)]
        video: Option<String>,
        /// This one is meant, by its key in --json: not said again
        #[arg(long, value_name = "KEY")]
        meant: Option<String>,
    },
    /// What an export can be: the presets, and your own (<home>/presets/*.toml)
    Presets,
}

#[derive(Debug, Clone, Subcommand)]
pub enum JobsAction {
    /// Put projects on the list
    Add {
        /// Each by its folder, its episode or `latest`
        #[arg(required = true)]
        projects: Vec<String>,
        /// One of `aftercast edit presets`; several times for several files
        #[arg(long, default_value = "youtube")]
        preset: Vec<String>,
        /// Another video of the project than the whole one, by its number
        #[arg(long)]
        video: Option<String>,
    },
    /// Make them here, one after the other
    Run,
    /// Begin nothing new, or hold one back, by its number
    Pause { id: Option<u64> },
    /// Go on, with one or with all
    Go { id: Option<u64> },
    /// Stop one, or all
    Stop { id: Option<u64> },
    /// Put one in front of another; without another, last
    Move { id: u64, before: Option<u64> },
    /// Take what ended off the list
    Clear,
    /// Switch the computer off when the last one ends; `--no` takes it back
    Off {
        #[arg(long)]
        no: bool,
    },
}

/// An export: what is not said is as the preset has it.
#[derive(Debug, Args, Default)]
pub struct ExportArgs {
    /// One of `aftercast edit presets`, e.g. youtube, send, podcast, prores, wav
    #[arg(long)]
    pub preset: Option<String>,
    /// The video to export, by its number (default: the whole one)
    #[arg(long, value_name = "ID")]
    pub video: Option<String>,
    /// Only from here, in seconds of the video
    #[arg(long, value_name = "SECONDS")]
    pub from: Option<f64>,
    /// Only up to here
    #[arg(long, value_name = "SECONDS")]
    pub to: Option<f64>,
    /// One picture: the frame at --from
    #[arg(long, requires = "from", conflicts_with = "to")]
    pub frame: bool,
    /// The voice and each track as a WAV of its own
    #[arg(long)]
    pub tracks: bool,
    /// The short side in pixels, e.g. 720
    #[arg(long, value_name = "PIXELS")]
    pub size: Option<u32>,
    #[arg(long)]
    pub fps: Option<f64>,
    /// 1 to 51, lower is finer and larger
    #[arg(long)]
    pub quality: Option<u32>,
    /// At most so many kilobits a second
    #[arg(long, value_name = "KBITS")]
    pub rate: Option<u32>,
    #[arg(long)]
    pub title: Option<String>,
    /// Who made it
    #[arg(long)]
    pub maker: Option<String>,
    /// Where: not written unless you say it
    #[arg(long)]
    pub place: Option<String>,
    #[arg(long)]
    pub licence: Option<String>,
    /// Without the chapters in the file
    #[arg(long)]
    pub no_chapters: bool,
    /// With the preset notes: words across the picture, such as Draft
    #[arg(long)]
    pub mark: Option<String>,
    /// Made again even where nothing changed
    #[arg(long)]
    pub again: bool,
    /// Only say how large it will be and how long it takes
    #[arg(long)]
    pub guess: bool,
}

/// Who puts lines into another language.
#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub enum By {
    /// Claude Code on this computer
    Claude,
    /// The model that reads the transcript: the local one, or the one at Groq
    Model,
}

#[derive(Debug, Default, clap::Args)]
pub struct WhoArgs {
    /// How many people there are (found out without)
    #[arg(long)]
    pub people: Option<usize>,
    /// Find out again
    #[arg(long)]
    pub again: bool,
    /// Say who a voice is: 2=Asha. The name somebody else has makes the two one
    #[arg(long, value_name = "N=NAME")]
    pub name: Vec<String>,
    /// Give a line to a voice: C12=2, or C12-C15=2; one past the last is somebody new
    #[arg(long, value_name = "LINES=N")]
    pub line: Vec<String>,
    /// Keep what voice N is like with the series, so that its next recordings know the name.
    /// Ask whoever it is first
    #[arg(long, value_name = "N")]
    pub remember: Option<u32>,
    /// Forget a voice the series knows
    #[arg(long, value_name = "NAME")]
    pub forget: Option<String>,
}

#[derive(Debug, Default, clap::Args)]
pub struct RepairArgs {
    /// The hum of the mains, and what rings above it
    #[arg(long, num_args = 0..=1, default_missing_value = "0.8", value_name = "AMOUNT")]
    pub hum: Option<f64>,
    /// Clicks and pops
    #[arg(long, num_args = 0..=1, default_missing_value = "0.5", value_name = "AMOUNT")]
    pub clicks: Option<f64>,
    /// The crackle of a microphone that was too loud: done, or not with 0
    #[arg(long, num_args = 0..=1, default_missing_value = "0.5", value_name = "AMOUNT")]
    pub crackle: Option<f64>,
    /// A sharp S
    #[arg(long, num_args = 0..=1, default_missing_value = "0.5", value_name = "AMOUNT")]
    pub ess: Option<f64>,
    /// How much of the voice alone is heard, in place of the recording
    #[arg(long, num_args = 0..=1, default_missing_value = "1", value_name = "AMOUNT")]
    pub clean: Option<f64>,
    /// How much of its echo goes (made once, by a model on this computer)
    #[arg(long, num_args = 0..=1, default_missing_value = "1", value_name = "AMOUNT")]
    pub echo: Option<f64>,
    /// As from a studio: noise and room gone (made once, by a program on this computer)
    #[arg(long, num_args = 0..=1, default_missing_value = "0.85", value_name = "AMOUNT")]
    pub studio: Option<f64>,
    /// Fetch the model that --echo or --studio needs
    #[arg(long)]
    pub fetch: bool,
}

#[derive(Debug, Subcommand)]
pub enum ProjectAction {
    /// Make a project as the next episode of a series; `aftercast post` transcribes it
    New {
        /// Video or audio files, in order (more can be added later)
        files: Vec<PathBuf>,
        #[arg(long)]
        title: Option<String>,
        /// Slug, short or full name (default: the current series)
        #[arg(long)]
        series: Option<String>,
        /// Spoken language, e.g. hi or en (default: post.language); kept for every `post`
        #[arg(long)]
        language: Option<String>,
        /// Whisper model for this project, e.g. large-v3 (default: post.whisper_model)
        #[arg(long)]
        whisper_model: Option<String>,
    },
    /// Take a file back out of a project (the file itself stays)
    Drop {
        file: PathBuf,
        /// Folder name, episode or path (default: the last session or project)
        #[arg(long)]
        project: Option<String>,
    },
    /// Add video or audio files to a project
    Add {
        #[arg(required = true)]
        files: Vec<PathBuf>,
        /// Folder name, episode or path (default: the last session or project)
        #[arg(long)]
        project: Option<String>,
    },
}

#[derive(Debug, Subcommand)]
pub enum SceneAction {
    /// Every scene, what it is for and how it comes on (the one that is on is starred)
    List {
        #[arg(long)]
        json: bool,
    },
    /// Put a scene on
    Show { scene: String },
    /// Make an empty scene
    New { name: String },
    /// Make a new scene with everything another has
    Copy { scene: String, name: String },
    /// Give a scene another name; settings that name it follow
    Rename { scene: String, name: String },
    /// Delete a scene from OBS. This cannot be undone
    Delete {
        scene: String,
        /// The scene that takes over what this one is for (the break, privacy, ...)
        #[arg(long)]
        instead: Option<String>,
        /// Do not ask
        #[arg(long, short = 'y')]
        yes: bool,
    },
    /// How scenes come on: `scene transition Fade --ms 300`, or `--scene BRB` for that one only
    Transition {
        /// One of OBS's transitions (default: list them)
        name: Option<String>,
        /// How long it takes, in milliseconds (50 to 20000)
        #[arg(long, value_parser = clap::value_parser!(u32).range(50..=20_000))]
        ms: Option<u32>,
        /// Only for this scene
        #[arg(long)]
        scene: Option<String>,
        /// The scene comes on as all the others again
        #[arg(long, requires = "scene", conflicts_with_all = ["name", "ms"])]
        same: bool,
    },
    /// Studio mode: what you change in the scene that is on waits until you put it on again
    Studio {
        /// on or off (default: say which it is)
        #[arg(value_parser = ["on", "off"])]
        to: Option<String>,
    },
    /// Save what a scene or a source shows now as a PNG
    Picture {
        /// The file to write
        file: PathBuf,
        /// A scene or a source (default: the scene that is on)
        #[arg(long)]
        of: Option<String>,
    },
    /// Open a window with nothing but the picture, or fill a screen with it. Esc closes it
    Project {
        /// A scene or a source (default: what viewers see)
        of: Option<String>,
        /// The screen it fills, by its number (`--screens` lists them; default: a window)
        #[arg(long)]
        screen: Option<u32>,
        /// List the screens
        #[arg(long)]
        screens: bool,
    },
    /// Go to another scene collection of OBS. Not while it streams or records
    Collection {
        /// Its name (default: list them)
        name: Option<String>,
        /// Make it, with one empty scene
        #[arg(long, requires = "name")]
        new: bool,
    },
}

#[derive(Debug, Subcommand)]
pub enum OverlayAction {
    /// Open the overlays in the desktop app
    Edit,
    /// Create a new overlay project, ready for `plugin add`
    New {
        /// The overlay's id: 1 to 32 of a-z 0-9 - _
        id: String,
        /// plain: HTML, CSS and JS with no build; svelte: Svelte 5 and Vite
        #[arg(long, value_enum, default_value_t = Template::Plain)]
        template: Template,
        /// Where to create it (default: ./<id>)
        #[arg(long, value_name = "PATH")]
        dir: Option<PathBuf>,
        /// The name shown in the editor (default: the id as words)
        #[arg(long)]
        name: Option<String>,
    },
}

#[derive(Debug, Subcommand)]
pub enum PluginAction {
    /// Install an overlay from a folder, a .zip file or a git URL
    Add {
        source: String,
        /// Do not ask
        #[arg(long, short = 'y')]
        yes: bool,
        /// Use the folder in place instead of copying it (for developing a plugin)
        #[arg(long)]
        link: bool,
        /// Refuse a package that is not signed by a trusted key
        #[arg(long)]
        require_signed: bool,
    },
    /// Search the registries in [plugin_registry]
    Search { query: Option<String> },
    /// Make a signing key for packages (the secret stays in <home>/state/plugin-keys)
    Keygen { name: String },
    /// Zip a plugin folder for sharing; --sign adds a signature file next to it
    Pack {
        dir: PathBuf,
        /// A key made with `plugin keygen`
        #[arg(long)]
        sign: Option<String>,
        /// The zip to write (default: <id>-<version>.zip next to the folder)
        #[arg(long)]
        out: Option<PathBuf>,
    },
    /// List installed plugins
    List,
    /// Remove a plugin and its settings
    Remove {
        id: String,
        /// Do not ask
        #[arg(long, short = 'y')]
        yes: bool,
    },
    /// Check a plugin folder's manifest without installing
    Check { path: PathBuf },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum Template {
    Plain,
    Svelte,
}

#[derive(Debug, Subcommand)]
pub enum AuthAction {
    Login,
    Status,
    Logout,
    /// Store the obs-websocket password (read from stdin) in the OS keyring
    Obs,
}

#[derive(Debug, Subcommand)]
pub enum LibraryAction {
    /// Index every session again from its files
    Rebuild,
    /// Make vectors of the transcripts that have none, for `find --mode meaning` (needs `aftercast setup`)
    Embed {
        /// Only this session
        #[arg(long)]
        session: Option<String>,
        /// Redo sessions that already have vectors
        #[arg(long)]
        force: bool,
    },
    /// Search the transcripts of all sessions
    Search {
        query: String,
        /// Only this session
        #[arg(long)]
        session: Option<String>,
        #[arg(long, default_value_t = 20)]
        limit: usize,
    },
}

#[derive(Debug, Subcommand)]
pub enum MotionAction {
    /// Start an animation in a folder: a starter page and the kit; with --project, the
    /// project's voice and its words, timed to the edited file
    New {
        dir: PathBuf,
        /// A project whose edited voice the animation is timed to
        #[arg(long)]
        project: Option<String>,
        /// Only this stretch of the edited voice, in seconds (e.g. 12.5)
        #[arg(long)]
        from: Option<f64>,
        #[arg(long)]
        to: Option<f64>,
        /// A Blender scene (scene.py) in place of a page, for `motion blender`
        #[arg(long)]
        blender: bool,
    },
    /// Render the folder's scene.py in Blender, on the GPU, to a video in out/
    Blender {
        dir: PathBuf,
        /// Half size, few samples: to check the moves
        #[arg(long)]
        draft: bool,
        /// Only these frames (frame numbers), as PNGs in out/stills
        #[arg(long = "still")]
        stills: Vec<u32>,
        /// Sound to lay under it (default: voice.m4a and out/sound.wav when there)
        #[arg(long)]
        audio: Vec<PathBuf>,
        #[arg(long)]
        silent: bool,
    },
    /// Frames at these seconds, as JPEGs in out/stills
    Still {
        page: PathBuf,
        times: Vec<f64>,
        #[arg(long, default_value_t = 1.0)]
        scale: f64,
        /// The real GPU (WebGL and 3D pages need it)
        #[arg(long)]
        gpu: bool,
    },
    /// Labelled frames spread over the animation in one picture: look at this first
    Sheet {
        page: PathBuf,
        #[arg(short = 'n', long, default_value_t = 12)]
        count: usize,
        /// A stretch, like 2.5..4
        #[arg(long)]
        range: Option<String>,
        #[arg(long)]
        gpu: bool,
    },
    /// The storyboard (storyboard.json beside the page) drawn as numbered panels
    Board {
        page: PathBuf,
        #[arg(long)]
        gpu: bool,
    },
    /// The page's beats, from window.EVENTS
    Events { page: PathBuf },
    /// Render to a video (MP4, or ProRes 4444 with --alpha)
    Render {
        page: PathBuf,
        #[arg(short, long)]
        out: Option<PathBuf>,
        #[arg(long, default_value_t = 25)]
        fps: u32,
        /// 2 draws 4K from a 1080p page
        #[arg(long, default_value_t = 1.0)]
        scale: f64,
        /// Half size, to check timing
        #[arg(long)]
        draft: bool,
        /// A stretch, like 2.5..4
        #[arg(long)]
        range: Option<String>,
        /// A transparent .mov to lay over footage
        #[arg(long)]
        alpha: bool,
        /// Sound to put under it; default: the voice and out/sound.wav when there
        #[arg(long)]
        audio: Vec<PathBuf>,
        /// No sound at all
        #[arg(long)]
        silent: bool,
        #[arg(long)]
        gpu: bool,
    },
    /// Sound design: put sounds on the page's beats (cues.json beside the page) into out/sound.wav
    Mix {
        page: PathBuf,
        /// Snap beats to a posterised page's poses a second (12 or 8)
        #[arg(long, default_value_t = 0.0)]
        quant: f64,
        #[arg(long, default_value_t = 0.0)]
        gain: f64,
    },
    /// A small kit of sounds made from nothing, into a folder
    Synth { dir: PathBuf },
    /// Loudness, true peak and silences of a sound or video
    Loudness { file: PathBuf },
    /// An illustration's flat background made clear (a PNG beside it), for puppets and layers
    Cutout {
        image: PathBuf,
        /// Also clear enclosed patches of the background colour
        #[arg(long)]
        pockets: bool,
        /// How far from the background colour still counts as it (0 to 255)
        #[arg(long, default_value_t = 24)]
        tolerance: u8,
    },
    /// The picture with a labelled pixel grid, to read pin and point places off
    Grid { image: PathBuf },
    /// Follow points through a clip; writes <clip>.track.js for M.follow
    Track {
        video: PathBuf,
        /// x,y in the first frame's pixels; give 4 (corners, clockwise from top left) to pin a picture
        #[arg(long = "point", required = true)]
        points: Vec<String>,
        /// The name the page asks M.follow for (default: the clip's name)
        #[arg(long)]
        name: Option<String>,
    },
    /// Cut a person out of a picture or a video (a PNG, or a .mov with transparency)
    Matte {
        input: PathBuf,
        #[arg(short, long)]
        out: Option<PathBuf>,
    },
}

#[derive(Debug, Args)]
pub struct MixArgs {
    /// How loud, in dB: 0 as it is
    #[arg(long, allow_negative_numbers = true)]
    pub level: Option<f64>,
    /// Between the speakers: -1 left, 0 the middle, 1 right
    #[arg(long, allow_negative_numbers = true)]
    pub pan: Option<f64>,
    /// Bands as hertz:dB:narrow, "cut=80 low=200:-3 two=3000:2:1.5" (cut, low, one, two, three,
    /// high); empty for none
    #[arg(long)]
    pub tone: Option<String>,
    /// How even quiet and loud are: 0 as it is, 1 the most
    #[arg(long)]
    pub even: Option<f64>,
    /// Which side is heard: left or right in both ears, or swapped
    #[arg(long, value_parser = ["left", "right", "swap"])]
    pub sides: Option<String>,
    /// How wide: 0 one point in the middle, 1 as it is, 2 the widest
    #[arg(long)]
    pub width: Option<f64>,
    /// Where it is heard, and how much: hall, church, room, phone, radio, next-door; "hall:0.5";
    /// empty for none
    #[arg(long = "in", value_name = "PLACE")]
    pub place: Option<String>,
    /// Echoes, and seconds between them: "0.4" or "0.4:0.25"; 0 for none
    #[arg(long)]
    pub echo: Option<String>,
    /// Several voices for one: 0 none, 1 the most
    #[arg(long)]
    pub chorus: Option<f64>,
    /// Coarse, as from an old machine: 0 not, 1 the most
    #[arg(long)]
    pub crush: Option<f64>,
    /// Silence it
    #[arg(long)]
    pub off: bool,
    /// Have it heard again
    #[arg(long, conflicts_with = "off")]
    pub on: bool,
}

#[derive(Debug, Subcommand)]
pub enum AssetsAction {
    /// Put a folder's files in the library (they stay where they are); its folders are branches
    Add { folder: PathBuf },
    /// Download from a free source into <home>/library/assets/<branch>
    Fetch {
        #[arg(value_enum)]
        source: crate::fetch::Source,
        /// What to look for; each query is its own branch (`branch: query` names it)
        queries: Vec<String>,
        /// A file of queries, one a line
        #[arg(long)]
        file: Option<PathBuf>,
        /// New files a query
        #[arg(long, default_value_t = 20)]
        count: usize,
        /// Put the query branches under this one
        #[arg(long)]
        branch: Option<String>,
        /// Stop when the downloads take this much
        #[arg(long, default_value_t = 40.0)]
        budget_gb: f64,
    },
    /// Make new files findable: probe, scenes, thumbnails, picture vectors, captions (resumes)
    Process {
        /// Leave captions for later
        #[arg(long)]
        no_captions: bool,
    },
    /// Find assets by what they show; give every scene's query at once (the model loads once)
    Find {
        queries: Vec<String>,
        /// video, image, gif or audio (repeat for several)
        #[arg(long)]
        kind: Vec<String>,
        /// Only under this branch (repeat for several)
        #[arg(long)]
        branch: Vec<String>,
        /// Seconds at least
        #[arg(long)]
        min: Option<f64>,
        /// Seconds at most
        #[arg(long)]
        max: Option<f64>,
        /// Only licenses that ask for no credit
        #[arg(long)]
        free: bool,
        #[arg(long, default_value_t = 8)]
        top: usize,
        /// Only in the branches this project has (set in the editor's Library tab)
        #[arg(long)]
        project: Option<String>,
    },
    /// Branches and how many assets each holds
    Branches,
    /// One asset in full: file, thumbnail, license and credit
    Show { id: String },
    /// Delete an asset: a scene from the catalog, a whole file to the library's .trash
    Rm { id: String },
    /// Find the same video, picture or sound twice (by what is in it, whatever its name), and
    /// videos and pictures too small to use; with --delete, move them to the library's .trash
    Clean {
        /// Smallest side, in pixels, a video or picture needs to be kept
        #[arg(long, default_value_t = 360)]
        min: i64,
        /// Move what is found to .trash (empty it by hand when sure)
        #[arg(long)]
        delete: bool,
        /// Every file of this kind instead (video, image, gif, audio), whatever its quality
        #[arg(long)]
        kind: Option<String>,
    },
    /// Open the library in the app
    View,
    /// Store a site's API key (read from stdin) in the OS keyring
    Key {
        #[arg(value_enum)]
        site: KeySite,
    },
}

#[derive(Debug, Clone, Copy, ValueEnum)]
pub enum KeySite {
    Pexels,
    Pixabay,
    Freesound,
    Giphy,
}

impl KeySite {
    /// Its keyring entry (service `aftercast`).
    pub fn entry(self) -> &'static str {
        match self {
            Self::Pexels => "assets/pexels",
            Self::Pixabay => "assets/pixabay",
            Self::Freesound => "assets/freesound",
            Self::Giphy => "assets/giphy",
        }
    }
}

#[derive(Debug, Clone, Copy, ValueEnum)]
pub enum KeysMode {
    Burn,
    Alpha,
    None,
}

#[derive(Debug, Clone, Copy, ValueEnum)]
pub enum CaptionsMode {
    Burn,
    Srt,
    None,
}

#[derive(Debug, Clone, Copy, ValueEnum)]
pub enum Shell {
    Pwsh,
    Bash,
    Zsh,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cli_definition_is_valid() {
        use clap::CommandFactory;
        Cli::command().debug_assert();
    }

    #[test]
    fn link_and_subcommands_parse() {
        let cli = Cli::parse_from(["aftercast", "https://youtu.be/abcdefghijk"]);
        assert!(cli.command.is_none());
        let cli = Cli::parse_from(["aftercast", "render", "ep042", "--ids", "001,T01"]);
        assert!(matches!(cli.command, Some(Command::Render { ids, .. }) if ids == ["001", "T01"]));
        for args in [["init", "--home", "X"], ["--home", "X", "init"]] {
            let cli = Cli::parse_from(std::iter::once("aftercast").chain(args));
            assert!(matches!(cli.command, Some(Command::Init)));
            assert_eq!(cli.home, Some(PathBuf::from("X")));
        }
    }
}

#[derive(Debug, Subcommand)]
pub enum SkillsAction {
    /// Install them all into Claude Code's skills folder (~/.claude/skills); run again to update
    Install {
        /// Replace a folder of the same name that aftercast did not write
        #[arg(long)]
        force: bool,
    },
    /// Which are installed, and whether they are up to date
    List,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum ToEditor {
    /// Premiere Pro from 25.6, DaVinci Resolve, and Aftercast itself
    Otio,
    /// Final Cut Pro and DaVinci Resolve: with levels, places and fades
    Fcpxml,
    /// Nearly everything: cuts and dissolves, a list for each track
    Edl,
}

/// Times are of the edit, as it is watched: seconds, or 1:02:03.
#[derive(Debug, Subcommand)]
pub enum ClipAction {
    /// The timeline for another editor: a folder with its file, its media and a list of what
    /// does not go along. Or one of theirs taken in
    Exchange {
        /// What the other editor reads
        #[arg(long, value_enum, conflicts_with = "from")]
        to: Option<ToEditor>,
        /// An .otio file, in place of the timeline there is
        #[arg(long, value_name = "FILE")]
        from: Option<PathBuf>,
    },
    /// The tracks and their clips, with the ids the others take
    List,
    /// Take clips off
    #[command(alias = "rm")]
    Remove {
        #[arg(required = true)]
        ids: Vec<String>,
        /// Pull what follows on the track into the gap
        #[arg(long)]
        close: bool,
    },
    /// Cut clips in two
    Split {
        #[arg(required = true)]
        ids: Vec<String>,
        #[arg(long)]
        at: String,
    },
    /// Take away what clips have before or after a moment and close the gap; with no clip
    /// named, what you say there is cut, from the start of the line or to its end
    Trim {
        ids: Vec<String>,
        #[arg(long, conflicts_with = "end_at", required_unless_present = "end_at")]
        start_at: Option<String>,
        #[arg(long)]
        end_at: Option<String>,
    },
    /// Move a clip's end (or start): what comes later comes along
    Ripple {
        id: String,
        #[arg(long, conflicts_with = "start", required_unless_present = "start")]
        end: Option<String>,
        #[arg(long)]
        start: Option<String>,
    },
    /// Move the cut at a clip's end: one gives what the other takes
    Roll {
        id: String,
        /// Seconds, minus for earlier
        #[arg(long, allow_hyphen_values = true)]
        by: f64,
        /// The cut at its start
        #[arg(long)]
        start: bool,
    },
    /// Join a picture and its sound, so they are moved and trimmed as one
    Link {
        #[arg(required = true)]
        ids: Vec<String>,
        /// Let them go
        #[arg(long)]
        apart: bool,
    },
    /// Let a clip's sound come in before its picture, or after it
    Lead {
        id: String,
        /// Seconds before the picture, minus for after it
        #[arg(long, allow_hyphen_values = true)]
        sound: f64,
    },
    /// Bring a clip's sound back in step with its picture
    Step {
        id: String,
        /// Leave it where it is and play another part of it
        #[arg(long)]
        slip: bool,
    },
    /// Let a sound cross the one before it on its track
    Cross {
        id: String,
        /// Seconds
        #[arg(long)]
        len: f64,
    },
    /// Show another part of a clip's source in the same place
    Slip {
        id: String,
        #[arg(long, allow_hyphen_values = true)]
        by: f64,
    },
    /// Move a clip between its neighbours, which give and take
    Slide {
        id: String,
        #[arg(long, allow_hyphen_values = true)]
        by: f64,
    },
    /// Close the gaps of a track
    CloseGaps {
        track: String,
        #[arg(long, default_value = "0")]
        from: String,
        #[arg(long)]
        to: Option<String>,
    },
    /// Put clips on once more, after themselves
    Duplicate {
        #[arg(required = true)]
        ids: Vec<String>,
    },
    /// Move clips as one from here on
    Group {
        #[arg(required = true)]
        ids: Vec<String>,
        /// Each alone again
        #[arg(long)]
        apart: bool,
    },
    /// Put something on: a file (imports/x.mp4), an asset (a123) or words (--text)
    Add {
        what: String,
        #[arg(long, default_value = "0")]
        at: String,
        /// The track it goes on (default: the one for its kind)
        #[arg(long)]
        track: Option<String>,
        /// `what` is the words of a title
        #[arg(long)]
        text: bool,
    },
    /// Put something in at a moment: what follows on its tracks makes room
    Insert {
        what: String,
        #[arg(long)]
        at: String,
        #[arg(long)]
        track: Option<String>,
        #[arg(long)]
        text: bool,
        /// The voice waits until it is over
        #[arg(long)]
        voice: bool,
    },
    /// Put something over what is there, which gives way
    Overwrite {
        what: String,
        #[arg(long)]
        at: String,
        #[arg(long)]
        track: Option<String>,
        #[arg(long)]
        text: bool,
    },
    /// Take a stretch out and leave the hole (default: from in to out)
    Lift {
        #[arg(long)]
        from: Option<String>,
        #[arg(long)]
        to: Option<String>,
        /// Leave what you say as it is
        #[arg(long)]
        pictures: bool,
    },
    /// Take a stretch out and close the hole (default: from in to out)
    Extract {
        #[arg(long)]
        from: Option<String>,
        #[arg(long)]
        to: Option<String>,
        /// Leave what you say as it is
        #[arg(long)]
        pictures: bool,
    },
    /// Make the voice wait at a moment
    Wait {
        #[arg(long)]
        at: String,
        /// Seconds
        #[arg(long, default_value_t = 2.0)]
        len: f64,
        /// It waits there no more
        #[arg(long)]
        none: bool,
    },
    /// Set in and out; one left out is taken away
    Marks {
        #[arg(long = "in")]
        from: Option<String>,
        #[arg(long = "out")]
        to: Option<String>,
    },
    /// Leave a note at a moment, or change or remove one (--id)
    Marker {
        words: Option<String>,
        #[arg(long, required_unless_present = "id")]
        at: Option<String>,
        /// The clip it stays on
        #[arg(long)]
        on: Option<String>,
        #[arg(long)]
        id: Option<String>,
        /// yellow, blue, green or pink
        #[arg(long)]
        colour: Option<String>,
        /// Seconds it goes on for
        #[arg(long)]
        len: Option<f64>,
        #[arg(long)]
        remove: bool,
    },
    /// The timelines of the project: the whole video, and its shorts and other videos
    Timelines {
        #[command(subcommand)]
        action: Option<TimelineAction>,
    },
    /// Put sound tracks in a group, with a level and a chain of its own over theirs
    Bus {
        /// Tracks, by the ids `list` shows
        #[arg(required = true)]
        tracks: Vec<String>,
        /// The group, or a track of it (default: a new one)
        #[arg(long)]
        to: Option<String>,
        /// Take them out of theirs
        #[arg(long, conflicts_with = "to")]
        out: bool,
    },
    /// Make a song as long as it is wanted: cut where it goes on alike, with its real ending
    Fit {
        id: String,
        /// How long it is to be, in seconds or as 1:35
        #[arg(long)]
        to: String,
        /// Another way to do it: 1 to 3
        #[arg(long, default_value_t = 1)]
        nth: usize,
    },
    /// Put pictures one after the other on the beats of the music under them
    Beats {
        #[arg(required = true)]
        ids: Vec<String>,
        /// On every second beat
        #[arg(long)]
        second: bool,
        /// On every bar
        #[arg(long)]
        bar: bool,
    },
    /// How every clip of a track comes in after the one before it
    Ways {
        /// The way and how long, e.g. `dissolve 0.4` or `wipe-left 0.6 soft=0.3 ease=out`;
        /// several with a comma between them go in turn. `cut` takes them away
        #[arg(required = true)]
        way: Vec<String>,
        #[arg(long, default_value = "v1")]
        track: String,
    },
    /// Take a clip out of its row and put it in elsewhere; nothing is left open
    Move {
        id: String,
        /// The clip it is to stand in front of (default: to the end)
        #[arg(long)]
        before: Option<String>,
    },
    /// The recording's picture closer at every other cut
    Closer {
        /// How close, e.g. 1.12
        #[arg(required_unless_present = "off")]
        size: Option<f64>,
        #[arg(long)]
        off: bool,
    },
    /// The files the project uses, and how often
    Files {
        /// Only those on no track
        #[arg(long)]
        unused: bool,
    },
    /// Put a part of a file in: three of the four marks are enough
    Put {
        /// An asset (a123) or a file
        what: String,
        /// Where the part begins in the file
        #[arg(long)]
        start_at: Option<String>,
        /// Where it ends in the file
        #[arg(long)]
        end_at: Option<String>,
        /// Where it begins in the video
        #[arg(long)]
        from: Option<String>,
        /// Where it ends in the video
        #[arg(long)]
        to: Option<String>,
        #[arg(long)]
        track: Option<String>,
        /// With all four marks: play it in the time there is, not as long as fits
        #[arg(long)]
        speed: bool,
        /// What follows makes room, else what is there gives way
        #[arg(long)]
        push: bool,
        /// Your voice waits for it
        #[arg(long, requires = "push")]
        voice: bool,
    },
    /// Find the cuts in what a clip plays, as markers on it
    Scenes {
        id: String,
        /// Cut it there
        #[arg(long)]
        cut: bool,
        /// How sure to be: 10, higher for fewer
        #[arg(long)]
        sure: Option<f64>,
    },
    /// Play something else in a clip's place, all else as it is: an asset (a123) or a file
    Replace {
        id: String,
        what: String,
        /// The second of it to begin with
        #[arg(long, conflicts_with = "by_sound")]
        from: Option<String>,
        /// Begin where it sounds as what is there does
        #[arg(long)]
        by_sound: bool,
        /// Play one that is too short slower, so that it fills the time
        #[arg(long)]
        slow: bool,
    },
    /// Play clips faster or slower: 100 is as they were made
    Speed {
        #[arg(required = true)]
        ids: Vec<String>,
        /// Per cent
        #[arg(long)]
        percent: f64,
        /// The clips stay as long as they are and play more or less of their file
        #[arg(long)]
        keep_length: bool,
        /// Let the voice go up and down with the speed
        #[arg(long, conflicts_with = "voice")]
        tape: bool,
        /// Keep the voice as high as it is
        #[arg(long)]
        voice: bool,
    },
    /// Let a clip stand still on the picture seen at a moment
    Freeze {
        id: String,
        #[arg(long)]
        at: String,
        /// Seconds
        #[arg(long, default_value_t = 2.0)]
        len: f64,
        /// Your voice waits while it stands
        #[arg(long)]
        voice: bool,
    },
    /// The captions and how quick each is to read. They are made from the words until they are
    /// clips, which can be moved, split and written anew
    Captions {
        /// Make clips of them
        #[arg(long)]
        from_words: bool,
        /// One more track of them in a language `edit translate` made, e.g. hi. They are clips already
        #[arg(long, value_name = "CODE")]
        lang: Option<String>,
        /// One more track of them, with the words written out, for another language
        #[arg(long, conflicts_with = "from_words")]
        another: bool,
        /// Take the clips away: the words make them again
        #[arg(long, conflicts_with_all = ["from_words", "another"])]
        off: bool,
    },
    /// Make one caption of some beside each other, or of one and the next
    Join {
        #[arg(required = true)]
        ids: Vec<String>,
    },
    /// Keep captions on longer, as far as the next one leaves room
    Hold {
        #[arg(required = true)]
        ids: Vec<String>,
        /// Seconds
        #[arg(long = "for")]
        len: f64,
    },
    /// Have captions say what is said again, when it is said
    ToLine {
        #[arg(required = true)]
        ids: Vec<String>,
    },
    /// Join cuts again where one file goes on through them: before these clips, or all
    Rejoin { ids: Vec<String> },
    /// Give other clips some of what one has
    PasteSome {
        from: String,
        #[arg(required = true)]
        to: Vec<String>,
        #[arg(long)]
        place: bool,
        #[arg(long)]
        crop: bool,
        #[arg(long)]
        colours: bool,
        #[arg(long)]
        speed: bool,
        #[arg(long)]
        sound: bool,
        #[arg(long)]
        fades: bool,
        #[arg(long)]
        movement: bool,
        #[arg(long)]
        transitions: bool,
    },
    /// Set fields of a clip as they are in ai/timeline.json: opacity=0.5 into=dissolve (empty: taken away)
    Set {
        id: String,
        #[arg(required = true)]
        fields: Vec<String>,
    },
    /// How a track sounds (--level -12 --pan 0.2 --even 0.5), or its fields: off=true name=Names.
    /// Also of a clip, of `voice` and of the `whole` mix
    Track {
        id: String,
        fields: Vec<String>,
        #[command(flatten)]
        mix: MixArgs,
    },
    /// Draw how loud a sound is over time: dB at seconds into the clip, even between them
    Gain {
        id: String,
        /// A point, like 2=-18; give it again for each
        #[arg(long, value_name = "SECONDS=DB", allow_hyphen_values = true)]
        at: Vec<String>,
        /// Take the line away: as loud as the clip is set
        #[arg(long, conflicts_with = "at")]
        off: bool,
    },
    /// Any change, as JSON: {"do":"split","ids":["c1"],"at":12.5}
    Do { json: String },
}

#[derive(Debug, Subcommand)]
pub enum ModelsAction {
    /// The list: what is here, and what would be fetched
    List,
    /// Fetch one
    Get { id: String },
    /// Take one off this computer; it is fetched again when something needs it
    Remove { id: String },
}
