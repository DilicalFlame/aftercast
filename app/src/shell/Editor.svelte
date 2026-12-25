<script module>
  // The open projects, by name: what the tab does for its page, and the page for its tab.
  const open = (window.editors = new Map());
</script>

<script>
  import { onDestroy } from "svelte";
  import { read } from "./places.js";
  import { go, name, shell } from "./shell.svelte.js";
  let { id, place, on } = $props();
  let at = $derived(read(place));
  const project = read(place).rest[0];
  let page = $state.raw(null); // { asked(part, q), shown(on) }, once it is there
  open.set(project, {
    go,
    ready: p => (page = p),
    title: t => name(id, t),
    busy: part => { const t = shell.tabs.find(t => t.id === id); if (t) t.busy = part; }, // how far its work is, 0 to 1, or null
    key: e => window.dispatchEvent(new KeyboardEvent("keydown", { key: e.key, ctrlKey: e.ctrlKey, shiftKey: e.shiftKey })),
  });
  onDestroy(() => open.delete(project));
  $effect(() => page?.asked(at.rest[1], at.q)); // a link into it: "editor/ep2/spelling?t=8"
  $effect(() => page?.shown(on));
</script>

<iframe title={project} src="/editor.html?p={encodeURIComponent(project)}"></iframe>

<style>iframe { display: block; width: 100%; height: 100%; border: 0; }</style>
