<script>
  // The cuts found in what a clip plays: how sure to be, then markers or real cuts.
  import Dialog from "../../ui/Dialog.svelte";
  import Slide from "../../ui/Slide.svelte";
  import { api, app, doSeq, fail, start, ui } from "../core.svelte.js";
  import { clipById, nameOf } from "../seq.svelte.js";
  const id = ui.scenes, c = clipById(id);
  let found = $state(null), sure = $state(10), looking = $state(false);
  const close = () => (ui.scenes = "");
  const ask = () => api("api/clip/scenes?id=" + encodeURIComponent(id)).then(got => { found = got.found; sure = got.sure; return found; }, e => { fail(e); close(); });
  $effect(() => { ask().then(got => { if (got === null) start("api/clip/scenes", { id }).then(() => (looking = true)); }); });
  $effect(() => { const j = app.job; if (looking && j?.kind === "scenes" && !j.running) { looking = false; if (j.error || j.stopped) close(); else ask(); } });
  let at = $derived((found ?? []).filter(x => x[1] >= sure).map(x => x[0]));
  const go = cut => { close(); doSeq({ do: "scenes", id, at, cut }); };
</script>

<Dialog width={440} label="Cuts in it" {close}>
  <div class="box">
    <h2>{found ? `${at.length || "No"} ${at.length === 1 ? "cut" : "cuts"} in it` : "Looking for the cuts"}</h2><p title={nameOf(c)}>{nameOf(c)}</p>
    <Slide label="How sure" value={sure} min={4} max={40} step={1} say={v => (v < 8 ? "Any change" : v < 16 ? "Likely" : "Only clear cuts")} disabled={!found} ontry={v => (sure = v)} onchange={v => (sure = v)} />
    <footer><button class="btn raised" disabled={!at.length} onclick={() => go(false)}>Put markers there</button><button class="btn next" disabled={!at.length} onclick={() => go(true)}>Cut it there</button></footer>
  </div>
</Dialog>

<style>.box { padding: 24px; display: grid; gap: 14px; } h2 { margin: 0; font: 700 22px var(--head); } p { margin: -10px 0 0; color: var(--dim); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; } footer { display: flex; justify-content: flex-end; gap: 8px; }</style>
