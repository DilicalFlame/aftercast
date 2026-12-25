<script>
  // Pauses: the rule for all of them, how long they are, and each one.
  import { app, C, nr, clock, secs, toEdit, lineAt, change, seekTo, reveal, playSpan } from "./core.svelte.js";
  import { fit } from "./wave.js";
  import { pausePop } from "./menus.js";
  import Icon from "../ui/Icon.svelte";
  import Slide from "../ui/Slide.svelte";
  import Gap from "./Gap.svelte";

  let P = $derived(app.P), p = $derived(P.pauses);
  let mode = $derived(p.max_s == null ? "keep" : p.speed ? "fast" : "short");
  let max = $state(0.6), speed = $state(4), cv;
  $effect(() => { max = p.max_s ?? 0.6; speed = p.speed ?? 4; });
  const set = (m = mode) => change("api/pauses", { max_s: m === "keep" ? null : +max, speed: m === "fast" ? +speed : null });
  let over = $derived(P.pz.filter(x => x.quiet - max >= 0.1));
  let saved = $derived(over.reduce((s, x) => s + (x.quiet - max) * (mode === "fast" ? 1 - 1 / speed : 1), 0));
  let longest = $derived([...P.pz].sort((a, b) => b.quiet - a.quiet));
  $effect(() => { // how many pauses of each length, the ones the rule touches in marigold
    nr.rev; const g = fit(cv), w = cv.width, h = cv.height, top = mode === "keep" ? null : max, d = devicePixelRatio || 1;
    const bins = new Array(30).fill(0); for (const x of P.pz) bins[Math.min(29, Math.floor(x.quiet / 0.1))]++;
    const most = Math.max(1, ...bins), bw = w / 30;
    bins.forEach((n, i) => { g.fillStyle = top != null && (i + 0.5) * 0.1 >= top ? C.marigold : C.faint; const bh = Math.max(n ? 4 * d : 2 * d, (n / most) * h); g.beginPath(); g.roundRect(i * bw + 2 * d, h - bh, bw - 4 * d, bh, 3 * d); g.fill(); });
  });
  const go = x => { const s = Math.max(0, x.g[0] - 1.5); seekTo(s); reveal(lineAt(s) || 1, true); };
</script>

<div class="phead"><h2>Pauses</h2><small>{P.pz.length}</small></div>
<div class="pbox">
  <div class="chips kinds">{#each [["keep", "As recorded"], ["short", "Shorten"], ["fast", "Speed up"]] as [v, t]}<button aria-pressed={mode === v} onclick={() => set(v)}>{t}</button>{/each}</div>
  <div class="rule">
    {#if mode !== "keep"}
      <Slide label={mode === "fast" ? "Speed up after" : "Longest pause"} value={max} min={0} max={2} step={0.1} say={v => v.toFixed(1) + " s"} ontry={v => (max = v)} onchange={v => { max = v; set(); }} />
      {#if mode === "fast"}<Slide label="How fast" value={speed} min={1.5} max={8} step={0.5} say={v => v + "x"} ontry={v => (speed = v)} onchange={v => { speed = v; set(); }} />{/if}
      <p class="saves">Saves {secs(saved)}. {mode === "fast" ? "Speeds up" : "Shortens"} {over.length} of them.</p>
    {/if}
    <canvas bind:this={cv} aria-hidden="true"></canvas>
    <div class="axis"><span>0</span><span>1 s</span><span>2 s</span><span>3 s and more</span></div>
  </div>
  <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
  <div onclick={e => { const b = e.target.closest("[data-gap]"); if (b) pausePop(b); }}>
    {#each longest as x}
      <div class="prow" onclick={e => { if (!e.target.closest("button")) go(x); }}>
        <time>{clock(toEdit(x.g[0]), 0)}</time>
        <button class="go" aria-label="Hear it" title="Hear it" onclick={() => playSpan(Math.max(0, x.g[0] - 1), x.g[1] + 1)}><Icon name="play" size={16} /></button>
        <span class="grow">{x.quiet.toFixed(1)} s</span>
        {#if x.alt}<small>becomes</small>{/if}<Gap {x} plain />
      </div>
    {/each}
  </div>
</div>

<style>
  .kinds { padding: 2px 4px 8px; flex-wrap: nowrap; } .rule { padding: 0 10px 8px; }
  .saves { color: var(--moss-text); font-weight: 500; margin: 6px 0 0; }
  canvas { width: 100%; height: 64px; margin-top: 14px; display: block; }
  .axis { display: flex; justify-content: space-between; color: var(--faint); font-size: 13px; padding: 4px 0 6px; }
  .prow { min-height: 38px; font-variant-numeric: tabular-nums; } small { color: var(--dim); font-size: 14px; }
  .go { color: var(--dim); display: grid; place-items: center; width: 26px; height: 26px; border-radius: 8px; } .go:hover { background: var(--hover); color: var(--text); }
</style>
