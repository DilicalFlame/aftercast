<script>
  // The places it is for besides: each gets the kind of file it takes, in the same export, and says
  // what of this video does not fit there.
  import Icon from "../../ui/Icon.svelte";
  import { have, want } from "./want.svelte.js";
  let left = $derived(have.places.filter(p => p.preset !== want.preset)), ticked = $derived(left.filter(p => want.also.includes(p.id)));
  const turn = id => (want.also = want.also.includes(id) ? want.also.filter(x => x !== id) : [...want.also, id]);
</script>

{#if left.length}
  <div class="set"><span>Also for</span></div>
  <div class="chips">{#each left as p (p.id)}<button aria-pressed={want.also.includes(p.id)} title={p.wrong.join("\n") || null} onclick={() => turn(p.id)}>{p.name}{#if p.wrong.length}<Icon name="warn" size={15} />{/if}</button>{/each}</div>
  {#each ticked as p (p.id)}{#each p.wrong as w}<p>{p.name}: {w.replace(/^./, x => x.toLowerCase())}</p>{/each}{/each}
{/if}

<style>
  .chips { margin: 0 -4px 10px; gap: 4px; } .chips button { height: 34px; padding: 0 13px; } p { margin: 0 2px 8px; color: var(--marigold-text); font-size: 14.5px; }
</style>
