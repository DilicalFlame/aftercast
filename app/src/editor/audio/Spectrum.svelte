<script>
  // A sound as a picture: time along, height up, loud is bright. What is boxed in is turned down,
  // and heard so at once.
  import { onMount } from "svelte";
  import { everyFrame } from "../frames.js";
  import { app, audio, clock, seekTo, toEdit, toggle } from "../core.svelte.js";
  import { clipById, fileAt, sourceAt } from "../seq/clips.svelte.js";
  import Dialog from "../../ui/Dialog.svelte";
  import Icon from "../../ui/Icon.svelte";
  import Slide from "../../ui/Slide.svelte";
  let { clip = "", boxes = [], set, close } = $props();
  const TILE = 20, TOP = 12000, H = 360, PX = 50; // seconds of a tile, the highest hertz, its height, px to a second
  let c = $derived(clip ? clipById(clip) : null), from = $derived(c ? fileAt(c, c.from ?? 0) : 0), to = $derived(c ? fileAt(c, sourceAt(c, toEdit(c.end) - toEdit(c.start))) : app.P.recorded);
  let first = $derived(Math.floor(from / TILE)), tiles = $derived(Array.from({ length: Math.max(1, Math.ceil(to / TILE) - first) }, (_, i) => first + i));
  const here = () => (c ? fileAt(c, sourceAt(c, toEdit(audio.currentTime) - toEdit(c.start))) : audio.currentTime);
  const X = t => (t - first * TILE) * PX, Y = hz => H * (1 - hz / TOP);
  let pane = $state(), line = $state(), at = $state(null), box = $state(null), held = $state(-1), playing = $state(false), view = $state(0);
  onMount(() => { pane.scrollLeft = X(here()) - 300; return everyFrame(() => { if (line) line.style.transform = `translateX(${X(here())}px)`; playing = !audio.paused; }); });
  const spot = e => { const r = pane.firstElementChild.getBoundingClientRect(); return [Math.max(from, Math.min(to, (e.clientX - r.left) / PX + first * TILE)), Math.max(20, Math.min(TOP, TOP * (1 - (e.clientY - r.top) / H)))]; };
  function down(e) { if (e.button) return; e.preventDefault(); const p = spot(e); held = -1; box = [p, p]; pane.setPointerCapture(e.pointerId); }
  const move = e => { at = spot(e); if (box) box = [box[0], at]; };
  function up() {
    if (!box) return; const [[a, l], [b, h]] = box, t = [a, b].sort((x, y) => x - y), hz = [l, h].sort((x, y) => x - y); box = null;
    if (t[1] - t[0] < 0.08 || hz[1] - hz[0] < 60) { if (!clip) seekTo(a); return; }
    held = boxes.length; set([...boxes, [+t[0].toFixed(3), +t[1].toFixed(3), Math.round(hz[0]), Math.round(hz[1]), -30]]);
  }
  const style = ([a, b, l, h]) => `left:${X(a)}px;width:${(b - a) * PX}px;top:${Y(h)}px;height:${((h - l) / TOP) * H}px`;
  const drawn = ([[a, l], [b, h]]) => style([Math.min(a, b), Math.max(a, b), Math.min(l, h), Math.max(l, h)]);
  const near = n => (n - first + 1) * TILE * PX > view - 1000 && (n - first) * TILE * PX < view + 2400; // only what is looked at is made
</script>

<Dialog width={1120} label="The sound as a picture" {close}>
  <div class="all">
    <header><h2>{c ? "This sound" : "Your recording"}</h2><span>{at ? `${clock(at[0], 2)}, ${Math.round(at[1]).toLocaleString("en-US")} Hz` : "Drag a box over what should be quieter"}</span></header>
    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <div class="pane" bind:this={pane} onscroll={() => (view = pane.scrollLeft)} onpointerdown={down} onpointermove={move} onpointerup={up} onpointerleave={() => (at = null)}>
      <div class="long" style:width="{tiles.length * TILE * PX}px" style:height="{H}px">
        {#each tiles as n (n)}{#if near(n)}<img alt="" draggable="false" src="media/spectrum?n={n}{clip ? '&id=' + encodeURIComponent(clip) : ''}" style:left="{(n - first) * TILE * PX}px" style:width="{TILE * PX}px">{/if}{/each}
        {#each boxes as b, i}<button class="box" class:held={held === i} style={style(b)} aria-label="A stretch turned down by {-b[4]} dB" onpointerdown={e => { e.stopPropagation(); held = i; }}></button>{/each}
        {#if box}<i class="box held" style={drawn(box)}></i>{/if}
        <b class="now" bind:this={line}></b>
      </div>
      <div class="scale">{#each [10000, 8000, 6000, 4000, 2000] as hz}<small style:top="{Y(hz)}px">{hz / 1000} kHz</small>{/each}</div>
    </div>
    <footer>
      <button class="btn raised" onclick={toggle}><Icon name={playing ? "pause" : "play"} size={17} />{playing ? "Stop" : "Play"}</button>
      <div class="much" class:no={!boxes[held]}><Slide label="Turned down by" value={-(boxes[held]?.[4] ?? -30)} min={3} max={60} step={1} say={v => v + " dB"} disabled={!boxes[held]} onchange={v => set(boxes.map((b, i) => (i === held ? [...b.slice(0, 4), -v] : b)))} /></div>
      <button class="btn raised" disabled={!boxes[held]} onclick={() => { const n = held; held = -1; set(boxes.filter((_, i) => i !== n)); }}><Icon name="trash" size={17} />Take the box away</button>
    </footer>
  </div>
</Dialog>

<style>
  .all { padding: 24px 28px; } header { display: flex; align-items: baseline; gap: 16px; background: none; height: auto; padding: 0 50px 14px 0; } h2 { font: 700 24px var(--head); } header span { color: var(--dim); font-variant-numeric: tabular-nums; }
  .pane { position: relative; overflow-x: auto; overflow-y: hidden; border-radius: 16px; background: #000; cursor: crosshair; touch-action: none; outline: 0; } .long { position: relative; }
  img { position: absolute; top: 0; height: 100%; } .box { position: absolute; border: 1.5px solid #fff9; background: #0006; border-radius: 3px; min-width: 4px; min-height: 4px; } .box.held { border-color: var(--marigold); background: #0009; }
  .now { position: absolute; left: 0; top: 0; bottom: 0; width: 1.5px; background: var(--marigold); pointer-events: none; }
  .scale { position: sticky; left: 0; top: 0; width: 0; height: 0; } .scale small { position: absolute; left: 8px; color: #fffc; font-size: 12px; white-space: nowrap; pointer-events: none; text-shadow: 0 0 4px #000; transform: translateY(-360px) translateY(-50%); }
  footer { display: flex; align-items: center; gap: 20px; margin-top: 16px; } .much { flex: 1; } .no { opacity: .45; }
</style>
