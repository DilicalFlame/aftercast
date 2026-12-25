<script>
  // One of a few, behind its name: options [[value, label]].
  import Icon from "./Icon.svelte";
  import { menu } from "./Menu.svelte";
  let { value, options, pick, label } = $props();
  let me;
</script>

<button bind:this={me} class="choose" aria-label={label} aria-haspopup="menu" onclick={e => menu(e, options.map(([v, l]) => [l, () => pick(v), { on: v === value }]), { under: me })}>
  {options.find(o => o[0] === value)?.[1] ?? value}<Icon name="down" size={16} />
</button>

<style>
  .choose { display: inline-flex; align-items: center; gap: 8px; height: 36px; padding: 0 8px; border-radius: 11px; font-weight: 600; white-space: nowrap; }
  .choose:hover { background: var(--raised); }
  .choose :global(svg) { color: var(--dim); }
</style>
