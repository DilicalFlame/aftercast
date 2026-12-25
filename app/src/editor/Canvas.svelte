<script>
  // The canvas as a design tool has it: zoomed about the pointer, moved about, with rulers
  // in the frame's own pixels. What is on it is the children.
  import Icon from "../ui/Icon.svelte";
  import { ui } from "./core.svelte.js";
  import { tlx, setSnap } from "./seq.svelte.js";
  let { size, children } = $props();
  let cw = $state(0), ch = $state(0), fw = $state(0), fh = $state(0), box = $state();
  let zoom = $state(1), pan = $state([0, 0]);
  let rulers = $state(localStorage.getItem("rulers") === "on");

  const fit = () => { zoom = ui.moving ? 0.75 : 1; pan = [0, 0]; };
  $effect(() => { ui.moving; fit(); }); // moving something about, there is room round the frame
  let away = $derived(ui.moving || zoom !== 1 || pan[0] !== 0 || pan[1] !== 0);
  function about(z, x, y) { // zoomed to `z` with the point (x, y) from the middle staying put
    z = Math.max(0.25, Math.min(8, z));
    const k = z / zoom;
    pan = [x - (x - pan[0]) * k, y - (y - pan[1]) * k]; zoom = z;
  }
  function wheel(e) {
    if (e.target.closest(".burn .cap, .burn .key")) return; // the wheel sizes words
    e.preventDefault();
    const r = box.getBoundingClientRect();
    if (e.ctrlKey || e.metaKey) about(zoom * Math.exp(-e.deltaY / 300), e.clientX - r.left - cw / 2, e.clientY - r.top - ch / 2);
    else pan = e.shiftKey ? [pan[0] - e.deltaY, pan[1]] : [pan[0] - e.deltaX, pan[1] - e.deltaY];
  }
  function drag(e) { // the middle button moves the canvas
    if (e.button !== 1) return;
    e.preventDefault(); e.stopPropagation();
    const x = e.clientX - pan[0], y = e.clientY - pan[1];
    const move = ev => (pan = [ev.clientX - x, ev.clientY - y]);
    addEventListener("pointermove", move);
    addEventListener("pointerup", () => removeEventListener("pointermove", move), { once: true });
  }
  // A wheel heard by `onwheel` cannot be stopped from scrolling the page.
  const listen = el => { el.addEventListener("wheel", wheel, { passive: false }); return () => el.removeEventListener("wheel", wheel); };

  // Where the frame begins on the screen, and how many screen pixels one of its own takes.
  let left = $derived(cw / 2 - (fw * zoom) / 2 + pan[0]), top = $derived(ch / 2 - (fh * zoom) / 2 + pan[1]);
  let per = $derived((fw * zoom) / size[0]);
  let step = $derived([10, 25, 50, 100, 200, 500, 1000, 2000].find(s => s * per >= 48) ?? 5000);
  const marks = (from, length) => {
    if (!per) return [];
    const out = [];
    for (let v = Math.ceil(-from / per / step) * step; from + v * per < length; v += step) out.push([v, from + v * per]);
    return out;
  };
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div class="cfit" class:away class:ruled={rulers && away} bind:this={box} bind:clientWidth={cw} bind:clientHeight={ch} onpointerdowncapture={drag} {@attach listen}>
  <div class="cframe" bind:clientWidth={fw} bind:clientHeight={fh} style:--aspect={size[0] / size[1]} style:--z={zoom} style:translate="{pan[0]}px {pan[1]}px" style:scale={zoom}>
    {@render children()}
  </div>
  {#if away}
    {#if rulers}
      <svg class="across" aria-hidden="true">{#each marks(left, cw) as [v, x]}<line x1={x} x2={x} y1="14" y2="20" /><text x={x + 4} y="13">{v}</text>{/each}<line class="edge" x1={left} x2={left + size[0] * per} y1="19" y2="19" /></svg>
      <svg class="down" aria-hidden="true">{#each marks(top, ch) as [v, y]}<line y1={y} y2={y} x1="14" x2="20" /><text transform="translate(12 {y - 4}) rotate(-90)">{v}</text>{/each}<line class="edge" y1={top} y2={top + size[1] * per} x1="19" x2="19" /></svg>
    {/if}
    <div class="bar">
      <button class="tool" aria-pressed={tlx.snap} title="Line things up as they move (hold Alt: not this once)" aria-label="Line things up" onclick={() => setSnap(!tlx.snap)}><Icon name="magnet" size={18} /></button>
      <button class="tool" aria-pressed={rulers} title="Rulers" aria-label="Rulers" onclick={() => { rulers = !rulers; localStorage.setItem("rulers", rulers ? "on" : "off"); }}><Icon name="ruler" size={18} /></button>
      <button class="tool" title="Fit it again" aria-label="Fit it again" onclick={() => { zoom = 1; pan = [0, 0]; ui.moving = false; }}><Icon name="fit" size={18} /></button>
      <button class="tool" title="The whole screen" aria-label="The whole screen" onclick={() => (document.fullscreenElement ? document.exitFullscreen() : box.requestFullscreen())}><Icon name="full" size={18} /></button>
    </div>
    <button class="zoom" title="Ctrl and the wheel come closer, the wheel or the middle button moves it. Click for its full size." onclick={() => { zoom = 1; pan = [0, 0]; }}>{Math.round(zoom * 100)}%</button>
  {/if}
</div>

<style>
  .cfit { position: relative; width: 100%; height: 100%; min-width: 0; min-height: 0; display: grid; place-items: center; overflow: hidden; border-radius: 18px; container-type: size; }
  .away, .cfit:fullscreen { background: #000; }
  .cframe { position: relative; width: min(100cqw, 100cqh * var(--aspect)); aspect-ratio: var(--aspect); transform-origin: 50% 50%; background: #000; }
  .cfit:not(.away) .cframe { border-radius: 18px; overflow: hidden; }
  .cframe :global(.stage) { aspect-ratio: var(--aspect); }
  svg { position: absolute; background: #161617; z-index: 5; font: 500 10px var(--ui); fill: #94938f; }
  line { stroke: #5a5a60; } .edge { stroke: var(--marigold); stroke-width: 2; }
  .across { left: 0; top: 0; width: 100%; height: 20px; } .down { left: 0; top: 0; width: 20px; height: 100%; }
  .bar { position: absolute; z-index: 6; left: 14px; bottom: 14px; display: flex; gap: 2px; padding: 2px; border-radius: 13px; background: #262629; color: #f6f5f2; }
  .ruled .bar { left: 34px; }
  .bar .tool { color: #b9b8b5; } .bar .tool:hover { background: #434348; color: #fff; } .bar .tool[aria-pressed="true"] { color: var(--marigold); }
  .zoom { position: absolute; z-index: 6; right: 14px; bottom: 14px; height: 40px; padding: 0 13px; border-radius: 13px; background: #262629; color: #f6f5f2; font-weight: 600; font-size: 14px; }
</style>
