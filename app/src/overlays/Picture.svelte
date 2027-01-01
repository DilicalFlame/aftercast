<script>
  // The picture as viewers get it, with every layer in its place: pressed to choose, dragged to
  // move, pulled at its handles. Alt while pulling a source cuts from it, Shift frees its shape.
  import { hint } from "../ui/actions.svelte.js";
  import { L, watch } from "../live/live.svelte.js";
  import { onMount, tick } from "svelte";
  import Camera from "./Camera.svelte";
  import Frame from "./Frame.svelte";
  import Frames from "./Frames.svelte";
  import Icon from "../ui/Icon.svelte";
  import Parts from "./Parts.svelte";
  import Source from "./Source.svelte";
  import { crop, met, pull, reach, resize, union } from "./geometry.js";
  import { ALL, O, box, docked, edit, frame, heard, hold, keep, pick, picked, put, see, shown, u } from "./store.svelte.js";
  let { all, on, onmenu, ontwice } = $props();
  let W = $state(0), H = $state(0), frames = $state({});
  // Room for the rulers all the time: the picture stays where it is when they come and go.
  const EDGE = 22, UNDER = 6;
  let rule = $derived(O.view.ruler ? EDGE : 0);
  let wide = $derived(Math.max(200, Math.min(W - EDGE - UNDER, (H - EDGE - UNDER) * 16 / 9)) * O.zoom), k = $derived(wide / 1920);
  let live = $derived(all.filter(l => shown(l) || (O.picks.includes(l.key) && !docked(l)))), chosen = $derived(picked().filter(l => !docked(l)));
  let around = $derived(chosen.length > 1 ? union(chosen.map(box)) : chosen.length ? box(chosen[0]) : null);
  let sources = $derived(live.filter(l => !l.overlay && !heard(l.item.kind)));
  let lines = $state.raw({ v: [], h: [] }), tip = $state.raw(null), marks = $derived(O.view.guides ?? { v: [], h: [] }), pulled = $state.raw(null);

  // The scene that is on moves as OBS shows it, any other as OBS makes one picture of it after another.
  let camera = $derived(on && !L.v.obs.studio && O.view.pictures && O.scene !== ALL && L.v.obs.camera && O.scene === L.v.state.scene);
  let ready = $derived(on && !camera && O.view.pictures && O.scene !== ALL);
  let filmed = $state(false), drawn = $state(false), moving = $derived(filmed || drawn);
  // While it is live the overlays are in that picture already, with what is really in them: only
  // a chosen one is drawn over it, with its sample.
  let real = $derived(moving && L.v.begun && !L.v.state.ended);

  // OBS makes one picture at a time: each source that shows in turn.
  const OPAQUE = /monitor|display|screen|window|game/;
  onMount(() => {
    let i = 0;
    return watch(() => {
      if (!on) return null;
      const want = O.view.pictures && !moving ? sources.map(l => [l.item.source, !OPAQUE.test(l.item.kind)]) : [];
      return want.length ? want[Math.floor(i++ / 3) % want.length] : null;
    });
  });

  const targets = skip => {
    const xs = [0, 960, 1920, ...(rule ? marks.v : [])], ys = [0, 540, 1080, ...(rule ? marks.h : [])];
    for (const l of live) if (!skip.includes(l.key)) { const b = box(l), [x, y] = reach(b); xs.push(b.cx - x, b.cx, b.cx + x); ys.push(b.cy - y, b.cy, b.cy + y); }
    if (O.view.grid) { for (let i = 0; i <= 1920; i += O.view.grid) xs.push(i); for (let i = 0; i <= 1080; i += O.view.grid) ys.push(i); }
    return { xs, ys };
  };
  function drag(e, move, up) {
    e.preventDefault(); e.stopPropagation();
    document.activeElement?.blur?.();
    const x = e.clientX, y = e.clientY;
    let moved = false;
    const go = m => { if (!moved && Math.hypot(m.clientX - x, m.clientY - y) < 3) return; moved = true; move((m.clientX - x) / k, (m.clientY - y) / k, m); };
    const end = m => { removeEventListener("pointermove", go); removeEventListener("pointerup", end); lines = { v: [], h: [] }; tip = null; up?.(moved, m); };
    addEventListener("pointermove", go); addEventListener("pointerup", end);
  }
  function grab(e, l) {
    if (e.button === 1) return;
    if (e.button === 2) { if (!O.picks.includes(l.key)) pick(l.key); return; }
    if (e.button) return;
    if (e.shiftKey || e.ctrlKey) return pick(l.key, true);
    const several = O.picks.includes(l.key) && O.picks.length > 1;
    if (!several) pick(l.key);
    const list = picked().filter(l => !l.locked && !docked(l) && !O.view.still), was = list.map(box), whole = union(was), held = hold(list), to = targets(O.picks), [rx, ry] = [whole.w / 2, whole.h / 2];
    if (!list.length) return e.stopPropagation();
    drag(e, (dx, dy, m) => {
      const near = 7 / k;
      if (O.view.snap && !m.altKey) {
        const px = d => [whole.cx + d - rx, whole.cx + d, whole.cx + d + rx], py = d => [whole.cy + d - ry, whole.cy + d, whole.cy + d + ry];
        dx += pull(px(dx), to.xs, near) ?? 0; dy += pull(py(dy), to.ys, near) ?? 0;
        lines = { v: met(px(dx), to.xs), h: met(py(dy), to.ys) };
      } else lines = { v: [], h: [] };
      list.forEach((l, i) => put(l, { ...was[i], cx: was[i].cx + dx, cy: was[i].cy + dy }));
      tip = `${Math.round(whole.cx - rx + dx)}, ${Math.round(whole.cy - ry + dy)}`;
    }, moved => { if (moved) keep(held); else if (several) pick(l.key); });
  }
  function stretch(e, hx, hy) {
    const [l] = chosen, was = box(l), first = l.overlay ? null : { ...$state.snapshot(l.item) }, held = hold([l]), to = targets([l.key]), side = !(hx && hy);
    drag(e, (dx, dy, m) => {
      if (first && m.altKey) { const c = crop(first, hx, hy, dx, dy, u()); if (c) edit(l, c); tip = "Cut"; return; }
      // An overlay's corner makes what is in it bigger, its sides only the room it has.
      let b = resize(was, hx, hy, dx, dy, l.overlay ? !side : O.view.keep !== m.shiftKey);
      if (O.view.snap && !m.ctrlKey && !was.r && (l.overlay || !O.view.keep || !side)) {
        const near = 7 / k, sx = hx && pull([b.cx + hx * b.w / 2], to.xs, near), sy = hy && pull([b.cy + hy * b.h / 2], to.ys, near);
        if (sx || sy) b = resize(was, hx, hy, dx + (sx || 0), dy + (sy || 0), l.overlay ? !side : O.view.keep !== m.shiftKey);
      }
      put(l, b, !!l.overlay && !side);
      tip = l.overlay && !side ? `${frame(l.overlay).size}%` : `${Math.round(b.w)} × ${Math.round(b.h)}`;
    }, moved => moved && keep(held));
  }
  let paper = $state();
  function spin(e) {
    const [l] = chosen, was = box(l), held = hold([l]), r = paper.getBoundingClientRect(), x = r.left + was.cx * k, y = r.top + was.cy * k;
    drag(e, (_, __, m) => {
      let a = Math.atan2(m.clientY - y, m.clientX - x) * 180 / Math.PI + 90;
      a = m.shiftKey ? Math.round(a / 15) * 15 : Math.abs(a - Math.round(a / 90) * 90) < 3 ? Math.round(a / 90) * 90 : a;
      put(l, { ...was, r: ((a + 180) % 360 + 360) % 360 - 180 }); tip = `${Math.round(box(l).r)}°`;
    }, moved => moved && keep(held));
  }
  // A line to put things on: pulled out of a ruler, back into it to be rid of it.
  function guide(e, dir, i) {
    const r = paper.getBoundingClientRect(), at = m => Math.round(dir === "v" ? (m.clientX - r.left) / k : (m.clientY - r.top) / k);
    const rest = marks[dir].filter((_, j) => j !== i), inside = n => n > 0 && n < (dir === "v" ? 1920 : 1080);
    drag(e, (_, __, m) => { pulled = { dir, at: at(m), i }; tip = `${at(m)}`; }, (moved, m) => { pulled = null; if (moved) see({ guides: { ...marks, [dir]: inside(at(m)) ? [...rest, at(m)] : rest } }); });
  }
  // Closer: Ctrl and the wheel, where the mouse is. The wheel, or its button held, moves about in it.
  let area = $state();
  async function wheel(e) {
    if (!e.ctrlKey) return;
    e.preventDefault();
    const r = paper.getBoundingClientRect(), x = (e.clientX - r.left) / r.width, y = (e.clientY - r.top) / r.height;
    O.zoom = Math.max(1, Math.min(6, O.zoom * Math.exp(-e.deltaY / 500)));
    if (O.zoom < 1.03) O.zoom = 1;
    await tick();
    const now = paper.getBoundingClientRect();
    area.scrollBy(now.left + x * now.width - e.clientX, now.top + y * now.height - e.clientY);
  }
  function pan(e) { if (e.button !== 1 || O.zoom === 1) return; e.preventDefault(); const go = m => area.scrollBy(-m.movementX, -m.movementY), end = () => { removeEventListener("pointermove", go); removeEventListener("pointerup", end); }; addEventListener("pointermove", go); addEventListener("pointerup", end); }
  const straight = () => { const [l] = chosen, held = hold([l]); put(l, { ...box(l), r: 0 }); keep(held); };
  const HANDLES = [[-1, -1], [1, -1], [1, 1], [-1, 1], [0, -1], [1, 0], [0, 1], [-1, 0]];
  const CURSORS = ["ns", "nesw", "ew", "nwse"];
  const cursor = (hx, hy, r) => CURSORS[((Math.round((Math.atan2(hx, -hy) * 180 / Math.PI + r) / 45) % 4) + 4) % 4] + "-resize";
