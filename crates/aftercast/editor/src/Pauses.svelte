<script>
  // Pauses: the rule for all of them, how long they are, and each one.
  import { app, C, clock, secs, toEdit, lineAt, change, seekTo, reveal } from "./core.svelte.js";
  import { fit } from "./wave.js";
  import { pausePop } from "./menus.js";
  import Gap from "./Gap.svelte";

  let P = $derived(app.P), p = $derived(P.pauses);
  let mode = $derived(p.max_s == null ? "keep" : p.speed ? "fast" : "short");
  let max = $state(0.6), speed = $state(4), cv;
  $effect(() => { max = p.max_s ?? 0.6; speed = p.speed ?? 4; });
  const set = (m = mode) => change("/api/pauses", { max_s: m === "keep" ? null : +max, speed: m === "fast" ? +speed : null });
  let over = $derived(P.pz.filter(x => x.quiet - max >= 0.1));
  let saved = $derived(over.reduce((s, x) => s + (x.quiet - max) * (mode === "fast" ? 1 - 1 / speed : 1), 0));
  let longest = $derived([...P.pz].sort((a, b) => b.quiet - a.quiet));
  $effect(() => { // how many pauses of each length, the ones the rule touches in blue
    const g = fit(cv), w = cv.width, h = cv.height, top = p.max_s;
    const bins = new Array(30).fill(0); for (const x of P.pz) bins[Math.min(29, Math.floor(x.quiet / 0.1))]++;
    const most = Math.max(1, ...bins), bw = w / 30;
    bins.forEach((n, i) => { g.fillStyle = top != null && i * 0.1 >= top ? C.blue : C.faint; const bh = (n / most) * (h - 4); g.fillRect(i * bw + 1, h - bh, bw - 2, bh); });
    if (top != null) { g.fillStyle = C.accent; g.fillRect((top / 3) * w, 0, 2, h); }
  });
  const go = s => { seekTo(s); reveal(lineAt(s) || 1, true); };
</script>

<div class="field"><div class="seg" style="display:flex">
  {#each [["keep", "As recorded"], ["short", "Shorten"], ["fast", "Speed up"]] as [v, t]}<button class="grow" aria-pressed={mode === v} onclick={() => set(v)}>{t}</button>{/each}
</div></div>
{#if mode !== "keep"}
  <div class="field"><label for="max">{mode === "fast" ? "Speed up after" : "Longest pause"} <b class="mono">{(+max).toFixed(1)} s</b></label><input type="range" id="max" min="0" max="2" step="0.1" bind:value={max} onchange={() => set()}></div>
  {#if mode === "fast"}<div class="field"><label for="speed">Speed of the rest <b class="mono">{speed}x</b></label><input type="range" id="speed" min="1.5" max="8" step="0.5" bind:value={speed} onchange={() => set()}></div>{/if}
  <p class="note">{over.length} of {P.pz.length} pauses are longer. {mode === "fast" ? "Speeding them up" : "Shortening them"} saves {secs(saved)}.</p>
{/if}
<canvas id="hist" bind:this={cv}></canvas>
<div class="axis mono"><span>0</span><span>1 s</span><span>2 s</span><span>3 s+</span></div>
<div class="group"><span>All pauses</span><span class="n">{P.pz.length}</span></div>
<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
<div onclick={e => { const b = e.target.closest("[data-gap]"); if (b) pausePop(b); }}>
  {#each longest as x}
    <div class="item"><div class="grow mono" onclick={() => go(Math.max(0, x.g[0] - 1.5))}>{clock(toEdit(x.g[0]))}</div><Gap {x} /></div>
  {/each}
</div>
