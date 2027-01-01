<script>
  // A way in as long as it is, over the cut it belongs to. Its ends are dragged for the length.
  import { choose, live, said, trans, change, wayOf } from "../seq.svelte.js";
  import { ui } from "../core.svelte.js";
  let { c, x, w, per, top, high } = $props(); // c: the clip that comes, x and w: in pixels
  const { ontry, onchange } = live((d, how) => change(c.id, y => { y.into = said({ ...trans(y.into), d }); }, how));
  function drag(e, end) {
    if (e.button) return; e.stopPropagation(); e.preventDefault(); choose(c.id); ui.join = c.id;
    const was = trans(c.into), x0 = e.clientX; let d = null;
    // In the middle of the cut, both ends move.
    const move = ev => { const by = (ev.clientX - x0) * per * (end ? 1 : -1) * (was.ahead === 0.5 ? 2 : 1); d = Math.round(Math.max(0.1, Math.min(3, was.d + by)) * 20) / 20; ontry(d); };
    addEventListener("pointermove", move); addEventListener("pointerup", () => { removeEventListener("pointermove", move); if (d != null) onchange(d); }, { once: true });
  }
  let ahead = $derived(trans(c.into)?.ahead ?? 0);
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<i class="band" style:left="{x}px" style:width="{w}px" style:top="{top}px" style:height="{high}px" title="{wayOf(c.into)}. Drag an end for its length">
  {#if ahead > 0}<b onpointerdown={e => drag(e, 0)}></b>{/if}{#if ahead < 1}<b class="end" onpointerdown={e => drag(e, 1)}></b>{/if}
</i>

<style>
  .band { position: absolute; z-index: 1; pointer-events: none; border-radius: 7px; background: linear-gradient(to top right, transparent 49%, color-mix(in srgb, var(--text) 45%, transparent) 50%, transparent 51%), color-mix(in srgb, var(--ink) 38%, transparent); }
  b { position: absolute; left: -2px; top: 0; bottom: 0; width: 8px; cursor: ew-resize; pointer-events: auto; touch-action: none; } .end { left: auto; right: -2px; } b:hover { background: var(--marigold); border-radius: 4px; }
</style>
