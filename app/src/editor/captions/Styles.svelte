<script>
  // The styles of captions, each playing with words of this very video.
  import { onMount } from "svelte";
  import Drawn from "./Drawn.svelte";
  import { STYLES } from "./rules.js";
  import { lightOf, skinOf } from "../shorts/looks.js";
  // burn: the words said in the video. save: keeps a change of its look.
  let { it, burn, save } = $props();
  const plain = w => w.trim().replace(/^[^\p{L}\p{N}]+|[^\p{L}\p{M}\p{N}]+$/gu, "");
  let sample = $derived.by(() => { // three words that fit a tile
    const said = (burn?.words ?? []).slice(0, 80).map(w => plain(w[1]));
    const i = said.findIndex((w, i) => w && said[i + 1] && said[i + 2] && (w + said[i + 1] + said[i + 2]).length < 13);
    return i < 0 ? ["your", "own", "words"] : said.slice(i, i + 3);
  });
  const EACH = 0.55;
  let t = $state(1.2), list = $state();
  onMount(() => { // they play while they are seen; standing still is a wish of the system
    if (matchMedia("(prefers-reduced-motion: reduce)").matches) return;
    let id, seen = false; const begin = performance.now();
    const step = now => { t = ((now - begin) / 1000) % (EACH * 3 + 0.5); id = seen ? requestAnimationFrame(step) : 0; };
    const eye = new IntersectionObserver(([e]) => { seen = e.isIntersecting; if (seen && !id) id = requestAnimationFrame(step); });
    eye.observe(list); return () => { eye.disconnect(); cancelAnimationFrame(id); };
  });
  let words = $derived(sample.map((w, i) => [i * EACH, w, (i + 1) * EACH - 0.05]));
  const now = i => words.slice(i, i + 1);
  let at = $derived(Math.min(2, Math.floor(t / EACH)));
  const is = (skin, light) => skinOf(it) === skin && lightOf(it) === light;
  const pick = (skin, light) => save({ caption_skin: skin === "plain" && !light ? undefined : skin, caption_highlight: light || undefined });
</script>

<div class="looks" role="group" aria-label="Style" bind:this={list}>
  {#each STYLES as [name, skin, light]}
    <button aria-pressed={is(skin, light)} title={name} onclick={() => pick(skin, light)}>
      <span class="burn {skin}"><Drawn it={{ caption_skin: skin, caption_highlight: light, caption_strong: it.caption_strong }} words={skin === "one" ? now(at) : words} text={sample.join(" ")} {t} /></span><b>{name}</b></button>
  {/each}
</div>

<style>
  .looks { display: grid; grid-template-columns: 1fr 1fr; gap: 8px; margin: 2px 0 8px; }
  button { position: relative; height: 74px; border-radius: 14px; background: #24262c; overflow: hidden; } button:hover { background: #2d3037; }
  button[aria-pressed="true"] { box-shadow: 0 0 0 3px var(--marigold); }
  .burn { inset: 0 0 20px; } .burn :global(.cap) { --k: 5.6; left: 0; right: 0; bottom: auto; top: 50%; translate: 0 -50%; white-space: nowrap; font-family: Figtree, var(--hindi), sans-serif; } .burn :global(.cap.box) { left: 50%; right: auto; }
  .big :global(.cap), .yellow :global(.cap) { --k: 4.5 !important; } .one :global(.cap) { --k: 3.2 !important; }
  b { position: absolute; left: 0; right: 0; bottom: 5px; font: 500 12.5px var(--ui); color: #c9cbd1; }
</style>
