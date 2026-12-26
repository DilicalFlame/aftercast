<p align="center"><img src="assets/logo/logo.svg" alt="aftercast" width="84"></p>

<h1 align="center">aftercast</h1>

<p align="center">
Go live on YouTube, record, and edit what you made, in one Windows app.<br>
The same engine runs in your terminal, for those who would rather stay there.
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

![Home: the last project, going live, recording and everything recent](assets/readme/desktop-home.jpg)

## Features

| | |
|---|---|
| **Stream** | YouTube chat, chapters and description, OBS scenes and sound, a chat bot, overlays you arrange by hand, sandboxed add-ons |
| **Record** | OBS recording without a stream: takes, chapters, notes, and a warning when the mic goes quiet or the disk fills up |
| **Edit** | Your words written down, voice cleanup, retakes and pauses cut, spelling fixed. Every step can be undone and the recording is never touched |
| **Publish** | Full videos, shorts with captions, storyboards from your own library, motion graphics built as code |
| **Claude** | Ask for an edit, clips, a storyboard or an animation, inside the project or over MCP |

## Install

Windows 11, and [OBS](https://obsproject.com) 30.2 or newer to stream or record.

**[Download the installer](https://github.com/DilicalFlame/aftercast/releases/latest)**, open it, and follow the welcome page. It puts in the app and the `aftercast` command together, and needs no administrator. The installer is not signed with a paid certificate, so Windows may ask once: choose **More info**, then **Run anyway**.

Newer versions arrive by themselves and wait for you to press **Update**, never during a stream, a recording or an export. What happens then, step by step: [How Aftercast updates itself](docs/updates.md).

Streaming needs a Google Cloud OAuth client of your own (about ten minutes, once): see [Setup](https://github.com/DilicalFlame/aftercast/wiki/Setup). Editing needs no account at all.

## Live

![On air: chat, questions and Super Chats waiting, chapters, the picture and the sound](assets/readme/desktop-live.jpg)

| Ready to go live | Recording |
|---|---|
| ![The checks before a stream, the scene and the sound](assets/readme/desktop-go-live.jpg) | ![A recording with chapters, notes and takes](assets/readme/desktop-recording.jpg) |
| **Overlays, arranged by hand** | **Going back while live** |
| ![The overlay editor with its layers and scenes](assets/readme/desktop-overlays.jpg) | ![The player of what goes out now](assets/readme/desktop-player.jpg) |

**Rehearse** runs the whole thing with pretend viewers, so everything can be tried without going live. More in [Usage](https://github.com/DilicalFlame/aftercast/wiki/Usage), [Overlays](https://github.com/DilicalFlame/aftercast/wiki/Overlays) and [Rehearse](https://github.com/DilicalFlame/aftercast/wiki/Rehearse).

## Edit

![The editor: the words, the picture, and the timeline](assets/readme/desktop-editor.jpg)

| Get it ready | Shorts |
|---|---|
| ![Choosing what is done to a recording](assets/readme/desktop-prepare.jpg) | ![An upright short, its frame and its captions](assets/readme/desktop-shorts.jpg) |
| **Sound only: a diary or a podcast** | **Motion graphics** |
| ![A project with sound and no picture](assets/readme/desktop-sound.jpg) | ![An animation built as code](assets/readme/desktop-motion.jpg) |
| **What was said twice** | **Your library** |
| ![Retakes the editor found](assets/readme/desktop-check.jpg) | ![Pictures and sounds, found by what they show](assets/readme/desktop-library.jpg) |

Guides: [Editor](https://github.com/DilicalFlame/aftercast/wiki/Editor) · [Editing](https://github.com/DilicalFlame/aftercast/wiki/Editing) · [Shorts and video](https://github.com/DilicalFlame/aftercast/wiki/Video) · [Storyboard](https://github.com/DilicalFlame/aftercast/wiki/Storyboard) · [Asset library](https://github.com/DilicalFlame/aftercast/wiki/Asset-library) · [Motion](https://github.com/DilicalFlame/aftercast/wiki/Motion)

## Make it yours

| Light, graphite, black, or like Windows | Everything you made, and what was said in it |
|---|---|
| ![Home in the light look](assets/readme/desktop-home-light.jpg) | ![Past sessions, with a search over what was said, typed and shown](assets/readme/desktop-sessions.jpg) |

## Links

Every place in the app has a link, so a note, a script or a Stream Deck button can open it:

```text
aftercast://live                       the stream
aftercast://editor/latest/shorts       the shorts of the last project
aftercast://editor/latest?t=84         one moment of it
aftercast://overlays/Code              a scene
aftercast://settings/captions          a page of the settings
```

A link only opens a place. It never starts, changes or deletes anything. The terminal opens the same places: `aftercast open live`.

## Terminal

The terminal app does all of the live part too, with the same sessions, settings and keys. Use either, or both.

| Live | Before the stream |
|---|---|
| ![The terminal app while live](assets/readme/live-tui.png) | ![Checks, sources and mixer in the terminal](assets/readme/home-columns.png) |

```powershell
aftercast                                         # start a stream, a recording or a project
aftercast https://www.youtube.com/live/VIDEO_ID   # go live
aftercast record                                  # record without streaming
aftercast project new take1.mp4 --title "Title"   # edit your own files
aftercast editor latest                           # open a project in the app
aftercast doctor                                  # check everything
aftercast skills install                          # the Claude Code skills
```

Every command: [CLI reference](https://github.com/DilicalFlame/aftercast/wiki/CLI-reference).

## Privacy

Your recordings, words and edits stay in a folder on your computer. Transcription uses Groq by default, with your own key; choose **On this computer** and the sound does not leave it either. What is sent, where and when: [Privacy](PRIVACY.md).

## Build it yourself

[Rust](https://rustup.rs) 1.94 and [Node](https://nodejs.org) 24:

```powershell
git clone https://github.com/DilicalFlame/aftercast
cd aftercast
npm ci --prefix app
npm run build --prefix app
cargo run -p ac-app                    # the app
cargo install --path crates/aftercast  # the command
```

[Development](https://github.com/DilicalFlame/aftercast/wiki/Development) has the rest, and [docs/manual-tests.md](docs/manual-tests.md) lists what is checked by hand.

## Support

aftercast is free and built on a daily stream. If it saves you time, [sponsor the project on GitHub](https://github.com/sponsors/DilicalFlame).

## License

Licensed under either of [Apache License 2.0](LICENSE-APACHE) or [MIT](LICENSE-MIT), at your option.
