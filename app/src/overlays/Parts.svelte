<script>
  // The parts of an overlay that can be dragged on their own (the title of a break screen, its
  // picture): the page says where they are, each look keeps its own places.
  import { onMount } from "svelte";
  import { met, pull } from "./geometry.js";
  import { frame as frameOf, plugin, setParts, worn } from "./store.svelte.js";
  let { id, frame, k, drag, snap, setLines } = $props();
  let rects = $state({}), busy = false;
  let f = $derived(frameOf(id)), s = $derived(f.size / 100), parts = $derived(plugin(id).parts);
  const tell = (op, more) => frame?.contentWindow?.postMessage({ aftercast: op, ...more }, "*");
  onMount(() => {
    if (!parts.length) return;
    const heard = e => { if (e.source === frame?.contentWindow && e.data?.aftercast === "rects" && !busy) rects = e.data.rects; };
    addEventListener("message", heard);
    const ask = () => busy || tell("measure", { id }), often = setInterval(ask, 500);
    ask();
    return () => { removeEventListener("message", heard); clearInterval(often); };
  });
  // Every part as it stands: the first one moved leaves the rest where they are.
  const places = () => { const kept = plugin(id).parts_saved[worn(id)] ?? {}; return Object.fromEntries(Object.entries(rects).map(([p, r]) => [p, { x: Math.round(r.x), y: Math.round(r.y), ...(kept[p]?.w && { w: kept[p].w }) }])); };
  function grab(e, part, wider) {
    if (e.button) return;
    const at = places(), was = { ...rects[part] }, others = Object.entries(rects).filter(([p]) => p !== part).map(([, r]) => r);
    const xs = [0, f.width / 2, f.width, ...others.flatMap(r => [r.x, r.x + r.w / 2, r.x + r.w])], ys = [0, f.height / 2, f.height, ...others.flatMap(r => [r.y, r.y + r.h / 2, r.y + r.h])];
    busy = true;
    drag(e, (dx, dy, m) => {
      dx /= s; dy /= s;
      if (wider) { at[part].w = Math.round(Math.min(1900, Math.max(40, was.w + dx))); rects[part].w = at[part].w; }
      else {
        const px = d => [0, was.w / 2, was.w].map(o => was.x + d + o), py = d => [0, was.h / 2, was.h].map(o => was.y + d + o), near = 7 / k / s;
        if (snap && !m.altKey) { dx += pull(px(dx), xs, near) ?? 0; dy += pull(py(dy), ys, near) ?? 0; setLines({ v: met(px(dx), xs).map(x => f.x + x * s), h: met(py(dy), ys).map(y => f.y + y * s) }); }
        Object.assign(at[part], { x: Math.round(was.x + dx), y: Math.round(was.y + dy) }); Object.assign(rects[part], { x: was.x + dx, y: was.y + dy });
      }
      tell("parts", { parts: at });
    }, moved => { busy = false; if (moved) setParts(id, at); });
  }
</script>

{#each parts as p (p.id)}{@const r = rects[p.id]}{#if r?.w}
  <div role="presentation" title={p.label} style:left="{(f.x + r.x * s) * k}px" style:top="{(f.y + r.y * s) * k}px" style:width="{r.w * s * k}px" style:height="{r.h * s * k}px" onpointerdown={e => grab(e, p.id)}>
    {#if p.resizable}<i role="presentation" onpointerdown={e => grab(e, p.id, true)}></i>{/if}</div>{/if}{/each}

<style>
  div { position: absolute; border-radius: 6px; cursor: move; } div:hover { outline: 2px dashed var(--marigold); outline-offset: 2px; }
  i { position: absolute; right: -5px; top: calc(50% - 12px); width: 8px; height: 24px; border-radius: 4px; background: #fff; box-shadow: inset 0 0 0 2px var(--marigold); cursor: ew-resize; opacity: 0; } div:hover i { opacity: 1; }
</style>
