<p align="center"><img src="assets/logo/logo.svg" alt="aftercast" width="84"></p>

<h1 align="center">aftercast</h1>

<p align="center">
A terminal companion for live coding streams on YouTube.<br>
It runs your stream, records everything with exact timestamps, and turns the recording into clips and topic videos.
</p>

<p align="center">
<a href="LICENSE-MIT"><img alt="license" src="https://img.shields.io/badge/license-MIT%20or%20Apache--2.0-blue"></a>
<img alt="rust" src="https://img.shields.io/badge/rust-1.94%2B-orange">
<img alt="platform" src="https://img.shields.io/badge/platform-Windows%2011-informational">
<a href="https://github.com/sponsors/DilicalFlame"><img alt="sponsor" src="https://img.shields.io/badge/sponsor-%E2%99%A5-ea4aaa"></a>
</p>

<p align="center">
<a href="https://github.com/DilicalFlame/aftercast/wiki">Docs</a> ·
<a href="#install">Install</a> ·
<a href="#tour">Tour</a> ·
<a href="docs/plugins/README.md">Plugins</a> ·
<a href="https://github.com/sponsors/DilicalFlame">Sponsor</a>
</p>

| The TUI while live | The stream page (rehearse) |
|---|---|
| ![TUI while live](assets/readme/live-tui.png) | ![Stream page with overlays and facecam](assets/readme/live-web.png) |

<!-- demo video goes here after the first real stream -->

Built for *Insomnia Driven Development*, a daily coding stream. Every screenshot on this page comes from `aftercast rehearse`, a full session with a simulated YouTube broadcast.

## What you get

| | |
|---|---|
| **YouTube** | Description and chapters rendered from a README you edit during the stream, pushed on demand. Chat read over the streaming API with a quota budget. Latency measurement so a mod's `!chapter` lands where the viewer saw it |
| **OBS** | Scene control (starting, code, BRB, privacy, ending), pre-flight checks, mixer and source switches on the Home screen, recording into the session folder, global hotkeys, a facecam that steps aside when the pointer nears it |
| **Overlays** | Nine built in (now, question, toast, BRB, latency, chapters, keys, captions, starting), a status bar they can dock into, and a Super Chat alert with five animated skins. Five looks for every overlay: Neovim, Clean, Broadcast, Glass, Minimal |
| **Scene editor** | A design tool on the rehearse page: frames you drag, scale and rotate, snapping, guides, grid, layers per OBS scene, folders, a virtual scene that shows every overlay, and live edits of OBS itself (show, hide, restack, add Browser sources) |
| **Chat bot** | `!q` questions into an Inbox, Super Chats and memberships pinned until handled, mod commands for chapters and marks, your own `!commands` |
| **Plugins** | Any overlay is a plugin. Scaffold one, install from a folder, zip, git URL or registry, sign and pack it. It gets its own settings form in the editor |
| **Capture** | Keystrokes and shell commands recorded for later, with secrets and passwords filtered out and a privacy mode that stops it all |
| **After the stream** | One command makes a transcript, screen text, activity timeline, commits, frames and a digest. Claude reads it over MCP and writes clip suggestions. One more command renders them |

## Tour

### Before you go live

| Home, columns layout | Home, tabs layout |
|---|---|
| ![Home columns](assets/readme/home-columns.png) | ![Home tabs](assets/readme/home-tabs.png) |
| **Starting soon (TUI)** | **Starting soon (viewer page)** |
| ![Starting soon TUI](assets/readme/starting-tui.png) | ![Starting soon web](assets/readme/starting-web.png) |

Home is the pre-flight page: every check with its fix, a live mixer and the sources of each scene. Nothing lasting happens until you press Start.

### During the stream

