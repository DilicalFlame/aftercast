<script>
  // A caption on the timeline: what it says, a dot when it was changed by hand, and a bar when it
  // is quick to read.
  import { caps, changed, saysOf } from "../captions.svelte.js";
  let { clip: c } = $props();
  let level = $derived(caps.all.find(x => x.id === c.id)?.level ?? 0);
</script>

<span class:own={changed(c)}>{saysOf(c)}</span>{#if level}<i class="l{level}"></i>{/if}

<style>
  span { display: block; padding: 0 7px; line-height: 26px; font-size: 13px; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; font-family: Figtree, var(--hindi), sans-serif; pointer-events: none; }
  .own::before { content: ""; display: inline-block; width: 6px; height: 6px; border-radius: 50%; background: var(--sky); margin-right: 5px; vertical-align: 2px; }
  i { position: absolute; left: 0; right: 0; bottom: 0; height: 3px; background: var(--marigold); } .l2 { background: var(--red); }
</style>
