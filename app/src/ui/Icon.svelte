<script>
  import { ICONS } from "./icons.js";
  let { name, size = 18, width = 1.8 } = $props();
  let icon = $derived(ICONS[name]);
</script>

{#if icon}
  <svg width={size} height={size} viewBox="{icon[0]} {icon[1]} 24 24" fill="none" stroke="currentColor" stroke-width={name === "more" ? 3 : width} stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d={icon[2]} /></svg>
{/if}

<style>svg { flex: none; display: block; }</style>
