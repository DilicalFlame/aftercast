<script module>
  // The open projects, by their tab: what the tab does for its page, and the page for its tab.
  const open = (window.editors = new Map());
</script>

<script>
  import { onDestroy } from "svelte";
  import { read } from "./places.js";
  import { api, pathsOf } from "../lib/api.js";
  import { changed, close, fail, go, name, shell } from "./shell.svelte.js";
  let { id, place, on } = $props();
  let at = $derived(read(place));
  const { rest: [project], q: { film } } = read(place); // film: the one video this tab is for
  let frame = $state(), page = $state.raw(null); // { asked(part, q), shown(on) }, once it is there
  const held = []; // put there before its page was
  open.set(id, {
    go,
    ready: p => { page = p; held.splice(0).forEach(p.put); },
    put: a => (page ? page.put(a) : held.push(a)), // a file of the library, onto its timeline
    acts: () => page?.actions?.() ?? [], act: a => { frame.focus(); return page?.act(a); }, // for Ctrl K; the keys are the project's again
    title: (t, icon) => name(id, t, icon),
    busy: part => { const t = shell.tabs.find(t => t.id === id); if (t) t.busy = part; }, // how far its work is, 0 to 1, or null
    key: e => window.dispatchEvent(new KeyboardEvent("keydown", { key: e.key, code: e.code, altKey: e.altKey, ctrlKey: e.ctrlKey, shiftKey: e.shiftKey })),
    paths: pathsOf, // where the files of a drop are: only the app's own page can ask
    move: slug => api("/api/projects/move", { name: project, series: slug }).then(({ name: now }) => { close(id); go(`editor/${now}/prepare`); changed(); }, fail),
  });
  onDestroy(() => open.delete(id));
  $effect(() => page?.asked(at.rest[1], at.q)); // a link into it: "editor/ep2/spelling?t=8"
  $effect(() => page?.shown(on));
</script>

<iframe bind:this={frame} title={project} src="/editor.html?p={encodeURIComponent(project)}{film ? "&t=" + film : ""}"></iframe>

<style>iframe { display: block; width: 100%; height: 100%; border: 0; }</style>
