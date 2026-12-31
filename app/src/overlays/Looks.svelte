<script>
  // The looks of the chosen overlay, as small pictures of it; with none chosen, one for all.
  import Thumb from "./Thumb.svelte";
  import { O, SEGMENT, docked, looks, plugin, wear, wearAll, worn } from "./store.svelte.js";
  let { l = null } = $props();
  const NAMES = { nvim: "Neovim", clean: "Clean", broadcast: "Broadcast", glass: "Glass", minimal: "Minimal" };
  let id = $derived(l?.overlay), bar = $derived(!!l && docked(l));
  let list = $derived(!l ? O.d.packs : bar ? SEGMENT : looks(id));
  let on = $derived(!l ? O.d.pack : bar ? O.d.frames[id].skin || O.d.pack : worn(id));
  const name = s => plugin(id)?.skins.find(k => k.id === s)?.name ?? NAMES[s] ?? s[0].toUpperCase() + s.slice(1);
  const take = s => { if (!l) { if (s !== O.d.pack) wearAll(s); } else if (s !== O.d.frames[id].skin) wear(id, s); };
</script>

{#if list.length}
  <header><h3>{l ? "Look" : "One look for all"}</h3>{#if l && O.d.frames[id].skin && id !== "alert"}<button title="Wears what all overlays wear" onclick={() => wear(id, "")}>As all the others</button>{/if}</header>
  <div class="cards">{#each list as s (id + s)}<button class="card" class:on={s === on} aria-pressed={s === on} onmouseenter={() => l && (O.tried = { id, skin: s })} onmouseleave={() => (O.tried = null)} onclick={() => take(s)}><Thumb id={id ?? "question"} skin={s} {bar} /><span>{name(s)}</span></button>{/each}</div>
{/if}

<style>
  header { display: flex; align-items: center; justify-content: space-between; height: 34px; margin-top: 8px; } h3 { font-size: 15px; } header button { min-height: 0; color: var(--dim); font-weight: 500; font-size: 14px; } header button:hover { color: var(--text); }
  .cards { display: grid; grid-template-columns: repeat(auto-fill, minmax(104px, 1fr)); gap: 10px; margin-bottom: 14px; } .card { min-width: 0; min-height: 0; display: block; text-align: left; } .card > span { display: block; padding: 6px 4px 0; color: var(--dim); font-size: 14px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; } .card:hover span, .card.on span { color: var(--text); } .card.on span { font-weight: 600; }
  .card :global(.thumb) { aspect-ratio: 16 / 9; border-radius: 12px; overflow: hidden; background: #101116; transition: box-shadow .12s; } .card:hover :global(.thumb) { box-shadow: 0 0 0 2px var(--hover); } .card.on :global(.thumb) { box-shadow: 0 0 0 3px var(--marigold); }
</style>
