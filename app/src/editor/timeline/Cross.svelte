<script>
  // Where two sounds of a track cross: their curves over each other. The middle is dragged for
  // how long it takes, a right click says in what shape.
  import { app, doSeq, tryDo } from "../core.svelte.js";
  import { change, CURVES, curve } from "../seq.svelte.js";
  import { menu } from "../pop.js";
  // `c`: the later of the two; `a` and `b`: where they cross, in seconds of the video.
  let { c, a, b, x, w, per } = $props();
  const line = (shape, back) => Array.from({ length: 13 }, (_, i) => `${i ? "L" : "M"}${((i / 12) * 100).toFixed(1)} ${(96 - 92 * curve(shape, back ? 1 - i / 12 : i / 12)).toFixed(1)}`).join("");
  function pull(e) {
    if (e.button) return; e.preventDefault(); e.stopPropagation();
    const x0 = e.clientX, was = b - a; let to = null;
    const move = ev => { if (!to && Math.abs(ev.clientX - x0) < 3) return; to = { do: "cross", id: c.id, len: Math.max(0.02, was + (ev.clientX - x0) * per * 2) }; tryDo(to); };
    const up = () => { removeEventListener("pointermove", move); if (to) doSeq(to); };
    addEventListener("pointermove", move); addEventListener("pointerup", up, { once: true });
  }
  const more = e => { e.preventDefault(); e.stopPropagation(); menu(e, Object.entries(CURVES).map(([k, name]) => [name, () => change(c.id, y => { if (k === "even") delete y.cross; else y.cross = k; }), null, (c.cross ?? "even") === k])); };
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div style:left="{x}px" style:width="{w}px" title="They cross for {(b - a).toFixed(2)} s. Drag for how long, right click for the shape" onpointerdown={pull} oncontextmenu={more}>
  {#if (c.cross ?? "even") !== "none"}<svg viewBox="0 0 100 100" preserveAspectRatio="none"><path d={line(c.cross, true)} /><path d={line(c.cross, false)} /></svg>{/if}
</div>

<style>
  div { position: absolute; z-index: 3; top: 0; bottom: 8px; cursor: ew-resize; touch-action: none; border-radius: 6px; background: color-mix(in srgb, var(--marigold) 16%, transparent); }
  svg { width: 100%; height: 100%; display: block; } path { fill: none; stroke: var(--marigold-text); stroke-width: 2; vector-effect: non-scaling-stroke; }
</style>
