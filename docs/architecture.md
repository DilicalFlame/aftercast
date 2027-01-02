# How Aftercast is put together

One core, three ways in. What Aftercast does is written once, in Rust, and the command line, the
terminal app and the desktop app are ways to ask for it.

```text
 aftercast.exe        aftercast-tui.exe          aftercast-app.exe
 the command line     the command line with      a window (Tauri) with
                      a screen (ac-tui)          the page in app/ (Svelte)
        \                     |                          /
         \                    |                         /
          +----------- crates/aftercast --------------+
          |  commands, the live session, the editor   |
          +-------------------------------------------+
             |         |          |         |        |
          ac-post  ac-render  ac-library  ac-obs  ac-youtube ...
             \         \          |         /        /
              +------------- ac-core --------------+
                 config, home, sessions, events
```

- **The command line** is `aftercast::cli_main` (`crates/aftercast/src/lib.rs`).
- **The terminal app** is the same `cli_main`, given a `Screen` (`screen.rs`): four functions of
  `ac-tui` that draw. It is a program of its own so that it can be left out.
- **The desktop app** has the same library in it. What its page asks (`/api/...`) is answered by
  `editor::Desk` inside the program: there is no port. Long work runs the same functions as
  the commands do.

## A live session

A stream, a recording and a rehearsal are one process with one `Controller` (`live.rs`), which
owns everything that changes. Nobody else writes.

```text
 keys, OBS, YouTube, chat, files --Msg--> Controller --Event--> events.jsonl
 terminal app, desktop app,                    |
 scripts, hotkeys            --Command-->      +--Arc<View>--> terminal app (same process)
                                               +--Arc<View>--> /live/view --> desktop app
                                               +--OverlayMsg--> overlay pages in OBS
```

- `ac_core::command::Command` is the one list of what can be asked. A new button, key or `:command`
  sends one of these.
- `view.rs` is the one picture of the session. Both apps draw from it and hold no state of the
  session themselves.
- `ac_core::event::Event` is what happened, appended to the session's `events.jsonl`.
  `SessionState::apply` makes the state from it, so a session can be taken up again from the file.
- The desktop app starts the session as `aftercast.exe --serve` (`crates/ac-app/src/engine.rs`), so a
  stream outlives the window. It talks to it through the overlay server on `127.0.0.1`, with a token.

## A project

A project is a folder, and its files are the truth: nothing is kept in the program between two
requests. That is why the page, a command in a terminal and Claude can take turns on one edit.

| File | What it is | Who writes it |
| --- | --- | --- |
| `session.toml` | what it is, its series, when it was made | `ac_core::session` |
| `events.jsonl` | what happened live | the controller |
| `derived/` | words, lines, frames, activity: can be made again | `ac-post` |
| `.trash/cuts.json` | what is cut | `ac_render::edit` |
| `ai/timeline.json` | pictures, titles and sounds over the edit | `ac_render::seq` |
| `ai/timelines/<id>.json` | the timeline a short or another video has of its own, its cuts inside (`cut`) | `ac_render::seq::films` |
| `ai/suggestions.json` | the videos made of it | `ac_render` |
| `out/` | what was exported | `ac_render` |

## The crates

| Crate | What it does |
| --- | --- |
| `ac-core` | config, the home folder, sessions, events, commands, time |
| `ac-obs` | the connection to OBS: reads and changes, no rules of ours |
| `ac-youtube` | sign-in, quota, broadcasts, chat |
| `ac-bot` | commands in chat, as plain logic |
| `ac-capture` | keys, hotkeys, the pointer, windows, shells |
| `ac-server` | the overlay pages, their plugins, the local API |
| `ac-template` | the description and its chapters |
| `ac-post` | the steps after a recording |
| `ac-render` | cuts, lines, timeline, videos, through ffmpeg |
| `ac-library` | the index over all sessions, the asset library |
| `ac-mcp` | the tools other programs can call |
| `aftercast` | puts them together: commands, live session, what the editor asks |
| `ac-tui` | draws the terminal app |
| `ac-app` | the window, updates, the way to a live session |
| `ac-setup` | the look of the installer |

