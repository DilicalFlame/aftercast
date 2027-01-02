# Working on Aftercast

Rules for anyone who changes this repository, AI agents first. Read this, then
[docs/architecture.md](docs/architecture.md): it says what is where. What you run is in
[CONTRIBUTING.md](CONTRIBUTING.md). Rules marked **(tested)** fail `cargo test -p aftercast --test repo`.

## Before you write anything

1. **Find where it belongs** in the tables below and in "Where to look" of the architecture page.
   Read the whole path of what you change, from the button or the command down to the file it writes.
2. **Look for what is there.** Search for a function, a component or a `Command` that does it, or
   nearly. Use it, or widen it. A second way to do one thing is a mistake.
3. **Fix a fault where it starts.** Look at everyone who calls the function: one fix in the shared
   place, not one in each caller.
4. **Do what was asked and no more.** No settings, layers or helpers for later. Nothing that is
   there is lost: no feature, key, command, route or setting goes unless the owner said so.

## One core, three ways in

The work is written once, in Rust. The command line, the terminal app and the desktop app only ask
for it and show it.

- A new feature goes into the core first, then into the ways in. Nothing is worked out in a page or
  in `ac-tui` that another way in would need too.
- **Dependencies go one way (tested).** `ac-core` uses no other crate of ours. Only `ac-tui` and
  `ac-app` use `aftercast`, and nothing uses those two. What two crates need goes down, to `ac-core`.
- **A live session has one writer**, the `Controller`. Ask it with a `Command`, read its `View`.
  Never change a session, `events.jsonl` or OBS from somewhere else.
- **A project is its files.** Keep nothing of it in memory between two requests: a command, the page
  and Claude take turns on it.
- No new dependency for what the standard library, the platform or one we have can do.

| To add | Do this |
| --- | --- |
| a command | its words in `crates/aftercast/src/cli.rs`, its work in `<name>_cmd.rs` beside it |
| something to ask of a live session | a `Command` in `crates/ac-core/src/command.rs`, its work in `crates/aftercast/src/live/commands.rs`, then the key, the button and the `:command` that send it |
| something that happens live | an `Event` in `crates/ac-core/src/event.rs`, what it changes in `SessionState::apply`, `schemas/events.schema.json` |
| something the editor asks | a route in `crates/aftercast/src/editor/desk.rs`, its work in the part of `crates/aftercast/src/editor/` it is about |
| a setting | a field with a default in `crates/ac-core/src/config/`, `crates/ac-core/defaults/aftercast.toml`, its row in `crates/aftercast/src/settings/`, its place in `app/src/settings/pages.js` |
| a kind of export | a file in `crates/ac-render/presets/`, its name in `OURS` of `crates/ac-render/src/export.rs`, what packs it in `export/encoders.rs` |
| a place a video can go | a file in `crates/ac-render/places/`, its name in `OURS` of `crates/ac-render/src/export/places.rs` |
| something done to a timeline | a `Do` in `crates/ac-render/src/seq/ops/what.rs`, its work in `ops.rs` beside it, with its words in `named`, then `aftercast clip` and the page |
| a key, or something to do in the page | its row in `crates/ac-core/defaults/actions.toml`, what it does with `can` of `app/src/ui/actions.svelte.js`. No key is written in a page **(tested)** |
| a page or a panel of the app | a component in `app/src/<page>/`, made of what is in `app/src/ui/` |
| something drawn over the stream | an overlay plugin: [docs/plugins](docs/plugins/README.md) |

## Files and parts

- **One file, one topic.** Its first line says which, as `//!` in Rust and `//` in a page. If that
  line needs an "and also", it is two files.
- **A file that grows is divided (tested):** Rust at 1,000 lines, `.svelte` and `.js` at 30 KB. Do it
  well before, along topics, never as `part2` or `utils`. Do not raise the limit.
- **A big file's parts are in a folder of its name**: `live.rs` and `live/title.rs`, `Shorts.svelte`
  and `shorts/Words.svelte`. A Rust part begins with `use super::*;`, and what it gives to its
  neighbours is `pub(super)`. Only what another module uses is `pub(crate)`, only what another
  crate uses is `pub`.
