# The page of the desktop app

Svelte 5, built with Vite into `dist/`, which `crates/ac-app` puts into the program.

```powershell
pnpm install --frozen-lockfile
pnpm run build
cargo build -p aftercast
cargo run -p ac-app
```

To use the code as it is now beside the installed Aftercast, run `pnpm local` in the
top folder. It builds what changed
and opens it, with the same projects and settings. Have a session going in one of the two only.

To work on it without rebuilding the program, set `AFTERCAST_APP_PAGE` to the full path of
`app/dist`, leave `pnpm run dev` running, and press F5 in the window.

The app is `index.html` and `src/`. The editor of one project is a page of its own, `editor.html` and
`src/editor/`, shown in a frame in that project's tab: `core.svelte.js` holds what it knows (the
project, the timeline, the running job) and what changes it, the `.svelte` files draw from it. All its
addresses are relative to `/p/<project>/`.