Dependencies go one way: `ac-core` knows none of the others, and nothing but the two apps knows
`ac-tui` or `ac-app`.

## Where to look

| To change | Go to |
| --- | --- |
| a command | `crates/aftercast/src/cli.rs` for its words, `<name>_cmd.rs` for its work |
| a setting | `ac-core/src/config.rs` and `config/`, its row in `aftercast/src/settings/`, by section |
| what a live command does | `aftercast/src/live/commands.rs` |
| how a session starts, its title, its description | `aftercast/src/live/start.rs`, `title.rs`, `describe.rs` |
| the checks before a stream | `aftercast/src/live/preflight.rs` |
| scenes, the stream, the sound in OBS | `aftercast/src/live/obs/`, then `ac-obs/src/scenes.rs` |
| the picture of a scene that is edited, copied or saved | `ac-obs/src/eye.rs`, `aftercast/src/live/page.rs`, then `app/src/overlays/Frames.svelte` and `app/src/live/picture.js` |
| OBS closed with aftercast, and put back after a crash | `aftercast/src/live/obs/keeper.rs`, what was changed in `ac-obs/src/left.rs` |
| chat, questions, the delay | `aftercast/src/live/chat.rs` and `chat/` |
| what the editor asks | `aftercast/src/editor/`: `cuts`, `videos`, `projects`, `chat`, `publish`, `seq` ... |
| a change to a timeline | a `Do` in `ac-render/src/seq/ops/what.rs`, done in `seq/ops.rs`, which the page (`POST /api/seq/do`) and `aftercast clip` (`aftercast/src/clip_cmd.rs`) both send |
| in, out, markers, lift, extract, insert | `ac-render/src/seq/ops/range.rs` and `marks.rs`, drawn by `app/src/editor/timeline/Notes.svelte` |
| the voice waiting for a clip | `ac-render/src/edit/waits.rs`: a moment of the recording that lasts. The page's clock for it is in `app/src/editor/player.js` |
| a trim, or what a drag on the timeline does | `ac-render/src/seq/ops/trim.rs`, and which keys make which: `app/src/editor/timeline/Drag.js` |
| a picture and its sound as two halves, voice first, out of step, two sounds that cross | `ac-render/src/seq/ops/pair.rs`, heard by `seq/sound.rs`; on the page `halves` in `app/src/editor/seq/clips.svelte.js` and `app/src/editor/timeline/Cross.svelte` |
| which tracks a change reaches (their lights), and which stay put | `Track::aimed` and `free` in `ac-render/src/seq/clip.rs` |
| a clip's speed, a still, cuts joined again | `ac-render/src/seq/ops/pace.rs`; time inside a clip is `Clip::source_at`, and `sourceAt` in `app/src/editor/seq/clips.svelte.js`; the box is `app/src/editor/clip/Pace.svelte` |
| some of a clip pasted on others | `ac-render/src/seq/ops/some.rs` and `SOME` in `app/src/editor/seq/change.js`, which name the same fields |
| a still made, or another take found by its sound | `aftercast/src/clip_cmd/files.rs` |
| the project's files: what each is, stars, pieces, read another way | `ac-render/src/media.rs` (`ai/media.json`); which they are, and where one went that is gone: `aftercast/src/media_cmd.rs`; routes in `aftercast/src/editor/media.rs`; on the page `app/src/editor/files.svelte.js`, `Files.svelte`, `Viewer.svelte` and `files/` |
| a part of a file put in by its marks, cuts found in a clip | `ac-render/src/seq/ops/fit.rs` |
| how a file read another way is drawn | `Reading` in `ac-render/src/media.rs` for the export, `app/src/editor/seq/reading.js` for the page |
| how one picture comes in after another | `ac-render/src/seq/ways.rs` reads and makes it, `app/src/editor/seq/ways.js` draws it the same; its box is `app/src/editor/Way.svelte`, its sign on the timeline `app/src/editor/timeline/Band.svelte` |
| the recording closer at every other cut | `ac-render/src/seq/punch.rs`, in the page `near` in `app/src/editor/Edit.svelte` |
| a clip put in front of another, no gaps left | `ac-render/src/seq/ops/carry.rs` |
| words said while thinking | the lists and the counts `ac-post/src/fillers.rs`, where they stand alone `ac-render/src/edit/fillers.rs` |
| how sounds are mixed, and a strip's tone, evenness and sides | the mix is `ac-render/src/seq/sound.rs`, a chain's steps `seq/sound/chain.rs`; the page plays the same in `app/src/editor/audio/`: `graph.js` joins, `nodes.js`, `tone.js`, `even.js` and `sides.js` are the steps, `cases.json` holds both to one result |
| a value that changes over time (a place, a level) | `ac-render/src/seq/keys.rs`, which the layers of shorts use too; in the page `app/src/editor/seq/keys.js`, `keys.cases.json` beside it holds both to one result. On a clip it is drawn by `app/src/editor/timeline/Line.svelte` |
| music that goes down when you speak | `ac-render/src/seq/sound/duck.rs`, in the page `app/src/editor/audio/duck.js` |
| what a sound is, its beats, a song made to fit | `ac-render/src/listen.rs` and `listen/` hear it, `aftercast/src/clip_cmd/music.rs` asks, `ac-render/src/seq/ops/music.rs` changes the timeline; on the page `app/src/editor/seq/music.svelte.js`, `app/src/editor/timeline/Beats.svelte` and `Fit.svelte` |
| a hall, a phone, an echo | `ac-render/src/seq/sound/places.rs` makes the places, which both play; on the page `app/src/editor/audio/places.js` and `Places.svelte` |
| sound tracks in a group | a track of the kind `bus`, named by `to` of those in it: `ac-render/src/seq/ops/bus.rs` |
| a voice recorded to the video | `app/src/editor/audio/Recorder.svelte`, its microphone `recorder.js`, its file and its delay `wav.js` |
| moves of the mixer kept while it plays | `app/src/editor/audio/record.js` |
| the room's sound in the holes | `ac-render/src/seq/sound/room.rs` |
| the models this computer has or fetches | `python/models.json` is the list, `python/models.py` fetches and checks them for every helper, `ac-post/src/models.rs` for the rest; `aftercast models`, `app/src/settings/Models.svelte` |
| the takes of a voice: alone, without echo, studio | `ac-post/src/takes.rs` makes them, `ac-render/src/edit/takes.rs` mixes them in step; in the page `app/src/editor/audio/takes.js` and `Takes.svelte` |
| hum, clicks, crackle, a sharp S, boxes in the sound's picture | `ac-render/src/seq/sound/chain.rs` and `repairs.rs`, what a sound needs in `needs.rs`; in the page `app/src/editor/audio/Repairs.svelte`, `Spectrum.svelte` |
| captions: what they say, when, and how they look | `ac-render/src/subs/captions.rs`, as clips `ac-render/src/seq/ops/captions.rs`; on the page `app/src/editor/captions/` and `captions.svelte.js` |
| who speaks, and the voices a series knows | `ac-post/src/who.rs` with `python/who.py`, `ac-render/src/edit/who.rs`, `aftercast/src/editor/who.rs`; on the page `app/src/editor/words/People.svelte` |
| the words in other languages, and captions to YouTube | `ac-render/src/languages.rs`, `aftercast/src/claude.rs`, `aftercast/src/editor/languages.rs`; on the page `app/src/editor/languages.svelte.js` and `app/src/editor/words/Languages.svelte` |
| sounds written down | `ac-post/src/sounds.rs` with `python/sounds.py`, `ac-render/src/edit/sounds.rs`; on the page `app/src/editor/captions/Sounds.svelte` |
| how quick a caption is to read | `ac-render/src/reading.rs`, on the page `app/src/editor/captions/Fast.svelte` |
| find and replace in a whole project | `ac-render/src/find.rs`, its routes `aftercast/src/editor/find.rs`, from the terminal `aftercast/src/edit_cmd/find.rs` |
| how loud an export is, and what it measures | `ac-render/src/seq/sound/loud.rs`, routes in `aftercast/src/editor/sound.rs`; while it plays `app/src/editor/audio/loud.js` |
| the mixer | `app/src/editor/audio/Mixer.svelte`, its values `strips.js` beside it, from the terminal `aftercast/src/clip_cmd/sounds.rs` |
| a sound higher or lower | `paced_sound` in `ac-render/src/seq/sound.rs`, in the page `app/src/editor/seq/pitch.js` |
| a key, or what Ctrl K finds | `ac-core/defaults/actions.toml` (`ac-core/src/action.rs` reads it), then who does it: `can` of `app/src/ui/actions.svelte.js`, for the editor in `app/src/editor/does.js` |
| what an export is: presets, parts, the file at its end | `ac-render/src/export.rs`, with the encoders, chapters, the guess and what the file says about itself in `export/`; what the app and `aftercast edit render` ask for in `aftercast/src/export.rs`; the panel in `app/src/editor/export/` |
| the list of exports, and what makes them | `aftercast/src/jobs.rs` (`state/jobs.json`), made by `aftercast/src/editor/queue.rs`; `app/src/shell/Jobs.svelte` |
| what may be wrong before an export | `ac-render/src/check.rs`, asked by `aftercast/src/check.rs`; `app/src/editor/check/` |
| where a video can go, and sending it to YouTube | a file each in `ac-render/places/`, read by `ac-render/src/export/places.rs`; `aftercast/src/post_out.rs`, `ac-youtube/src/upload.rs` |
| the timeline for other editors, and back | `ac-render/src/exchange.rs` and a file for each kind in `exchange/`; `aftercast/src/clip_cmd/exchange.rs` |
| how a video is made | `ac-render/src/make.rs`, the timeline in `ac-render/src/seq/` |
| a pane or a key in the terminal | `ac-tui/src/panes.rs`, `keys.rs`, `modals.rs` |
| a page of the app | `app/src/<page>/` |
| the editor's page | `app/src/editor/`: `core/` and `seq/` hold, `.svelte` files draw |
| which timeline a request is about | its address, `/p/<project>/t/<video>/...`, read in `aftercast/src/editor/films.rs`; the page turns to another in `app/src/editor/core/project.js` (`scope`), and its list is `app/src/editor/Films.svelte`. In Rust a place says it: `ctx.place`, see `ac-render/src/seq/films.rs` |
| the board Shorts opens on | `app/src/editor/shorts/Shelf.svelte` and `Card.svelte` beside it; many at once: `set_many` in `aftercast/src/editor/videos.rs` |
| Shorts | `app/src/editor/shorts/`: what is open (`short`), how it plays (`play`), how it is framed (`framing`), a component for each panel |
| an overlay | `crates/ac-server/overlays/`, or a [plugin](plugins/README.md) |

A big file has its parts in a folder of the same name, and its tests in `tests.rs` there. A part
begins with `use super::*;`: it is one piece of that file, not a library of its own. The pages do the
same: `core.svelte.js` gives out everything in `core/`, `seq.svelte.js` everything in `seq/`, and the
rest of the page imports from those two. The rules for it all are in [AGENTS.md](../AGENTS.md).

## Keeping it quick

- **Following the playhead**: ask `everyFrame` (`app/src/editor/frames.js`), not
  `requestAnimationFrame`. It stops while the project's tab is out of sight.
- **The asset catalog**: opening it writes nothing, so it does not wait for a folder being taken in.
  Many rows go in with `Catalog::together`.
- **The view of a session** is shared (`Arc<View>`), never copied for each reader.
- **The start of the app** waits for no other program. Ask `claude`, `ffmpeg` or OBS beside it.