| Inbox with a question (TUI) | The question on stream |
|---|---|
| ![Question TUI](assets/readme/question-tui.png) | ![Question web](assets/readme/question-web.png) |
| **Super Chat alert** | **Same alert in the editor** |
| ![Super Chat alert](assets/readme/superchat-web.png) | ![Alert in editor](assets/readme/editor-alert.png) |
| **Be right back** | **BRB in the editor** |
| ![BRB](assets/readme/brb-web.png) | ![BRB in editor](assets/readme/editor-brb.png) |
| **Adding a chapter** | **Settings page** |
| ![Add a chapter](assets/readme/chapter.png) | ![Settings](assets/readme/settings.png) |

### The session README and the palette

| Description preview before pushing | Editing the README in Neovim |
|---|---|
| ![Description preview](assets/readme/description-preview.png) | ![README in Neovim](assets/readme/readme-edit.png) |
| **Help** | **`:end` with a countdown** |
| ![Help](assets/readme/help.png) | ![End command](assets/readme/end-command.png) |

### Ending

| Ending screen (TUI) | Ending screen (viewer page) |
|---|---|
| ![Ending TUI](assets/readme/ending-tui.png) | ![Ending web](assets/readme/ending-web.png) |

### The scene editor

| Skins for every overlay | Virtual scene with every overlay |
|---|---|
| ![Editor skins](assets/readme/editor-skins.png) | ![Virtual scene](assets/readme/editor-virtual.png) |
| **Grid, guides and snapping** | **Status bar docking** |
| ![Editor grid](assets/readme/editor-grid.png) | ![Status bar](assets/readme/editor-statusbar.png) |

## Install

