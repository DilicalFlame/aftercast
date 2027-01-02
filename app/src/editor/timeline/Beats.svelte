<script>
  // The beats of a piece of music, as marks at the foot of its clip: a bar's first is taller.
  // From further away only the bars are drawn, and then none.
  import { beatsOf } from "../seq/music.svelte.js";
  // `x`: where the clip begins, in pixels; `start`: the second of the video at the left edge.
  let { clip, x, start, per, W } = $props();
  let all = $derived(beatsOf(clip)), apart = $derived(all.length > 2 ? (all[2].at - all[1].at) / per : 0);
  let line = $derived.by(() => {
    if (apart < 2.2) return "";
    return all.filter(b => b.bar || apart > 7).map(b => [(b.at - start) / per, b.bar]).filter(([p]) => p > 0 && p < W).map(([p, bar]) => `M${(p - x - 1).toFixed(1)} 9V${bar ? 0 : 4.5}`).join("");
  });
</script>

{#if line}<svg aria-hidden="true"><path d={line} /></svg>{/if}

<style>
  svg { position: absolute; left: 0; bottom: 0; width: 100%; height: 9px; pointer-events: none; } path { stroke: var(--marigold-text); stroke-width: 1.4; opacity: .75; }
</style>
