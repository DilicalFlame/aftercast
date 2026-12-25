<script>
  let { value, pick, size = 44 } = $props();
  const NAMES = { sky: "Blue", rose: "Pink", moss: "Green", marigold: "Yellow" };
</script>

<div role="radiogroup" aria-label="Colour" style:gap="{size > 30 ? 12 : 8}px">
  {#each Object.entries(NAMES) as [c, name]}
    <button role="radio" aria-checked={value === c} aria-label={name} title={name} style:--c="var(--{c})" style:width="{size}px" style:height="{size}px" style:--w="{size > 30 ? 4 : 3}px" onclick={() => pick(c)}></button>
  {/each}
</div>

<style>
  div { display: flex; }
  button { border-radius: 50%; background: var(--c); }
  button[aria-checked="true"] { box-shadow: inset 0 0 0 var(--w) var(--text); }
</style>
