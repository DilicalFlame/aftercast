<p align="center"><img src="assets/logo/logo.svg" alt="aftercast" width="84"></p>

<h1 align="center">aftercast</h1>

<p align="center">
<b>Go live. Record. Edit by editing the words. Publish.</b><br>
One Windows app for the whole way from an idea to a finished video, with your files on your own computer.
</p>

<p align="center">
<a href="LICENSE-MIT"><img alt="license" src="https://img.shields.io/badge/license-MIT%20or%20Apache--2.0-blue"></a>
<img alt="rust" src="https://img.shields.io/badge/rust-1.94%2B-orange">
<img alt="platform" src="https://img.shields.io/badge/platform-Windows%2011-informational">
<a href="https://github.com/sponsors/DilicalFlame"><img alt="sponsor" src="https://img.shields.io/badge/sponsor-%E2%99%A5-ea4aaa"></a>
</p>

<p align="center">
<a href="https://github.com/DilicalFlame/aftercast/releases/latest"><b>Download</b></a> ·
<a href="https://github.com/DilicalFlame/aftercast/wiki">Docs</a> ·
<a href="docs/plugins/README.md">Plugins</a> ·
<a href="https://github.com/sponsors/DilicalFlame">Sponsor</a>
</p>

![Home: the last project, going live, recording and everything recent](assets/readme/desktop-home.jpg)

## An hour of talking becomes a finished video

Drop in a recording. Aftercast writes down every word, finds what you said twice, shortens the pauses and lets you cut the video by cutting the text. The recording itself is never touched, and every step can be undone.

![The editor: the words, the picture and the timeline](assets/readme/desktop-editor.jpg)

- **A voice alone is enough.** A storyboard fills it with pictures, sounds and music that match what is said.
- **Shorts** come out of the same project: upright, framed, with captions that follow each word.
- **Your library** finds pictures, videos and sounds by what they show, thousands of them, on your computer.
- **Motion graphics** are built as code and rendered up to 4K, with no AI video model.
- **Ask Claude** for a first edit, clips, a storyboard or an animation. You see each cut as it is made, and one click takes it back.

| Shorts with captions | A library that knows what is in it |
|---|---|
| ![An upright short, its frame and its captions](assets/readme/desktop-shorts.jpg) | ![Pictures found by what they show](assets/readme/desktop-library.jpg) |

## Your whole stream on one page

Chat, questions, Super Chats, chapters, scenes and sound, beside what your viewers see. Chapters you mark while live go into the video's description, and the recording is ready to edit when you stop.

![On air: the chat, what waits for you, chapters, the picture and the sound](assets/readme/desktop-live.jpg)

- **Overlays** are moved, sized and styled on the picture, over your own OBS scenes. Anyone can [make a new one](docs/plugins/README.md).
- **One key hides your screen.** What you type in password boxes and anything that looks like a secret is never kept.
- **Rehearse** runs all of it with pretend viewers before you go live.
- **Close the window** and the stream goes on. Open it again, or a terminal, and it is still there.

## Install

Windows 11, and [OBS](https://obsproject.com) 30.2 or newer to stream or record. Editing needs no OBS and no YouTube account.

**[Download the installer](https://github.com/DilicalFlame/aftercast/releases/latest)**, open it and follow the welcome page. The app and the `aftercast` command come together; the installer asks whether you want the terminal app too. It is not signed with a paid certificate yet, so Windows may ask once: choose **More info**, then **Run anyway**. Newer versions arrive by themselves and [wait for you to press Update](docs/updates.md).

Going live needs a Google key of your own, about ten minutes, once: [Setup](https://github.com/DilicalFlame/aftercast/wiki/Setup).

## Rather stay in the terminal?

The same engine, sessions and keys, without the window. Tick it in the installer, now or later, and `aftercast` opens it; without it, `aftercast` opens the app. Use either, or both at once.

![The terminal app while live](assets/readme/live-tui.png)

```powershell
aftercast                                         # start a stream, a recording or a project
aftercast project new take1.mp4 --title "Title"   # edit your own files
aftercast open editor/latest/shorts               # any place in the app, from a script or a button
aftercast skills install                          # teach Claude Code to edit, clip, storyboard and animate
aftercast mcp                                     # your sessions as an MCP server
```

Every command: [CLI reference](https://github.com/DilicalFlame/aftercast/wiki/CLI-reference).

## Privacy

No account with us, no server, no tracking. Recordings, words and edits stay in a folder on your computer. Writing down the words uses Groq with your own key unless you choose **On this computer**, and then the sound does not leave it either. All of it: [Privacy](PRIVACY.md).

## Build it yourself

[Rust](https://rustup.rs) 1.94, [Node](https://nodejs.org) 24, [pnpm](https://pnpm.io) 11 and [PowerShell](https://aka.ms/powershell) 7:

```powershell
git clone https://github.com/DilicalFlame/aftercast
cd aftercast
pnpm --dir app run installer
```

That makes the installer with everything in it, `target/ship/Aftercast_<version>_x64-setup.exe`. Open it to install.

To run the parts without installing:

```powershell
pnpm --dir app install --frozen-lockfile
pnpm --dir app run build
cargo build -p aftercast  # the command, which the app needs beside it
cargo run -p ac-app       # the app
cargo run -p ac-tui       # the terminal app
```

How it is put together: [Architecture](docs/architecture.md). What to run before you send a change: [Contributing](CONTRIBUTING.md). More in [Development](https://github.com/DilicalFlame/aftercast/wiki/Development).

## License

[Apache 2.0](LICENSE-APACHE) or [MIT](LICENSE-MIT), as you like. aftercast is free and built on a daily stream: if it saves you time, [sponsor it](https://github.com/sponsors/DilicalFlame).