</script>

<div class="whole">
<div class="area" class:near={O.zoom > 1} bind:this={area} bind:clientWidth={W} bind:clientHeight={H} role="presentation" onpointerdown={e => { pan(e); if (!e.button) pick(null); }} oncontextmenu={e => onmenu(e, null)} {@attach el => { el.addEventListener("wheel", wheel, { passive: false }); return () => el.removeEventListener("wheel", wheel); }}>
  <div class="pane" style:width="{wide}px" style:height="{wide * 9 / 16}px">
    <div class="paper" bind:this={paper} style:background={O.view.back} role="presentation" oncontextmenu={e => { if (!e.target.closest(".hit")) onmenu(e, null); }}>
      <div class="full" style:transform="scale({k})">
        {#if camera}<Camera bind:shows={filmed} />{:else if ready}<Frames scene={O.scene} width={wide} bind:shows={drawn} />{/if}
        {#each moving ? [] : sources as l (l.key)}<Source {l} z={l.item.index + 1} pictures={O.view.pictures} />{/each}
        {#each live.filter(l => l.overlay && (!real || O.picks.includes(l.key))) as l (l.key)}<Frame {l} {all} port={L.v.port} z={all.length - all.findIndex(x => x.key === l.key)} alone={O.picks.length === 1 && O.picks[0] === l.key} bind:frame={frames[l.overlay]} />{/each}
        {#if O.view.grid}<i class="grid" style:--g="{O.view.grid}px" style:--l="{1 / k}px"></i>{/if}
        {#each live as l (l.key)}{#if !l.locked && l.on && !(l.item && heard(l.item.kind))}{@const b = box(l)}
          <div class="hit" role="presentation" style:left="{b.cx - b.w / 2}px" style:top="{b.cy - b.h / 2}px" style:width="{b.w}px" style:height="{b.h}px" style:transform="rotate({b.r}deg)" style:z-index={1000 - all.findIndex(x => x.key === l.key)} style:--l="{2 / k}px" onpointerdown={e => grab(e, l)} ondblclick={() => ontwice(l)} oncontextmenu={e => onmenu(e, l)}></div>{/if}{/each}
      </div>
      {#each lines.v as x}<i class="line" style:left="{x * k}px"></i>{/each}{#each lines.h as y}<i class="line across" style:top="{y * k}px"></i>{/each}
      {#if rule}{#each ["v", "h"] as dir}{#each marks[dir] as n, i}{#if !(pulled?.dir === dir && pulled.i === i)}<i class="mark" class:across={dir === "h"} style="{dir === 'v' ? 'left' : 'top'}:{n * k}px" role="presentation" title="Drag it. Double click takes it away" onpointerdown={e => guide(e, dir, i)} ondblclick={() => see({ guides: { ...marks, [dir]: marks[dir].filter((_, j) => j !== i) } })}></i>{/if}{/each}{/each}{/if}
      {#if pulled}<i class="mark" class:across={pulled.dir === "h"} style="{pulled.dir === 'v' ? 'left' : 'top'}:{pulled.at * k}px"></i>{/if}
    </div>
    {#if rule}{#each ["h", "v"] as dir}<div class="ruler {dir}" title="Pull a line out of it" role="presentation" style:--t="{120 * k}px" onpointerdown={e => guide(e, dir, -1)}>{#each Array(dir === "h" ? 8 : 5) as _, i}<span style="{dir === 'h' ? 'left' : 'top'}:{i * 240 * k + 3}px">{i * 240}</span>{/each}</div>{/each}{/if}
    {#if around}
      <div class="around" style:left="{(around.cx - around.w / 2) * k}px" style:top="{(around.cy - around.h / 2) * k}px" style:width="{around.w * k}px" style:height="{around.h * k}px" style:transform="rotate({around.r}deg)">
        {#if chosen.length === 1 && !chosen[0].locked && !O.view.still && !(chosen[0].item && heard(chosen[0].item.kind))}
          {#each HANDLES as [hx, hy]}{#if hx && hy || (hx ? around.h : around.w) * k > 44}<i class="handle" class:side={!(hx && hy)} class:up={!hy} style:left="{(hx + 1) * 50}%" style:top="{(hy + 1) * 50}%" style:cursor={cursor(hx, hy, around.r)} role="presentation" onpointerdown={e => stretch(e, hx, hy)}></i>{/if}{/each}
          <i class="spin" class:under={(around.cy - around.h / 2) * k < 26} title="Turn it. Double click: straight again" role="presentation" onpointerdown={spin} ondblclick={straight}></i>
        {/if}
      </div>
      {#if tip}<b class="tip" style:left="{around.cx * k}px" style:top="{Math.min((around.cy + reach(around)[1]) * k + 10, wide * 9 / 16 - 34)}px">{tip}</b>{/if}
      {#if chosen.length === 1 && chosen[0].overlay && !O.view.still && !around.r && O.view.parts !== false}{#key chosen[0].key}<Parts id={chosen[0].overlay} frame={frames[chosen[0].overlay]} {k} {drag} snap={O.view.snap} setLines={v => (lines = v)} />{/key}{/if}
    {/if}
  </div>
</div>
{#if O.zoom > 1 || O.view.still}<div class="notes">{#if O.view.still}<button title="Nothing can be dragged in the picture. Press to unlock it" onclick={() => see({ still: false })}><Icon name="lock" size={14} />Locked</button>{/if}{#if O.zoom > 1}<button title="Show all of the picture{hint("see-whole")}" onclick={() => (O.zoom = 1)}>{Math.round(O.zoom * 100)}%<Icon name="fit" size={14} /></button>{/if}</div>{/if}
</div>

<style>
  .whole { flex: 1; min-height: 0; min-width: 0; display: grid; grid: minmax(0, 1fr) / minmax(0, 1fr); position: relative; } .near { overflow: auto; scrollbar-width: none; }
  .notes { position: absolute; right: 12px; bottom: 12px; display: flex; gap: 6px; } .notes button { height: 30px; padding: 0 11px; border-radius: 10px; background: var(--raised); box-shadow: 0 4px 16px #0006; display: flex; align-items: center; gap: 7px; font-weight: 600; font-size: 13px; } .notes button:hover { background: var(--hover); }
  .area { min-height: 0; min-width: 0; display: grid; place-items: safe center; padding: 22px 6px 6px 22px; position: relative; } .area:not(.near) { overflow: hidden; }
  .pane { position: relative; flex: none; } .paper { position: absolute; inset: 0; overflow: hidden; border-radius: 14px; }
  .full { position: absolute; left: 0; top: 0; width: 1920px; height: 1080px; transform-origin: 0 0; }
  .hit { position: absolute; cursor: move; } .hit:hover { box-shadow: inset 0 0 0 var(--l) #fbbf3a99; }
  .grid { position: absolute; inset: 0; z-index: 900; pointer-events: none; background: linear-gradient(90deg, #ffffff2b var(--l), #0000 0) 0 0 / var(--g) var(--g), linear-gradient(#ffffff2b var(--l), #0000 0) 0 0 / var(--g) var(--g); }
  .line { position: absolute; top: 0; bottom: 0; width: 1px; background: #ff8f8a; pointer-events: none; } .line.across { left: 0; right: 0; top: auto; bottom: auto; width: auto; height: 1px; }
  .mark { position: absolute; top: 0; bottom: 0; width: 7px; margin-left: -3px; cursor: ew-resize; background: linear-gradient(90deg, #0000 3px, var(--sky) 3px 4px, #0000 4px); } .mark.across { left: 0; right: 0; bottom: auto; width: auto; height: 7px; margin: -3px 0 0; cursor: ns-resize; background: linear-gradient(#0000 3px, var(--sky) 3px 4px, #0000 4px); }
  .ruler { position: absolute; color: var(--faint); font-size: 10.5px; } .ruler.h { left: 0; right: 0; top: -22px; height: 18px; cursor: ns-resize; border-bottom: 1px solid var(--line); background: repeating-linear-gradient(90deg, var(--faint) 0 1px, #0000 1px var(--t)) 0 100% / 100% 5px no-repeat; } .ruler.v { top: 0; bottom: 0; left: -22px; width: 18px; cursor: ew-resize; border-right: 1px solid var(--line); background: repeating-linear-gradient(var(--faint) 0 1px, #0000 1px var(--t)) 100% 0 / 5px 100% no-repeat; }
  .ruler span { position: absolute; } .ruler.v span { writing-mode: vertical-rl; left: 0; }
  .around { position: absolute; pointer-events: none; box-shadow: 0 0 0 2px var(--marigold); }
  .handle { position: absolute; width: 12px; height: 12px; margin: -6px; border-radius: 50%; background: #fff; box-shadow: inset 0 0 0 2.5px var(--marigold); pointer-events: auto; } .handle.side { width: 24px; height: 8px; margin: -4px -12px; border-radius: 4px; } .handle.side.up { width: 8px; height: 24px; margin: -12px -4px; }
  .handle::after { content: ""; position: absolute; inset: -6px; }
  .spin { position: absolute; left: 50%; top: -26px; width: 14px; height: 14px; margin-left: -7px; border-radius: 50%; background: var(--marigold); box-shadow: 0 0 0 2px #fff; pointer-events: auto; cursor: grab; } .spin.under { top: 16px; }
  .tip { position: absolute; transform: translateX(-50%); padding: 3px 10px; border-radius: 9px; background: var(--marigold); color: var(--on-marigold); font-size: 13px; white-space: nowrap; pointer-events: none; z-index: 5; }
</style>
