<script>
  // A recording with no picture: its cover, in its series' colour, with the voice as it
  // plays and the words as they are said.
  import { app, audio, C, nr, lineAt } from "./core.svelte.js";
  import { fit, loudest } from "./wave.js";
  import { cover, loadCover, withPicture } from "./cover.svelte.js";
  import { tint } from "../lib/projects.js";
  import Ring from "../ui/Ring.svelte";
  import Icon from "../ui/Icon.svelte";

  loadCover();
  let cv, said = $state([]), on = $state(-1);
  $effect(() => {
    let id; const loop = () => { id = requestAnimationFrame(loop); draw(); }; loop();
    return () => cancelAnimationFrame(id);
  });
  function draw() {
    if (!nr.peaks || !cv?.clientWidth) return;
    const t = audio.currentTime, g = fit(cv), d = devicePixelRatio || 1, one = 7 * d, n = Math.floor(cv.width / one), each = 0.12, k0 = Math.floor(t / each) - (n >> 1);
    g.fillStyle = getComputedStyle(cv).color;
    for (let i = 0; i < n; i++) { // bars that stay with their sound, the playhead in the middle
      const a = (k0 + i) * each, h = a < 0 ? 0 : loudest(nr.peaks, a, a + each);
      g.globalAlpha = a <= t ? 1 : 0.45;
      const tall = Math.max(4 * d, h * cv.height); g.beginPath(); g.roundRect(i * one, (cv.height - tall) / 2, 3 * d, tall, 1.5 * d); g.fill();
    }
    // Four words at a time, the one being said marked.
    const c = app.P.chunks[lineAt(t) - 1], w = c && !c.noise ? c.w : [];
    let i = w.findLastIndex(x => x[1] <= t + 0.05); if (i < 0) i = 0;
    const from = i - (i % 4), next = w.slice(from, from + 4).map(x => x[0]);
    if (next.join() !== said.join()) said = next;
    if (on !== i - from) on = i - from;
  }
</script>

<div class="cover" style={tint(cover.colour)}>
  <i><Ring size="100%" /></i>
  <div class="top"><b>{cover.series}</b><button onclick={withPicture} title="A picture that stays from beginning to end makes it a video"><Icon name="pic" size={17} />Cover</button></div>
  <strong>{cover.number}</strong>
  {#if cover.title}<h2>{cover.title}</h2>{/if}
  <canvas bind:this={cv} aria-hidden="true"></canvas>
  <p class="say">{#each said as w, i}<span class:now={i === on}>{w}</span>{/each}</p>
</div>

<style>
  .cover { container-type: size; position: relative; overflow: hidden; height: 100%; padding: 22px 24px; border-radius: 26px; background: var(--c); color: var(--on); display: flex; flex-direction: column; }
  i { position: absolute; right: -14%; top: 50%; translate: 0 -50%; width: max(72%, 90cqh); aspect-ratio: 1; max-width: 120cqh; color: var(--ring); } i :global(svg) { width: 100%; height: 100%; }
  .cover > :not(i) { position: relative; }
  .top { display: flex; align-items: center; justify-content: space-between; } .top b { font-size: 17px; font-weight: 700; }
  button { height: 36px; padding: 0 14px 0 12px; margin: -8px -10px 0 0; border-radius: 18px; background: var(--on); color: var(--c); font-weight: 600; display: flex; align-items: center; gap: 7px; }
  strong { font: 800 min(26cqh, 104px)/1 var(--head); letter-spacing: -.02em; } h2 { font: 700 min(7cqh, 26px)/1.2 var(--head); margin-top: 8px; }
  canvas { width: 100%; height: 20cqh; min-height: 34px; margin-top: auto; opacity: .62; }
  p { height: 44px; margin-top: 12px; font-size: 23px; font-weight: 700; white-space: nowrap; overflow: hidden; line-height: 44px; }
  span { display: inline-block; line-height: 1.5; padding: 0 3px; margin-right: 5px; } .now { background: var(--on); color: var(--c); border-radius: 9px; padding: 0 9px; }
</style>
