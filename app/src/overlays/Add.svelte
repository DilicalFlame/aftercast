<script>
  // What can be put in the scene, one press each: while nothing is chosen there is room for it.
  import Icon from "../ui/Icon.svelte";
  import { O } from "./store.svelte.js";
  let { puts } = $props(); // [{ name, icon, run }]
</script>

{#if puts.length}
  <h3 title={O.scene}>Add to {O.scene}</h3>
  <div>{#each puts as p (p.name)}<button title="Add {p.name}" onclick={p.run}><Icon name={p.icon} size={18} /><span>{p.name}</span></button>{/each}</div>
{/if}

<style>
  h3 { font-size: 15px; margin: 18px 0 8px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  div { display: grid; grid-template-columns: repeat(auto-fill, minmax(86px, 1fr)); gap: 6px; } button { min-width: 0; height: 56px; padding: 2px 4px 0; border-radius: 13px; background: var(--raised); display: flex; flex-direction: column; align-items: center; justify-content: center; gap: 4px; font-weight: 500; font-size: 13px; letter-spacing: -.01em; } button:hover { background: var(--hover); } button > :global(svg) { flex: none; color: var(--dim); } span { max-width: 100%; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
</style>
