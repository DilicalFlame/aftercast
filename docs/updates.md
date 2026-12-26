# How Aftercast updates itself

Aftercast is installed once. After that the app finds newer versions on its own, brings them
down in the background, and puts one in when you press **Update**. The app, the `aftercast`
command and, if you have it, the terminal app are always replaced together, so they never differ
in version.

## What you see

1. A little after it opens, and then once a day, the app asks GitHub for the newest version.
2. When there is one, it is downloaded while you work. **Settings, This computer** shows how far
   it is (`aftercast open update` goes straight there).
3. Once it is here, a yellow **Update** button appears at the top of the window.
4. Press it, and press **Update** on the page. The window closes, a small bar runs, and the app
   opens again with the tabs you had and says which version it is.

Nothing is installed before you press it. If you never do, you keep the version you have.

### When it waits

The button waits while something would be cut off:

- a stream, a recording or a rehearsal is on, started in the app or in a terminal;
- an export, Prepare or another long job is running in a project.

It works again when that is done. A terminal that only has `aftercast` open, or an assistant
using `aftercast mcp`, does not hold it up: it goes on with the old version until it is closed.

### The terminal app

The installer asks whether you want it, and an update keeps what you chose. To add it or take it
out, open the installer again. Version 1.0.0 always had it, so who updates from there keeps it.

### What is kept

Everything. Your projects, recordings, settings, library and add-ons are in your aftercast home
(`aftercast` in your user folder, or where `AFTERCAST_HOME` points), and the installer never
opens that folder. Keys and passwords are in Windows' own Credential Manager. Taking Aftercast
off the computer leaves both where they are.

### Turning it off

**Settings, This computer, Get newer versions**, or in `aftercast.toml`:

```toml
[app]
updates = false
```

**Look now** on the same page still works when you want it.

### By hand

Download the newest `Aftercast_<version>_x64-setup.exe` from the
[releases](https://github.com/DilicalFlame/aftercast/releases/latest) and run it over the one you
have. The result is the same. A copy built with `cargo` does not update itself: pull and build
again.

### If something goes wrong

- *Looking for a newer one did not work*: the computer is offline, or GitHub is. It tries again the
  next day, or at **Look now**.
- *The download was cut off*: it begins again at the next look. Half a file is never run.
- *The new version does not start*: run the installer of the version before it from the releases
  page. Settings made by a newer version may not be known to an older one; the app then says which
  line of `aftercast.toml` it does not know, and changes nothing.
- The app writes what it did to `logs/` in your home.

## Why it is safe

Each installer is signed with a key that only the maintainer and the release workflow have. The
app carries the other half of the key and checks the signature before it runs anything, so a file
changed on the way, or put in its place, is refused. This is separate from Windows' own code
signing, which Aftercast does not have yet: the first time you install it, SmartScreen may say the
publisher is unknown.

The app sends nothing but the request for the file ([privacy](../PRIVACY.md)).

## For maintainers

### The parts

| Part | Where |
|---|---|
| Looking, downloading, waiting, installing | `crates/ac-app/src/update.rs` |
| The page | `app/src/settings/Newer.svelte`, `app/src/shell/update.svelte.js` |
| The address and the public key | `crates/ac-app/tauri.conf.json` |
| What the installer does beside Tauri's steps: the path, programs in use, the terminal app | `crates/ac-app/installer.nsh`, `path.ps1` |
| How the installer looks and what it says, and the page that asks about the terminal app | `crates/ac-setup`, `crates/ac-app/installer.look.nsh`, `look.ps1` |
| Building the installer and `latest.json` | `crates/ac-app/ship.ps1` (`pnpm --dir app run installer`) |
| Trying install, update and removal on a clean Windows | `crates/ac-app/try-update.ps1`, workflow `installer` |

The programs: `aftercast.exe` (`crates/aftercast`) is the engine and the command, and always goes
in with `aftercast-app.exe` (`crates/ac-app`). `aftercast-tui.exe` (`crates/ac-tui`) is the same
command with the terminal app in it; `aftercast` hands over to it when it is there
(`crates/aftercast/src/screen.rs`). Without a window, `/S /TUI=1` puts it in and `/S /TUI=0`
leaves it out.

To see every page of the installer without installing anything, build the pretend one with
`crates/ac-app/look.ps1` and then `makensis <this folder>/crates/ac-setup/try.nsi` (Tauri keeps
`makensis` in `%LOCALAPPDATA%/tauri/NSIS`), and open `target/try-setup.exe`. It writes
`target/try-remove.exe`, the pages of the remover.

Installed copies read `latest.json` of the newest release. It names the version, the address of
the installer and its signature.

### Releasing

1. Set the version in `Cargo.toml` (`[workspace.package]`) and `app/package.json`, run
   `cargo check` so `Cargo.lock` follows, and write `docs/releases/v<version>.md`.
2. Commit, push, and wait for the `check` workflow. If the installer changed, run `installer` too:
   `gh workflow run installer`.
3. `git tag -a v<version> -m "Aftercast <version>"` and `git push origin v<version>`. The `release` workflow builds, signs and
   publishes. Installed copies find it within a day.

A setting that is renamed or removed must still be read for one version, since an installed copy
meets an older `aftercast.toml` at every update.

### Taking one back

Delete the release: the one before it is the newest again, and nobody new gets the bad one. Those
who have it already only move forward, so follow it with a higher version.

### The key

The private key is the repository secret `TAURI_SIGNING_PRIVATE_KEY`. It is not in the repository
and never may be. **Keep a copy somewhere safe**: without it no installed copy can ever be updated
again, and everyone has to install by hand once more. Without it, `ship.ps1` makes an installer that works
but cannot be offered as an update. To build a signed one yourself:

```powershell
$env:TAURI_SIGNING_PRIVATE_KEY = Get-Content ~/.tauri/aftercast.key -Raw
$env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD = ""
./crates/ac-app/ship.ps1
```
