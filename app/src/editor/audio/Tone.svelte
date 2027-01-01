<script>
  // The tone of a sound as a curve over what is heard: each point is pulled to a pitch (left and
  // right) and up or down; the wheel makes it narrower or wider.
  import { onMount } from "svelte";
  import { everyFrame } from "../frames.js";
  import { live } from "../seq/clips.svelte.js";
  import Num from "../Num.svelte";
  import { BANDS, response, STARTS } from "./tone.js";
  import { spectrum } from "./graph.js";
  import { trackOf, clipById } from "../seq/clips.svelte.js";
  let { id = null, clip = null, values = {}, set } = $props();

  const W = 268, H = 132, TOP = 18; // dB at the upper edge
  const NAMES = { cut: "Low cut", low: "Lows", one: "Body", two: "Middle", three: "Clearness", high: "Highs" };
  const X = hz => (Math.log(hz / 20) / Math.log(1000)) * W, hertz = x => 20 * 1000 ** Math.max(0, Math.min(1, x / W)), Y = db => H / 2 - (db / TOP) * (H / 2 - 8);
  let hand = $state("one"), cv = $state(), box = $state(), tried = $state(null), shown = $derived(tried ?? values);
  const at = name => shown[name] ?? BANDS[name].slice(1);
  let line = $derived(Array.from({ length: 90 }, (_, i) => { const x = (i / 89) * W; return `${i ? "L" : "M"}${x.toFixed(1)} ${Y(Math.max(-TOP - 4, response(shown, hertz(x)))).toFixed(1)}`; }).join(""));
  const round = v => [Math.round(v[0] >= 1000 ? v[0] / 10 : v[0]) * (v[0] >= 1000 ? 10 : 1), ...v.slice(1).map(x => +x.toFixed(2))];
  const write = (name, v, how) => { const next = { ...values }; if (v) next[name] = round(v); else delete next[name]; set(next, how); };
  const part = (k, x) => at(hand).map((v, i) => (i === k ? x : v));

  function pull(e, name) {
    if (e.button) return; e.preventDefault(); hand = name; const r = box.getBoundingClientRect(), was = at(name); let v = null;
    const keep = live((v, how) => write(name, v, how));
    const move = ev => { const db = ((H / 2 - ((ev.clientY - r.top) / r.height) * H) / (H / 2 - 8)) * TOP; v = [hertz(((ev.clientX - r.left) / r.width) * W), ...(name === "cut" ? [] : [Math.abs(db) < 0.4 ? 0 : Math.max(-TOP, Math.min(TOP, db))]), ...was.slice(2)]; if (name === "cut") v.push(0); tried = { ...values, [name]: v }; keep.ontry(v); };
    const up = () => { removeEventListener("pointermove", move); removeEventListener("pointerup", up); tried = null; if (v) keep.onchange(v); };
    addEventListener("pointermove", move); addEventListener("pointerup", up);
  }
  function wheel(e) { const v = at(hand); if (v.length < 3) return; e.preventDefault(); write(hand, [v[0], v[1], Math.max(0.1, Math.min(18, v[2] * (e.deltaY < 0 ? 1.15 : 0.87)))]); }
  const wheeled = el => { el.addEventListener("wheel", wheel, { passive: false }); return { destroy: () => el.removeEventListener("wheel", wheel) }; };
  // What is heard now, behind the curve: the loudest of each column.
  onMount(() => everyFrame(() => {
    const g = cv?.getContext("2d"), s = spectrum(id ?? trackOf(clipById(clip))?.id); if (!g) return; g.clearRect(0, 0, W, H); if (!s) return;
    g.fillStyle = getComputedStyle(cv).color; g.beginPath(); g.moveTo(0, H);
    for (let x = 0; x <= W; x += 2) { const a = Math.max(1, Math.floor(hertz(x) / 11.72)), b = Math.min(2047, Math.max(a, Math.floor(hertz(x + 2) / 11.72))); let m = -140; for (let i = a; i <= b; i++) if (s[i] > m) m = s[i]; g.lineTo(x, H - Math.max(0, Math.min(1, (m + 100) / 85)) * H); }
    g.lineTo(W, H); g.fill();
  }));
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div class="curve" bind:this={box} use:wheeled>
  <canvas bind:this={cv} width={W} height={H}></canvas>
  <svg viewBox="0 0 {W} {H}" preserveAspectRatio="none" aria-hidden="true">
    {#each [100, 1000, 10000] as hz}<line x1={X(hz)} x2={X(hz)} y1="0" y2={H} />{/each}<line x1="0" x2={W} y1={H / 2} y2={H / 2} /><path d={line} />
  </svg>
  {#each Object.keys(BANDS) as name}{@const v = at(name)}<button class="pt" class:moved={!!shown[name]} class:hand={hand === name} style:left="{(X(v[0]) / W) * 100}%" style:top="{(Y(v[1] ?? 0) / H) * 100}%" title="{NAMES[name]}. Pull it. Double click: as it was" aria-label={NAMES[name]} onpointerdown={e => pull(e, name)} onclick={() => (hand = name)} ondblclick={() => write(name, null)}></button>{/each}
  {#each [[100, "100"], [1000, "1k"], [10000, "10k"]] as [hz, t]}<small style:left="{(X(hz) / W) * 100}%">{t}</small>{/each}
</div>
<div class="nums">
  <Num label={NAMES[hand]} title="{NAMES[hand]}: where" value={Math.round(at(hand)[0])} min={20} max={20000} step={10} unit=" Hz" base={BANDS[hand][1]} {...live((v, how) => write(hand, part(0, v), how))} />
  <Num label="By" title="How much louder or quieter" disabled={hand === "cut"} value={+(at(hand)[1] ?? 0).toFixed(1)} min={-24} max={24} step={0.5} unit=" dB" base={0} {...live((v, how) => write(hand, part(1, v), how))} />
</div>
<div class="chips starts">{#each STARTS as [name, v]}{@const on = JSON.stringify(v) === JSON.stringify(values)}<button aria-pressed={on} onclick={() => set(on ? {} : structuredClone(v))}>{name}</button>{/each}</div>

<style>
  .starts { display: grid; grid-template-columns: repeat(3, 1fr); gap: 5px; margin: 8px 0 4px; } .starts button { height: 30px; min-height: 0; padding: 0; border-radius: 10px; font-size: 13px; font-weight: 500; }
  .curve { position: relative; height: 132px; border-radius: 12px; background: var(--page); overflow: hidden; touch-action: none; margin-bottom: 8px; }
  canvas, svg { position: absolute; inset: 0; width: 100%; height: 100%; } canvas { color: var(--hover); }
  line { stroke: var(--line); stroke-width: 1; vector-effect: non-scaling-stroke; } path { fill: none; stroke: var(--marigold); stroke-width: 2; vector-effect: non-scaling-stroke; }
  .pt { position: absolute; width: 18px; height: 18px; margin: -9px; border-radius: 50%; display: grid; place-items: center; cursor: grab; touch-action: none; } .pt::before { content: ""; width: 9px; height: 9px; border-radius: 50%; border: 2px solid var(--dim); background: var(--page); } .pt.moved::before { background: var(--marigold); border-color: var(--marigold); } .pt.hand::before, .pt:hover::before { outline: 2px solid var(--text); outline-offset: 1px; }
  small { position: absolute; bottom: 2px; padding-left: 4px; font-size: 11px; color: var(--faint); pointer-events: none; }
</style>
