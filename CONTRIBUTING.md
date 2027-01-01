# Working on Aftercast

[How it is put together](docs/architecture.md) says what is where.

## Build and run

You need Rust, Node with pnpm, and Windows. The page goes into the program, so it is built first:

```powershell
pnpm --dir app install --frozen-lockfile
pnpm --dir app run build
cargo run -p aftercast -- --help   # the command line
cargo run -p ac-tui                # with the terminal app
cargo run -p ac-app                # the desktop app
pnpm local                         # the desktop app as a release, beside the installed one
```

Try things on a home of your own, not on your recordings: set `AFTERCAST_HOME` to an empty folder and
run `aftercast init`. `aftercast rehearse --mock fixtures/basic` is a whole session with a pretend
OBS and YouTube.

To look at the pages in a browser, without the window of the app:
`cargo run -p aftercast --example page -- 7990` serves `app/dist` with what the engine answers.

## Before you send it

```powershell
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
pnpm --dir app test
pnpm --dir app run names
```

- Every change raises the version and says what changed in `docs/releases/`: see
  [AGENTS.md](AGENTS.md).
- A new way to do something goes into the core first, as a command or a `Command`, and then into the
  apps. What only one of them can do is a mistake.
- Nothing in the apps moves when it is picked or hovered.
- Commits are small and each one builds: `fix(editor): ...`, `feat(app): ...`, `perf(live): ...`.
