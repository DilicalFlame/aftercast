# The page of the desktop app

Svelte 5, built with Vite into `dist/`, which `crates/ac-app` puts into the program.

```powershell
npm ci
npm run build
cargo run -p ac-app
```

To work on it without rebuilding the program, set `AFTERCAST_APP_PAGE` to the full path of
`app/dist`, leave `npm run dev` running, and press F5 in the window.
