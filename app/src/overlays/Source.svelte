<script>
  // A source of OBS where it is on the picture: its own latest picture, cut and turned as it is.
  import { pics } from "../live/live.svelte.js";
  import Icon from "../ui/Icon.svelte";
  import { box } from "./store.svelte.js";
  let { l, z, pictures } = $props();
  const BLEND = { additive: "plus-lighter", subtract: "difference", screen: "screen", multiply: "multiply", lighten: "lighten", darken: "darken" }; // a browser has no subtract: near it
  let i = $derived(l.item), b = $derived(box(l)), src = $derived(pictures ? pics[i.source] : null);
  let w = $derived(Math.max(1, i.source_w - i.crop[0] - i.crop[1])), h = $derived(Math.max(1, i.source_h - i.crop[2] - i.crop[3]));
</script>

<div style:left="{b.cx - b.w / 2}px" style:top="{b.cy - b.h / 2}px" style:width="{b.w}px" style:height="{b.h}px" style:transform="rotate({b.r}deg)" style:z-index={z} style:mix-blend-mode={BLEND[i.blend]} class:none={!src}>
  {#if src}<img {src} alt="" draggable="false" class:fitted={i.bounds} style={i.bounds ? null : `width:${i.source_w / w * 100}%;height:${i.source_h / h * 100}%;left:${-i.crop[0] / w * 100}%;top:${-i.crop[2] / h * 100}%`} style:transform-origin={i.bounds ? null : `${(i.crop[0] + w / 2) / i.source_w * 100}% ${(i.crop[2] + h / 2) / i.source_h * 100}%`} style:scale="{i.bounds || i.scale_x >= 0 ? 1 : -1} {i.bounds || i.scale_y >= 0 ? 1 : -1}">
  {:else}<Icon name={l.icon} size={Math.min(120, b.h / 3)} />{/if}
</div>

<style>
  div { position: absolute; overflow: hidden; pointer-events: none; } img { position: absolute; max-width: none; } .fitted { inset: 0; width: 100%; height: 100%; object-fit: contain; }
  .none { display: grid; place-items: center; color: #77767a; background: #8881; box-shadow: inset 0 0 0 2px #8884; }
</style>
