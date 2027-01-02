<script>
  // Where the export goes: one to press for each, and the other kinds of file under More.
  import Icon from "../../ui/Icon.svelte";
  import { choose, have, want } from "./want.svelte.js";
  let { picture } = $props();
  let fits = $derived(have.presets.filter(p => picture || !p.picture)), cards = $derived(fits.filter(p => !p.more)), more = $derived(fits.filter(p => p.more));
  let other = $derived(more.find(p => p.id === want.preset)), open = $state(false);
</script>

<div class="chips" role="radiogroup" aria-label="Where it goes">
  {#each cards as p (p.id)}<button role="radio" aria-checked={want.preset === p.id} title={p.for} onclick={() => { choose(p.id); open = false; }}>{p.name}</button>{/each}
  <button role="radio" aria-checked={!!other} title={other?.for ?? "Every other kind of file"} onclick={() => (open = !open)}>{other?.name ?? "More"}<span class={{ turned: open }}><Icon name="down" size={15} /></span></button>
</div>
{#if open}
  <div class="kinds">{#each more as p (p.id)}<button aria-pressed={want.preset === p.id} onclick={() => { choose(p.id); open = false; }}><b>{p.name}</b><small>{p.for}</small></button>{/each}</div>
{/if}

<style>
  .chips { margin: 0 -4px 10px; gap: 4px; } .chips button { height: 34px; padding: 0 13px; max-width: 100%; } .chips span { display: grid; } .turned { transform: rotate(180deg); }
  .kinds { display: grid; margin: 0 -8px 12px; } .kinds button { display: grid; text-align: left; padding: 7px 10px; border-radius: 12px; } .kinds button:hover { background: var(--raised); } .kinds button[aria-pressed="true"] { background: var(--raised); }
  .kinds b { font-weight: 600; } .kinds small { color: var(--dim); font-size: 13.5px; line-height: 1.35; }
</style>
