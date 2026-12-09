# The editor's page

`aftercast editor` serves one page, `../src/editor.html`, embedded in the binary. That file is
built from the Svelte parts here and is kept in git, so building aftercast needs no Node.

```
npm install
npm run build     # writes ../src/editor.html
npm run dev       # the same, again at every change
```

To see a change without building aftercast again, run the editor with
`AFTERCAST_EDITOR_PAGE=<path to>/crates/aftercast/src/editor.html`: the page is then read from
that file at every load.

`src/core.svelte.js` holds what the page knows (the project, the settings, the running job) and
what changes it; the `.svelte` files draw from it and draw again when it changes. `wave.js`
paints the two waveforms, `menus.js` has the menus and the keys.
