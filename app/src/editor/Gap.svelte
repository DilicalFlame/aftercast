<script>
  // One pause: how long it is, and how long it plays when that differs.
  let { x, plain = false } = $props();
</script>

<button class="pz" class:own={x.own} data-gap="{x.g[0]},{x.g[1]}" title="The pause here. Click to set it by itself">{#if x.alt && !plain}<s>{x.quiet.toFixed(1)}</s> {x.left.toFixed(1)} s{:else if plain && !x.alt}as it is{:else}{(plain ? x.left : x.quiet).toFixed(1)} s{/if}</button>

<style>
  .pz { font-size: 14px; color: var(--dim); padding: 1px 6px; border-radius: 8px; white-space: nowrap; font-variant-numeric: tabular-nums; }
  .pz:hover { background: var(--hover); color: var(--text); } .own { color: var(--sky-text); } s { color: var(--faint); }
</style>
