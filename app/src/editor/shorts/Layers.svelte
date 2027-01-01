<script>
  // The layers of an upright short, the front one first, and the stretches each shows in.
  import Icon from "../../ui/Icon.svelte";
  import { fills } from "./frame.js";
  let { it, frame } = $props();
  let layers = $derived(frame.layers);
  let held = $state(null); // a layer's row in hand: {k, dy, slot}
  function lift(e, k) { // a row slid between the others: in front of or behind them
    if (e.button || e.target.closest("button")) return;
    const rows = [...e.currentTarget.parentElement.querySelectorAll(".layrow")], boxes = rows.map(r => r.getBoundingClientRect());
    const y0 = e.clientY, d0 = rows.indexOf(e.currentTarget), n = rows.length;
    // On the window: the pointer leaves the row at once when it is taken near its edge.
    const move = ev => {
      if (!held) { if (Math.abs(ev.clientY - y0) < 5) return; document.activeElement?.blur(); getSelection()?.removeAllRanges(); }
      ev.preventDefault();
      let slot = boxes.findIndex(b => ev.clientY < b.top + b.height / 2); if (slot < 0) slot = n;
      held = { k, dy: ev.clientY - y0, slot: slot === d0 || slot === d0 + 1 ? -1 : slot }; // beside itself is no move
    };
    const done = () => {
      removeEventListener("pointermove", move); removeEventListener("pointerup", done); removeEventListener("pointercancel", done);
      const h = held; held = null;
      if (!h || h.slot < 0) return;
      const shown = layers.map((_, i) => i).reverse(), [mine] = shown.splice(d0, 1); // the rows show the front first
      shown.splice(h.slot > d0 ? h.slot - 1 : h.slot, 0, mine);
      const order = shown.reverse(); frame.ly = order.indexOf(k); frame.keep(order.map(i => layers[i]));
    };
    addEventListener("pointermove", move); addEventListener("pointerup", done); addEventListener("pointercancel", done);
  }
</script>

<header><h2>Layers</h2><button class="tool" aria-label="Add a layer" title="Add a layer" onclick={frame.addLayer}><Icon name="plus" size={18} /></button></header>
<div class="layers">
  {#each layers.map((l, k) => [l, k]).reverse() as [l, k], d (k)}
    {#if held?.slot === d}<i class="drop"></i>{/if}
    <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
    <div class="layrow" class:away={!frame.here(l)} class:on={k === frame.ly} class:lifted={held?.k === k} style:transform={held?.k === k ? `translateY(${held.dy}px)` : null} title="Slide it up to bring it to the front" onclick={() => { frame.ly = k; frame.kp = 0; }} onpointerdown={e => lift(e, k)}>
      <input type="text" aria-label="Its name" value={l.name ?? ""} onchange={e => frame.setLayer(k, { name: e.target.value })}>
      <button class="tool" class:lit={l.only} aria-pressed={!!l.only} aria-label="Hide it in the other layers" title="Hide it in the other layers, so it is not seen twice" onclick={() => frame.setLayer(k, { only: !l.only || undefined })}><Icon name="eyeoff" size={16} /></button>
      <button class="tool" aria-label="Take this layer out" title="Take it out" disabled={layers.length < 2} onclick={() => frame.dropLayer(k)}><Icon name="trash" size={16} /></button></div>
  {/each}
  {#if held?.slot === layers.length}<i class="drop"></i>{/if}
</div>
{#if !fills(frame.mine)}<button class="quiet" title="Some of the frame is black now" onclick={() => frame.fillFrame()}><Icon name="fit" size={16} />Fill the frame</button>{/if}
{#if it.ranges.length > 1 && layers[frame.ly]}{@const l = layers[frame.ly]}<div class="set"><span title="The stretches it shows in">Shows in</span><div class="chips small"><button aria-pressed={!l.picked} onclick={() => frame.showIn(null)}>All</button>{#each it.ranges as r, i}<button aria-pressed={!!l.picked && !!r.with?.includes(l.id)} aria-label="Stretch {i + 1}" onclick={() => frame.showIn(i)}>{i + 1}</button>{/each}</div></div>{/if}

<style>
  .lit { color: var(--marigold-text) !important; }
  .layers { display: grid; gap: 4px; } .layrow { position: relative; display: flex; align-items: center; height: 42px; padding: 0 4px 0 6px; border-radius: 12px; background: var(--raised); cursor: grab; touch-action: none; }
  .layrow input { flex: 1; min-width: 0; border: 0; background: none; outline: none; font-weight: 500; padding: 0 8px; } .layrow.on { box-shadow: inset 0 0 0 2px var(--marigold); } .layrow.away { opacity: .5; }
  .layrow.lifted { z-index: 5; pointer-events: none; box-shadow: 0 8px 22px rgb(0 0 0 / .45); } .drop { height: 3px; border-radius: 2px; background: var(--marigold); } .set .chips { gap: 0; } .quiet { align-self: flex-start; margin-left: -8px; }
</style>
