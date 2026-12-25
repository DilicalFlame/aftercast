<script>
  // Under the picture: the looks of the chosen overlay, else the scenes, else looks for all.
  import { L, pics } from "../live/live.svelte.js";
  import Icon from "../ui/Icon.svelte";
  import Thumb from "./Thumb.svelte";
  import { ALL, O, SEGMENT, docked, linked, looks, open, picked, plugin, wear, wearAll, worn } from "./store.svelte.js";
  let { scenes } = $props();
  const NAMES = { nvim: "Neovim", clean: "Clean", broadcast: "Broadcast", glass: "Glass", minimal: "Minimal" };
  const HEAD = { question: "How a question looks", brb: "How the break looks", status: "How the status bar looks", alert: "How a Super Chat looks", keys: "How your keys look", chapters: "How a chapter looks", captions: "How captions look", latency: "How the delay looks", now: "How now looks", starting: "How starting soon looks" };
  let one = $derived(picked().length === 1 && picked()[0].overlay ? picked()[0] : null), id = $derived(one?.overlay);
  let list = $derived(one ? (docked(one) ? SEGMENT : looks(id)) : []);
  let on = $derived(id && (docked(one) ? O.d.frames[id].skin || O.d.pack : worn(id)));
  const name = s => plugin(id)?.skins.find(k => k.id === s)?.name ?? NAMES[s] ?? s[0].toUpperCase() + s.slice(1);
</script>

{#if one ? list.length : linked() || O.d.packs.length}
  <div class="strip">
    {#if one}
      <header><h2>{docked(one) ? `${one.name} in the status bar` : HEAD[id] ?? `How ${one.name} looks`}</h2>{#if O.d.frames[id].skin && id !== "alert"}<button title="Wears what all overlays wear" onclick={() => wear(id, "")}>As all the others</button>{/if}</header>
      <div class="cards">{#each list as s (id + s)}<button class="card" class:on={s === on} aria-pressed={s === on} onmouseenter={() => (O.tried = { id, skin: s })} onmouseleave={() => (O.tried = null)} onclick={() => s === O.d.frames[id].skin || wear(id, s)}><Thumb {id} skin={s} bar={docked(one)} /><span>{name(s)}</span></button>{/each}</div>
    {:else if linked() && O.scene !== ALL}
      <header><h2>Scenes</h2></header>
      <div class="cards">{#each scenes as s (s)}<button class="card" class:on={s === O.scene} aria-pressed={s === O.scene} onclick={() => open(s)}><i>{#if s === L.v.scenes.privacy}<Icon name="lock" size={24} />{:else if pics[s]}<img src={pics[s]} alt="" draggable="false">{/if}</i><span>{s}</span></button>{/each}</div>
    {:else}
      <header><h2>One look for all of them</h2></header>
      <div class="cards">{#each O.d.packs as s (s)}<button class="card" class:on={s === O.d.pack} aria-pressed={s === O.d.pack} onclick={() => s === O.d.pack || wearAll(s)}><Thumb id="question" skin={s} /><span>{NAMES[s] ?? s}</span></button>{/each}</div>
    {/if}
  </div>
{/if}

<style>
  .strip { flex: none; min-width: 0; } header { display: flex; align-items: center; justify-content: space-between; height: 34px; padding: 0 2px; } h2 { font-size: 17px; } header button { color: var(--dim); font-weight: 500; font-size: 14px; } header button:hover { color: var(--text); }
  .cards { display: flex; gap: 10px; overflow-x: auto; scrollbar-width: none; padding: 3px 3px 0; margin: 0 -3px; } .card { flex: 1 0 128px; max-width: 186px; min-width: 0; text-align: left; min-height: 0; display: block; } .card > span { display: block; padding: 6px 4px 0; color: var(--dim); font-size: 14px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; } .card:hover span, .card.on span { color: var(--text); } .card.on span { font-weight: 600; }
  i, .card :global(.thumb) { display: grid; place-items: center; aspect-ratio: 16 / 9; border-radius: 12px; overflow: hidden; background: #101116; color: #8b8a88; transition: box-shadow .12s; } .card:hover i, .card:hover :global(.thumb) { box-shadow: 0 0 0 2px var(--hover); } .card.on i, .card.on :global(.thumb) { box-shadow: 0 0 0 3px var(--marigold); } img { width: 100%; height: 100%; object-fit: cover; }
</style>
