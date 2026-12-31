<script>
  // Which scene is on. With pictures, each is a small picture of itself, all of one size.
  import { onMount } from "svelte";
  import ScenePic from "./ScenePic.svelte";
  import { L, pics, tell, watch } from "./live.svelte.js";
  let { pictures = false, on = true } = $props();
  let all = $derived(L.v?.obs.scenes ?? []), seen = $derived(all.filter(s => s !== L.v.scenes.privacy));
  // OBS makes one picture at a time, also for the big one: those that miss first, then one in
  // turn now and then.
  onMount(() => {
    if (!pictures) return;
    let i = 0, last = 0, tried = {};
    return watch(() => {
      if (!on) return null;
      const none = seen.find(s => !pics[s] && (tried[s] ?? 0) < 3);
      if (none) { tried[none] = (tried[none] ?? 0) + 1; return none; }
      if (Date.now() - last < 2500 || !seen.length) return null;
      last = Date.now();
      return seen[i++ % seen.length];
    });
  });
</script>

{#if pictures}
  <div class="strip shots" role="radiogroup" aria-label="Scene">
    {#each all as s (s)}<button role="radio" aria-checked={s === L.v.state.scene} title={s} onclick={() => tell("scene", { name: s })}><i><ScenePic scene={s} /></i><span>{s}</span></button>{/each}
  </div>
{:else}
  <div class="flat" role="radiogroup" aria-label="Scene">
    {#each all as s (s)}<button role="radio" aria-checked={s === L.v.state.scene} title={s} onclick={() => tell("scene", { name: s })}><span>{s}</span></button>{:else}<p class="dim">Shows when OBS is open</p>{/each}
  </div>
{/if}

<style>
  .flat { flex: none; display: grid; grid-template-columns: repeat(auto-fill, minmax(100px, 1fr)); gap: 6px; } .flat p { grid-column: 1 / -1; }
  .flat button { height: 36px; min-width: 0; padding: 0 7px; border-radius: 12px; background: var(--panel); color: var(--dim); font-weight: 600; font-size: 13.5px; display: grid; place-items: center; } .flat button:hover { background: var(--raised); color: var(--text); } .flat [aria-checked="true"], .flat [aria-checked="true"]:hover { background: var(--text); color: var(--page); }
  span { max-width: 100%; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .shots { display: flex; gap: 8px; height: 98px; overflow: auto hidden; scrollbar-width: none; padding: 3px; margin: 0 -3px; }
  .shots button { flex: 1 1 0; min-width: 92px; max-width: 190px; height: 92px; display: flex; flex-direction: column; gap: 5px; border-radius: 14px; text-align: center; color: var(--dim); font-weight: 600; font-size: 13.5px; } .shots button:hover { color: var(--text); }
  .shots i { flex: 1; min-height: 0; border-radius: 14px; overflow: hidden; background: var(--panel); display: grid; place-items: center; color: var(--faint); } .shots button:hover i { background: var(--raised); }
  /* A small window has no room for all in a row, but has some under it. */
  @media (max-width: 1120px) { .shots { display: grid; grid-template-columns: repeat(auto-fill, minmax(124px, 1fr)); height: auto; overflow: visible; } .shots button { max-width: none; } }
  .shots [aria-checked="true"] { color: var(--text); } .shots [aria-checked="true"] i { box-shadow: 0 0 0 3px var(--marigold); }
</style>