Needs Rust (stable, via [rustup](https://rustup.rs)), Windows Terminal with PowerShell 7 and OBS 30.2 or newer.

```powershell
git clone https://github.com/DilicalFlame/aftercast
cd aftercast
cargo install --path crates/aftercast

aftercast init --home P:\Streams       # then: setx AFTERCAST_HOME P:\Streams
aftercast move-home Aftercast          # later: rename it; paths inside, AFTERCAST_HOME and the shell hook follow
aftercast doctor                       # config, tools, clock, keyring, OBS
aftercast rehearse                     # try everything without going live
aftercast https://www.youtube.com/live/VIDEO_ID
aftercast                              # asks: start a livestream or create a project, and in which series
```

YouTube access needs a Google Cloud OAuth client of your own, created once (about ten minutes), and OBS needs its WebSocket server on. Both are walked through in the wiki: [Setup](https://github.com/DilicalFlame/aftercast/wiki/Setup). Sign-in shows a "Google hasn't verified this app" warning. That is expected for your own project, and [troubleshooting](https://github.com/DilicalFlame/aftercast/wiki/Setup#troubleshooting-sign-in) covers the common errors.

## Bot commands

| Command | Who | Does |
|---|---|---|
| `!q <question>` | anyone | Adds to the Inbox, one open question each |
| `!quest` `!uptime` `!lurk` | anyone | Toast on the overlay |
| `!chapters` `!help` and your own (`!links`) | anyone | Chat reply |
| `!brb` `!back` | mods | BRB on and off |
| `!chapter <title>` `!mark [label]` | mods | Chapter or mark, moved back by the stream latency |
| `!lat <n>` `!title <text>` | you | Latency sample, new title |

## Overlay plugins

```powershell
aftercast overlay new goal-bar                 # plain HTML/CSS/JS, or --template svelte
aftercast plugin add <folder | .zip | git-url | id>
aftercast plugin pack --sign                   # signed package, keys from plugin keygen
aftercast plugin search goal
```

Plugins run in sandboxed pages with a small SDK. Each one shows up in the editor with a settings form, skins, movable parts and sample data, and can replace a built-in overlay by sharing its id. The [developer guide](docs/plugins/README.md) covers the manifest, SDK, security model, streams and distribution.

## Series

An episode belongs to a series, like a playlist. Your channel's own series (`[channel]` in `aftercast.toml`) is the default; commands use the series you used last.

```powershell
aftercast series                       # list them; the current one is starred
aftercast series new "Rust Deep Dives" # make one and switch to it (folders: <date>_rust-deep-dives-ep001)
aftercast series use idd               # switch back (in the TUI on Home: :series rdd)
aftercast --series rdd                 # start a stream in a given series
aftercast find "why rust over go"     # names, speech, chat, typing, shell, screen text; by words and meaning
aftercast find borrow kind:chat since:2w # filters go anywhere: series: kind: since: until:
aftercast browse                       # one prompt: words search, @ sessions, # series, > actions, filters anywhere (F1: guide)
aftercast sessions --series rdd --since 2w   # the list: series, status, length, post/clips/render
aftercast mv 2026-12-08_rdd-ep004 idd  # streamed in the wrong series: renumber, rename the folder
aftercast rm 3                         # delete one episode's folder (asks first)
aftercast series prune rehearse        # delete every episode of a series (warns, asks you to type its name)
```

In the TUI, `:series` lists the series and `:series rdd` starts the session over in another one; it only works on Home, before the session starts. Templates can differ per series: see [docs/templates.md](docs/templates.md).

`aftercast rehearse` makes its episodes in the `rehearse` series, so they never touch your real numbering. Deleting is local only: videos on YouTube stay.

## Recordings

Plain `aftercast` also offers a recording (or `aftercast --series rdd record`): the same TUI, scenes, chapters, key capture and `post` as a stream, with OBS only recording. Nothing is streamed and YouTube is not used. `s` on Home counts down (`[record] countdown_s`), then starts the session and the recording together.

While recording, the stream's parts make way for the recording's own:

| Key | What it does |
|---|---|
| `space` | pause or resume the recording |
| `x` | the last `[record] retake_s` seconds (10) were a bad take |
| `X` | bad take since the last mark or chapter |
| `b` / `p` | BRB / privacy: the recording pauses until both are off |
| `o` | edit `outline.md`, the planned chapters; Enter on one in the Outline pane starts it |
| `s` | stop recording; the saved screen then offers `p` (post) and `e` (the editor) |

The status bar shows the recorded time (pauses left out), the file size, free disk space and dropped frames, and warns when the mic is muted or silent for `[record] silent_mic_s`. The Takes pane lists marks, notes and retakes; `post` cuts every retake from the edit (`aftercast edit undo` puts one back). Chapter times count the recording, pauses left out.

## Projects

Not everything is a stream. A project is a video or audio made from your own files, numbered as the next episode of a series, in an ordinary session folder: `post`, `render`, `find` and the MCP tools work on it as on a stream (no VOD, and no frames for audio). Plain `aftercast` asks for a livestream, a recording or a project, then the series: the one used last is selected, typing searches the rest and Tab completes.

```powershell
aftercast project new P:\Raw\take1.mp4 P:\Raw\take2.mp4 --title "Borrowing explained" --series rdd
aftercast project add outro.wav        # more files, to the last project (or --project <name>)
aftercast post                         # transcribe it
aftercast render                       # clips; from an audio-only project they come out as clip.m4a
```

Editing a project or a stream into one file, `out/<title>.m4a` (`.mp4` with a picture) (cut from the clean voice when `post.clean` is on), never touches the source: each `aftercast edit` command is one undoable edit, kept in `.trash/` with the audio it removed. Edits work on chunks, the audio split at every pause and each piece transcribed on its own, because Whisper over a whole recording merges a sentence said twice into one. The `aftercast-edit` skill drives these for Claude.

```powershell
aftercast edit text                     # chunks as they stand: C12 7:18.0 text (made on first use)
aftercast edit silences --max 0.6       # shorten every pause, breath and room noise included (--speed 4 plays the rest fast)
aftercast edit retakes                  # chunks that start like an earlier one: cut the earlier take
aftercast edit split C147               # a retake starting inside a chunk: split it at short pauses
aftercast edit cut C24-C25 C45 7:18.0-7:30.9 --why retake
aftercast edit undo                     # or: aftercast edit undo 2
aftercast words --below 0.5             # words Whisper was unsure of, to check by ear
aftercast editor                        # the same edit as a page in the browser
```

`aftercast editor` opens at `http://127.0.0.1:7979`, on this computer only. `Ctrl K` (or Go to) opens a box that lists every series, project and command and narrows as you type: `Tab` completes the name, a series opens onto its own projects, `Enter` goes there. `Aa` sets how the page looks: the Hindi typeface (Mukta, Hind, Noto Sans Devanagari, Anek Devanagari and Tiro Devanagari Hindi come with it, under the SIL Open Font License), the size and spacing of the lines, and the accent colour, kept in the browser. The Spelling panel has the reading model list the words written wrong: misspelt or misheard ones, and words in another script (Hinglish in a Hindi transcript, with its Devanagari). While the panel is up they are underlined in the lines; a click on one offers its corrections or takes one you type, a correction can be put back, and a skipped word is not shown again in that project. The lines are the project's transcript: `words.json`, `transcript.srt`, `transcript.txt`, the index and the search library are written from them after every change (lines found, split or heard again, a word corrected or put back), so every file reads what the editor shows, each line a sentence with every attempt at it. Only `words.whisper.json` keeps the whole recording as it was first heard in one go; where it reads a marked word another way, that reading is the first correction offered. With a reading model on Groq the text of the lines leaves this computer for the check. With no project named it starts on the list of projects: every episode of every series, streams included (a live one opens once it ends; a stream's page plays its speech, and Export cuts the video with it). The list shows all of them or one series, the recent series beside it and the rest under More. The steps and models chosen in a project are kept for its series, in `templates/<slug>/post.toml`. There make a new one in any series, or in a new series named on the spot (the `+` beside an open project's title does the same without leaving it), drop a recording into it, add more clips after it (audio files; they play in the order added, and Begin takes a new clip in), and delete a project from its right click. Its Prepare view chooses the steps that run (clean voice, transcription on this computer or by Groq, the model that reads the transcript for fixing terms and emotion (a small one on this computer, or one of Groq's far larger ones such as `openai/gpt-oss-120b`), fixing terms, emotion, tone of voice, the pause rule) and shows each one's progress. Groq counts its limits for each account (20 requests a minute for speech), so with keys of several accounts the work is split over all of them and goes that many times faster: a recording goes out in as many windows as there are keys, the lines are heard on all of them at once, and the text to read is cut into a batch for each. The keys take turns, each run starting at another one, and a key over its limit rests while the others carry on. Groq is the default for hearing and for reading; choose this computer in Prepare (or set `transcriber = "faster-whisper"` and `groq_text_model = ""`) and nothing is sent. What was said in privacy mode is silence in the audio Groq gets. Its Edit view is the transcript: click a word to hear from there, cut or restore a line, give any pause its own rule, and go through the retakes and false starts it found one key at a time. The waveform under it scrolls with the wheel and zooms with Ctrl and the wheel; drag on it to select a stretch (the ends snap to words), then play it, loop it, hear the join before cutting, cut it, or silence it where it is. `M` marks a spot to come back to, with a note. A right click on a word, a line, a pause, the waveform or a card lists what can be done with it. A running step or export can be stopped: what it finished is kept, an export leaves the last file in place, finding lines goes on from the line it reached, and lines found again or split can be put back from History. A selected stretch or a line can be heard again, by the model that is set up or by another one for that once, when a line came out wrong. Playback follows the edit at once; Export renders `out/`, at an even loudness if that is switched on. It works on the same undoable edits as `aftercast edit`. `Ctrl Z` steps back through everything done to the edit since the editor opened the project (cuts, pause rules, loudness, marks, lines split or heard again, words corrected, put back or skipped, a turn of the assistant) and `Ctrl Shift Z` forward again; the transcript files follow. Fixing terms works on the lines too: when they are heard, and at Prepare for lines it has not read yet, and each term it writes is listed in the Spelling panel as corrected, to put back.

The Claude tab is your own Claude Code (`claude` on the PATH, signed in as you are) working by the `aftercast-edit` skill, which is built into the binary: ask it to edit the whole recording, to look at the selected stretch, or anything about the edit. It may only run `aftercast` commands and read files, your plugins and hooks stay out of it, each cut it makes shows as it works and one click undoes a turn's cuts, and it can be stopped. Prepare has a switch that lets Claude make the first edit as soon as the steps end. What Claude reads (the transcript, never the audio) goes to Anthropic through your Claude Code, as in any Claude Code session.

## After the stream

```powershell
aftercast setup                  # once: faster-whisper, CUDA libraries, voice separation and OCR under <home>\tools
aftercast post                   # last session into an AI-ready dataset
aftercast render --dry-run       # check Claude's suggestions
aftercast render                 # clips, shorts and topic videos
aftercast library search "borrow checker"
```

<p align="center"><img src="assets/readme/ended-tui.png" alt="Stream ended: finalize and post-process" width="760"></p>

| Stage | Output |
|---|---|
| Clean | The voice alone, separated from noise, breath and music by Ultimate Vocal Remover's models in an ensemble (`post.clean`, on by default), so Whisper never invents words on noise |
| Transcribe | Whisper large-v3-turbo on your GPU, on the clean voice, primed with the terms from this stream. An optional local model fixes misheard jargon and, with `post.emotion`, names the emotion of each sentence |
| Screen text | GLM-OCR per frame, with Tesseract as the fallback |
| Signals | Activity per 10 s from speech, keys, shell, commits, chat and questions |
| Safety | Privacy ranges and leaked tokens are cut from frames, transcript and index |
| Digest | `derived/index.md`, the file Claude reads first |
| Render | NVENC or x264, captions, the keystroke overlay burned in or as a transparent ProRes layer, thumbnails |

Claude Code and the Claude desktop app connect through the built-in MCP server (`claude mcp add aftercast -- aftercast mcp`) and the bundled `aftercast-clips` skill. Then ask for "clips from the latest stream".

## Docs

Searching sessions, transcripts and meaning: [docs/search.md](docs/search.md). How descriptions, bot replies, series folders and `vars` work, and how to preview them: [docs/templates.md](docs/templates.md) (`aftercast template preview`).

The manual lives in the wiki:
[Setup](https://github.com/DilicalFlame/aftercast/wiki/Setup) ·
[Usage](https://github.com/DilicalFlame/aftercast/wiki/Usage) ·
[Overlays](https://github.com/DilicalFlame/aftercast/wiki/Overlays) ·
[Rehearse](https://github.com/DilicalFlame/aftercast/wiki/Rehearse) ·
[Chat and bot](https://github.com/DilicalFlame/aftercast/wiki/Chat-and-bot) ·
[Capture](https://github.com/DilicalFlame/aftercast/wiki/Capture) ·
[Post stream](https://github.com/DilicalFlame/aftercast/wiki/Post-stream) ·
[Render clips](https://github.com/DilicalFlame/aftercast/wiki/Render-clips) ·
[Claude and MCP](https://github.com/DilicalFlame/aftercast/wiki/Claude-and-MCP) ·
[Development](https://github.com/DilicalFlame/aftercast/wiki/Development) ·
[Privacy](PRIVACY.md)

## Status

Sessions, YouTube, OBS, chat, overlays, the editor and plugins are done. Capture, `post`, `render` and the MCP server are built and wait for a manual run on a real stream, listed in [docs/manual-tests.md](docs/manual-tests.md).

## Support

aftercast is free and built on a daily stream. If it saves you time, [sponsor the project on GitHub](https://github.com/sponsors/DilicalFlame).

## License

Licensed under either of [Apache License 2.0](LICENSE-APACHE) or [MIT](LICENSE-MIT), at your option.
