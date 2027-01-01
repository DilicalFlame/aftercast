<script>
  // The stretches of the recording a short is made of, by their times.
  import { clock } from "../core.svelte.js";
  import Icon from "../../ui/Icon.svelte";
  import Choose from "../../ui/Choose.svelte";
  import { span } from "./short.svelte.js";
  let { short, play } = $props();
  let sel = $derived(short.sel);
  const read = text => text.split(":").reduce((s, x) => s * 60 + parseFloat(x), 0); // 1:22:05.2, or 82:05.2
  function typed(i, which, e) { const t = read(e.target.value); if (Number.isFinite(t)) short.setRange(i, { [which]: +t.toFixed(2) }); else e.target.value = clock(sel.item.ranges[i][which]); }
</script>

{#each sel.item.ranges as r, i}{@const c = sel.cuts[i]}
  <div class="range" class:on={i === play.cur && !play.free}><button class="num" title="Hear it" onclick={() => { play.toStretch(i); play.play(); }}>{i + 1}</button>
    <input class="txt" type="text" value={clock(r.start)} aria-label="Starts at" onchange={e => typed(i, "start", e)}><button class="tx" title="Start where you are ([)" onclick={() => short.setRange(i, { start: +play.source.toFixed(2) })}>Here</button>
    <span class="dim">to</span><input class="txt" type="text" value={clock(r.end)} aria-label="Ends at" onchange={e => typed(i, "end", e)}><button class="tx" title="End where you are (])" onclick={() => short.setRange(i, { end: +play.source.toFixed(2) })}>Here</button>
    <Choose label="Speed" value={r.speed} options={[...new Set([1, 1.5, 2, 4, 8, r.speed])].sort((a, b) => a - b).map(s => [s, s + "x"])} pick={v => short.setRange(i, { speed: v })} />
    <span class="grow"></span><small>{c ? clock(span(c)) : ""}</small>
    <button class="tool" aria-label="Take this stretch out" title="Take it out" disabled={sel.item.ranges.length < 2} onclick={() => short.save({ ranges: sel.item.ranges.filter((_, n) => n !== i) })}><Icon name="trash" size={16} /></button></div>
{/each}

<style>
  small { color: var(--dim); font-size: 14.5px; }
  .range { display: flex; align-items: center; gap: 6px; padding: 5px 4px 5px 6px; border-radius: 12px; } .range.on { background: var(--raised); } .range .txt { width: 104px; height: 34px; padding: 0 10px; font-size: 15px; font-variant-numeric: tabular-nums; }
  .range.on .txt { background: var(--hover); } .range .tx { color: var(--dim); padding: 0 8px; height: 30px; font-weight: 500; } .num { width: 30px; height: 30px; min-height: 0; border-radius: 50%; font-weight: 600; background: var(--hover); }
</style>
