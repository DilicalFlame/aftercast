<script>
  // What is heard: each input's volume, how loud it is now, and whether it is on.
  import { onMount } from "svelte";
  import Icon from "../ui/Icon.svelte";
  import { L, tell, meters } from "./live.svelte.js";
  let { h = "h2" } = $props();
  onMount(meters);
  const word = a => a.kind.includes("input_capture") ? "Mic" : a.kind.includes("output_capture") ? "Computer" : a.name;
  const part = db => Math.max(0, Math.min(1, (db + 60) / 60)); // -60 dB to 0 dB
  let all = $derived(L.v.obs.audio.toSorted((a, b) => word(b).startsWith("Mic") - word(a).startsWith("Mic")));
  let sliding = $state({});
  let many = $derived(name => all.filter(a => word(a) === word(name)).length > 1);
</script>

<div class="sound">
  <svelte:element this={h}>Sound</svelte:element>
  {#each all as a (a.name)}
    {@const db = sliding[a.name] ?? a.volume_db}
    <div class="in" class:off={a.muted}>
      <button class="who" title={a.muted ? `Turn ${a.name} on` : `Turn ${a.name} off`} aria-pressed={!a.muted} onclick={() => tell("mute", { input: a.name, on: !a.muted })}>
        <Icon name={a.kind.includes("input_capture") ? (a.muted ? "mute" : "mic") : a.muted ? "mute" : "vol"} size={17} /><span>{many(a) ? a.name : word(a)}</span></button>
      <span class="bar">
        <input type="range" min="0" max="1" step="0.005" value={part(db)} aria-label="Volume of {a.name}" style:--p="{part(db) * 100}%"
          oninput={e => (sliding[a.name] = e.target.value * 60 - 60)}
          onchange={e => { tell("volume", { input: a.name, db: Math.round((e.target.value * 60 - 60) * 10) / 10 }); setTimeout(() => delete sliding[a.name], 800); }}
          ondblclick={() => tell("volume", { input: a.name, db: 0 })}>
        <i style:width="{a.muted ? 0 : part(L.levels[a.name] ?? -60) * 100}%" class:hot={(L.levels[a.name] ?? -60) > -6}></i>
      </span>
      <small>{a.muted ? "Off" : `${Math.round(db)} dB`}</small>
    </div>
  {:else}<p class="dim">Shows when OBS is open</p>{/each}
</div>

<style>
  .sound { display: grid; gap: 2px; }
  .sound > :global(:first-child) { font-size: 19px; margin-bottom: 6px; }
  .in { display: grid; grid-template-columns: minmax(96px, 34%) 1fr 48px; align-items: center; height: 32px; gap: 10px; }
  .who { display: flex; align-items: center; gap: 11px; min-width: 0; text-align: left; border-radius: 9px; height: 30px; padding: 0 6px; margin-left: -6px; font-weight: 500; } .who:hover { background: var(--raised); }
  .who span { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .off { color: var(--faint); }
  .bar { position: relative; display: block; height: 22px; }
  .bar i { position: absolute; left: 0; bottom: 4px; height: 3px; border-radius: 2px; background: var(--moss); transition: width .12s linear; pointer-events: none; } .bar i.hot { background: var(--marigold); }
  .bar::after { content: ""; position: absolute; left: 0; right: 0; bottom: 4px; height: 3px; border-radius: 2px; background: var(--raised); z-index: -1; }
  .bar { z-index: 0; }
  input { appearance: none; position: absolute; inset: 0; width: 100%; height: 14px; margin: 0; background: none; cursor: pointer; }
  input::-webkit-slider-runnable-track { height: 4px; border-radius: 2px; background: linear-gradient(90deg, var(--text) var(--p), var(--hover) var(--p)); }
  input::-webkit-slider-thumb { appearance: none; width: 14px; height: 14px; margin-top: -5px; border-radius: 50%; background: var(--text); box-shadow: 0 1px 4px #0006; }
  .off input { opacity: .5; }
  small { text-align: right; font-size: 13.5px; color: var(--dim); font-variant-numeric: tabular-nums; }
</style>
