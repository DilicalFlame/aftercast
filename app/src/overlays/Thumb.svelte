<script>
  // One look of an overlay, upright and as big as the card lets it be.
  import { L } from "../live/live.svelte.js";
  import { frameBox } from "./geometry.js";
  import { O, frame, vars } from "./store.svelte.js";
  let { id, skin, bar = false } = $props();
  let w = $state(0), page = $state(), ready = $state(false);
  // In the bar it is a part of it; a card reads better when it is not as wide as on the picture.
  let f = $derived(bar || id === "status" ? { ...frame("status"), x: 0, y: 0, rotate: 0, size: 100, width: 520, height: Math.max(frame("status").height, 40) } : { ...frame(id), x: 0, y: 0, rotate: 0, width: ["brb", "starting"].includes(id) ? frame(id).width : Math.min(frame(id).width, 640) });
  let b = $derived(frameBox(f)), whole = $derived(b.w >= 1900 && b.h >= 1000), zoom = $derived(Math.min(w / (b.w * (whole ? 1 : 1.12)), w * 9 / 16 / (b.h * (whole ? 1 : 1.12))));
  let only = $derived(bar ? id : O.d.bar.order.find(x => O.d.frames[x]?.dock) ?? "now");
  let src = $derived(`http://127.0.0.1:${L.v?.port}/overlay/` + (bar || id === "status" ? `status?demo&nodock&only=${only}&skin=${encodeURIComponent(skin)}` : `${id}?demo&nodock&skin=${encodeURIComponent(skin)}`));
  let told = $derived(JSON.stringify({ ...vars(bar ? "status" : id, f), "--skin": skin, "--docked": "none", "--hide": "none" }));
  $effect(() => { if (ready) page.contentWindow?.postMessage({ aftercast: "vars", vars: JSON.parse(told) }, "*"); });
</script>

<div class="thumb" bind:clientWidth={w}><iframe bind:this={page} title="" {src} tabindex="-1" onload={() => (ready = true)} style:transform="translate({w / 2 - b.cx * zoom}px, {w * 9 / 32 - b.cy * zoom}px) scale({zoom})"></iframe></div>

<style>.thumb { position: relative; } iframe { position: absolute; left: 0; top: 0; width: 1920px; height: 1080px; border: 0; transform-origin: 0 0; pointer-events: none; color-scheme: normal; }</style>
