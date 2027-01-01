<script>
  // One video on the board: its picture, which plays when it is pointed at.
  import { everyFrame } from "../frames.js";
  import { clock, ui } from "../core.svelte.js";
  import Icon from "../../ui/Icon.svelte";
  import { colours } from "../layers.js";
  import { STATE } from "./looks.js";
  import { inBatch, progress } from "./exports.js";
  import { exported, faceOf, isUp, paintFace, sizeOf } from "./faces.svelte.js";
  // src: the picture they are all cut from. some: others are picked already, a click picks too.
  let { x, src, picked, some, onopen, onpick, onmenu, ondragstart } = $props();
  let it = $derived(x.item), up = $derived(isUp(it)), e = $derived(inBatch(it.id));
  let on = $state(false), at = $state(0), cv = $state(), v = $state(), timer;
  let face = $derived(x.thumb ? exported(x) : faceOf(x)), size = $derived(sizeOf(x));
  const enter = () => { if (ui.pic === "ok" && src && x.cuts.length) timer = setTimeout(() => (on = true), 180); }; // not while the mouse only crosses it
  const leave = () => { clearTimeout(timer); on = false; at = 0; };
  let i = 0;
  const begin = () => { i = 0; v.currentTime = x.cuts[0].start; v.play().catch(() => {}); };
  $effect(() => { if (on) return everyFrame(() => {
    if (!cv || !v || v.readyState < 2 || v.seeking) return true;
    const c = x.cuts[i];
    if (v.currentTime >= c.end - 0.02 || v.ended) { i = (i + 1) % x.cuts.length; v.currentTime = x.cuts[i].start; return true; }
    const rate = Math.max(0.25, Math.min(8, c.speed)); if (v.playbackRate !== rate) v.playbackRate = rate;
    paintFace(cv, v, x, i, v.currentTime - c.start);
    at = (x.cuts.slice(0, i).reduce((s, k) => s + (k.end - k.start) / k.speed, 0) + (v.currentTime - c.start) / c.speed) / x.length;
    return true;
  }); });
</script>

<div class="card" class:wide={!up} class:picked class:some data-card={it.id} role="group" aria-label={it.title} draggable={x.state !== "exported"} {ondragstart} onpointerenter={enter} onpointerleave={leave} oncontextmenu={onmenu}>
  <button class="face" title={it.title} onclick={ev => (some || ev.ctrlKey || ev.shiftKey ? onpick(ev) : onopen())}>
    {#if face}<img src={face} alt="" draggable="false">{:else}<span class="ph"><Icon name={up ? "phone" : "film"} size={28} /></span>{/if}
    {#if on}<canvas bind:this={cv} width={size[0]} height={size[1]} style:filter={colours(it.grade) || null}></canvas><video bind:this={v} {src} muted preload="auto" onloadeddata={begin} disablepictureinpicture></video>{/if}
    {#if e}<i style:width="{e.fraction * 100}%"></i>{:else if on}<i class="now" style:width="{at * 100}%"></i>{/if}
  </button>
  <button class="pick" role="checkbox" aria-checked={picked} aria-label="Pick {it.title}" title="Pick it (Shift: all up to it)" onclick={onpick}>{#if picked}<Icon name="check" size={16} />{/if}</button>
  <b class="say" title={it.title}>{it.title}</b>
  <small>{clock(x.length, 0)}{#if e}<em class="next">{progress(e)}</em>{:else if x.errors.length}<em class="red" title={x.errors[0]}>Cannot export</em>{:else if x.state === "changed"}<em class="next">{STATE.changed[1]}</em>{/if}</small>
</div>

<style>
  .card { position: relative; min-width: 0; align-self: start; } .wide { grid-column: span 2; }
  .face { position: relative; display: block; width: 100%; aspect-ratio: 9/16; border-radius: 16px; overflow: hidden; background: #000; color: #a3a29e; } .wide .face { aspect-ratio: 16/9; }
  .face::after { content: ""; position: absolute; inset: 0; border-radius: inherit; border: 3px solid transparent; } .face:focus-visible::after, .picked .face::after { border-color: var(--marigold); }
  img, canvas { position: absolute; inset: 0; width: 100%; height: 100%; object-fit: cover; } video { position: absolute; width: 2px; height: 2px; opacity: 0; } .ph { position: absolute; inset: 0; display: grid; place-items: center; }
  .face i { position: absolute; left: 0; bottom: 0; height: 4px; background: var(--marigold); } .face .now { background: #f6f5f2; }
  .pick { position: absolute; left: 9px; top: 9px; width: 26px; height: 26px; border-radius: 9px; background: #101011c0; box-shadow: inset 0 0 0 2px #f6f5f2; color: var(--on-marigold); display: grid; place-items: center; opacity: 0; }
  .card:hover .pick, .some .pick, .pick:focus-visible { opacity: 1; } .pick[aria-checked="true"] { background: var(--marigold); box-shadow: none; }
  b { display: -webkit-box; -webkit-line-clamp: 2; line-clamp: 2; -webkit-box-orient: vertical; overflow: hidden; font-weight: 600; font-size: 14.5px; line-height: 1.3; margin: 7px 2px 0; } small { display: block; margin: 1px 2px 0; color: var(--dim); font-size: 13.5px; } em { font-style: normal; font-weight: 500; margin-left: 8px; }
</style>
