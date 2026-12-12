<p align="center"><img src="assets/logo/logo.svg" alt="aftercast" width="84"></p>

<h1 align="center">aftercast</h1>

<p align="center">
A live coding stream companion for YouTube, and a local editor for what you record.<br>
Run the stream from a terminal, then cut, caption and publish from your browser.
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
<a href="#live">Live</a> ·
<a href="#editor">Editor</a> ·
<a href="docs/plugins/README.md">Plugins</a> ·
<a href="https://github.com/sponsors/DilicalFlame">Sponsor</a>
</p>

![The editor: transcript, detected retakes, monitor and timeline](assets/readme/app-audio.jpg)

## Features

| | |
|---|---|
| **Stream** | YouTube chat, chapters and description, OBS scenes and mixer, a chat bot, overlays with a visual scene editor, sandboxed plugins |
| **Record** | The same terminal app with OBS only recording: takes, retakes, outline, disk and mic warnings |
| **Edit** | Transcription, voice cleanup, retake and pause cutting, spelling fixes, all undoable, the source never touched |
| **Publish** | Full videos, shorts with captions, storyboards from an asset library, motion graphics built as code |
| **Claude** | Built-in skills and an MCP server: ask for an edit, clips, a storyboard or an animation |

## Live

| The terminal app | The stream |
|---|---|
| ![TUI while live](assets/readme/live-tui.png) | ![Stream with overlays and facecam](assets/readme/live-web.png) |
| **Pre-flight checks and mixer** | **Questions and Super Chats** |
| ![Home screen](assets/readme/home-columns.png) | ![Question on stream](assets/readme/question-web.png) |
| **Scene editor** | **Overlay skins** |
| ![Editor grid and snapping](assets/readme/editor-grid.png) | ![Overlay skins](assets/readme/editor-skins.png) |

`aftercast rehearse` runs a full session with a simulated broadcast, so you can try all of it without going live. More in [Usage](https://github.com/DilicalFlame/aftercast/wiki/Usage), [Overlays](https://github.com/DilicalFlame/aftercast/wiki/Overlays) and [Rehearse](https://github.com/DilicalFlame/aftercast/wiki/Rehearse).

## Editor

`aftercast editor` opens on this computer only. It works on streams, recordings and projects made from your own files.

| Projects, by series | Prepare: choose the steps and models |
|---|---|
| ![Projects, by series](assets/readme/app-projects.jpg) | ![Prepare: choose the steps and models](assets/readme/app-prepare.jpg) |
| **Storyboard** | **Spelling and misheard words** |
| ![Storyboard panel](assets/readme/app-storyboard.jpg) | ![Spelling panel](assets/readme/app-spelling.jpg) |
| **Pauses** | **Claude, inside the project** |
| ![Pauses panel](assets/readme/app-pauses.jpg) | ![Claude tab](assets/readme/app-claude.jpg) |
| **Video canvas and export** | **Upright shorts** |
| ![Video view](assets/readme/app-video.jpg) | ![Upright short framing](assets/readme/app-short.jpg) |
| **Captions** | **Motion graphics** |
| ![Caption looks](assets/readme/app-captions.jpg) | ![Motion view with a note pinned to a frame](assets/readme/app-motion.jpg) |

![The asset library, searched by what pictures show](assets/readme/app-library.jpg)

Guides: [Editor](https://github.com/DilicalFlame/aftercast/wiki/Editor) · [Editing](https://github.com/DilicalFlame/aftercast/wiki/Editing) · [Shorts and video](https://github.com/DilicalFlame/aftercast/wiki/Video) · [Storyboard](https://github.com/DilicalFlame/aftercast/wiki/Storyboard) · [Asset library](https://github.com/DilicalFlame/aftercast/wiki/Asset-library) · [Motion](https://github.com/DilicalFlame/aftercast/wiki/Motion)

## Install

Windows 11, [Rust](https://rustup.rs), Windows Terminal with PowerShell 7 and OBS 30.2 or newer.

```powershell
git clone https://github.com/DilicalFlame/aftercast
cd aftercast
cargo install --path crates/aftercast

aftercast init --home P:\Streams       # then: setx AFTERCAST_HOME P:\Streams
aftercast setup                        # local models and tools
aftercast doctor                       # check everything
aftercast                              # start a stream, a recording or a project
```

Streaming needs a Google Cloud OAuth client of your own (about ten minutes, once) and the OBS WebSocket server: see [Setup](https://github.com/DilicalFlame/aftercast/wiki/Setup). Editing needs neither.

```powershell
aftercast https://www.youtube.com/live/VIDEO_ID   # go live
aftercast record                                  # record without streaming
aftercast project new take1.mp4 --title "Title"   # edit your own files
aftercast editor                                  # the editor in the browser
aftercast skills install                          # the Claude Code skills
```

Every command: [CLI reference](https://github.com/DilicalFlame/aftercast/wiki/CLI-reference).

Transcription uses Groq by default, with your own key; choose the local model and audio stays on your computer. What leaves the machine and when is listed in [Privacy](PRIVACY.md).

## Status

Sessions, YouTube, OBS, chat, overlays, plugins and the editor are done. Capture, `post`, `render` and the MCP server are built and wait for a manual run on a real stream, listed in [docs/manual-tests.md](docs/manual-tests.md).

## Support

aftercast is free and built on a daily stream. If it saves you time, [sponsor the project on GitHub](https://github.com/sponsors/DilicalFlame).

## License

Licensed under either of [Apache License 2.0](LICENSE-APACHE) or [MIT](LICENSE-MIT), at your option.
