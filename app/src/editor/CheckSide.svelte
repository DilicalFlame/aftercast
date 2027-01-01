<script>
  // Beside what Check found: where it is, what it saves, and the keys for doing it quickly.
  import { keyOf } from "../ui/actions.svelte.js";
  import { app, ui, skipped, clock, toEdit, kept, load } from "./core.svelte.js";
  import { laid, scenesTrack, media, clipUrl } from "./seq.svelte.js";
  import Icon from "../ui/Icon.svelte";
  let P = $derived(app.P), it = $derived(P.items[ui.review]);
  let saves = $derived(it.kind === "mark" ? 0 : kept(it.first, it.last).reduce((s, c) => s + c.e - c.s, 0));
  let c = $derived(app.Q && laid(scenesTrack()).find(x => toEdit(it.at) >= x.a && toEdit(it.at) < x.b)?.c);
  let face = $derived(!c ? "" : c.asset && media(c)?.thumb ? `asset/thumb/${c.asset}` : media(c)?.kind === "image" ? clipUrl(c) : "");
  function unskip() { skipped.clear(); localStorage.removeItem("skipped:" + P.folder); load(); }
</script>

<aside class="panel" aria-label="About it">
  {#if face}<img src={face} alt="">{/if}
  <dl><dt>Starts at</dt><dd>{clock(toEdit(it.at), 0)}</dd>{#if saves}<dt>Saves</dt><dd>{saves.toFixed(1)} s</dd><dt>All of it after</dt><dd>{clock(P.length - saves, 0)}</dd>{/if}</dl>
  <h3>Without the mouse</h3>
  <dl>{#each [["Cut it", "check-cut"], ["Keep it", "check-keep"], ["Play it", "check-play"], ["Next", "check-next"], ["Back", "check-back"], ["Undo", "undo"]] as [n, id]}{#if keyOf(id)}<dt>{n}</dt><dd><kbd>{keyOf(id)}</kbd></dd>{/if}{/each}</dl>
  <span class="grow"></span>
  {#if skipped.size}<button class="btn small raised" onclick={unskip}><Icon name="eye" size={18} />Show {skipped.size} you kept</button>{/if}
</aside>

<style>
  aside { border-radius: 24px; background: var(--panel); padding: 14px; display: flex; flex-direction: column; align-items: stretch; min-height: 0; overflow-y: auto; } img { width: 100%; aspect-ratio: 2.1; object-fit: cover; border-radius: 16px; }
  dl { display: grid; grid-template-columns: 1fr auto; margin: 8px 2px; align-items: center; } dt { color: var(--dim); line-height: 30px; } dd { margin: 0; text-align: right; font-weight: 600; font-variant-numeric: tabular-nums; } h3 { font: 600 16px var(--ui); margin: 8px 2px 0; }
  kbd { font: 600 13.5px var(--ui); background: var(--raised); border-radius: 7px; padding: 3px 8px; } .btn { align-self: flex-start; }
</style>