- **Moving and changing are two commits.** A commit that divides a file changes nothing else.
- Keep each file's line endings: some are CRLF. Look with `git ls-files --eol` and see that a small
  change is a small diff.

### Rust

- Errors go up as a `Result` with words the owner can act on. `unwrap` is for tests and for what
  cannot fail.
- Nothing that waits (a file tree, a network, ffmpeg, another program) in an async function or a
  drawing loop: use `spawn_blocking` or a thread.
- A file of the owner is written with `ac_core::write_atomic`, whole or not at all. A format that
  changed still reads the old files.
- Reading the config must stay cheap: nearly every request does it.

### The pages (Svelte 5)

- State in `.svelte.js`, numbers and rules in plain `.js` with a test, `.svelte` draws. A component
  over some 300 lines has a second topic in it.
- `app/src/editor/core.svelte.js` and `seq.svelte.js` are the way in to `core/` and `seq/`. Import
  from them outside those folders, put new things into the part they belong to.
- Buttons, menus, switches, sliders, dialogs and icons come from `app/src/ui/`. Colours are the
  variables of `app/src/theme.css`, never a colour of their own, and work in dark and light.
- Styles are the component's own. Those of a parent do not reach into a part: move them with it.
- What follows the playhead asks `everyFrame` (`app/src/editor/frames.js`), never
  `requestAnimationFrame` or a timer.

## How it looks and reads

- **Nothing moves** when it is hovered, picked or switched: keep the room for it.
- Little text. A long name is cut with an ellipsis and shows whole in its `title`. What looks like a
  button is one.
- Words are plain and short, for a person who makes videos. Say what happened and what to do.
- **No en dash and no em dash (tested)**, in code, docs, commits or on the screen.
- A comment says why, in one sentence. It does not repeat the code.

## Trying it

- **Never on the owner's recordings.** Set `AFTERCAST_HOME`, `AFTERCAST_CONFIG` and
  `CLAUDE_CONFIG_DIR` to folders of your own, all three: the config alone still writes into the real
  home. Put `launch = false` under `[obs]` there, or it takes hold of the real OBS.
- To try a real project, copy it. Stop only programs you started.
- A rule, a parser or a fault that was fixed leaves a test that fails without it. Rust tests are in
  `tests.rs` of the folder, page tests beside the file as `<name>.test.mjs`.
- Look at what you changed on the screen, in the size the window opens with (1440 by 778). After
  moving code, compare with how it was before.
- Say what you ran and what you did not. All the checks in [CONTRIBUTING.md](CONTRIBUTING.md) pass
  before a commit goes to `main`.

## Commits

- Small, each one builds: `feat(app): ...`, `fix(editor): ...`, `refactor: ...`, `perf(live): ...`,
  `docs: ...`, `build: ...`.
- No "co-authored by" and no "generated with" an AI.
- Commit, push and release only when the owner asks. Each is asked for on its own.

## Every change raises the version

No change goes to `main` without a new version, however small. Choose by what it means to the
person using Aftercast:

- **patch** (1.1.0 to 1.1.1): something fixed, or changed inside, in the docs or in the build,
  with nothing new to use.
- **minor** (1.1.0 to 1.2.0): something new, or something that works differently, and what people
  have goes on working.
- **major** (1.1.0 to 2.0.0): what people have stops working as it is: a command, a setting, a
  project or an add-on needs changing by hand.

Several changes that go out together get one new version, the highest any of them needs.

With the change:

1. Set the version in `Cargo.toml` (`[workspace.package]`), `app/package.json` and
   `app/package-lock.json`, and run `cargo check` so `Cargo.lock` follows **(tested)**. Overlay
   plugins have versions of their own.
2. Say what changed in `docs/releases/v<version>.md` **(tested)**, in words for the people who use it.

Publishing it is in [docs/updates.md](docs/updates.md#releasing).

## When the structure changes

Put it in [docs/architecture.md](docs/architecture.md) and here, in the same commit. A file either
page names must be there **(tested)**.
