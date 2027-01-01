<script>
  // What is heard. Each input is one bar: its name on it, its volume how far it is filled, and
  // how loud it is now along the bottom. The microphone and the computer are here; pages and
  // videos, silent most of the time, are in the mixer with everything.
  import { onMount } from "svelte";
  import Dialog from "../ui/Dialog.svelte";
  import Icon from "../ui/Icon.svelte";
  import { menu } from "../ui/Menu.svelte";
  import { L, tell, meters } from "./live.svelte.js";
  let { h = "h2", row = false } = $props(); // in a bar: two of them, without a heading, and the way to the rest beside them
  onMount(meters);
  const own = a => /(input|output)_capture|process/.test(a.kind), overlay = a => /^aftercast ./i.test(a.name);
  const plain = a => a.kind.includes("input_capture") ? "Mic" : a.kind.includes("output_capture") ? "Computer" : overlay(a) ? a.name[10].toUpperCase() + a.name.slice(11) : a.name;
  const part = db => Math.max(0, Math.min(1, (db + 60) / 60)); // -60 dB to 0 dB
  let all = $derived((L.v?.obs.audio ?? []).toSorted((a, b) => (plain(b) === "Mic") - (plain(a) === "Mic") || own(b) - own(a) || overlay(a) - overlay(b)));
  let twice = $derived(new Set(all.map(plain).filter((n, i, l) => l.indexOf(n) !== i)));
  const word = a => (twice.has(plain(a)) ? a.name : plain(a));
  let rest = $derived(all.filter(a => !own(a))), few = $derived(rest.length < 3 ? all : all.filter(own)), open = $state(false), listed = $derived(row ? few.slice(0, 2) : few);
  let loudest = $derived(Math.max(-60, ...rest.filter(a => !a.muted).map(a => L.levels[a.name] ?? -60)));
  let sliding = $state({});
  const more = (e, a) => menu(e, [[a.muted ? "Turn it on" : "Turn it off", () => tell("mute", { input: a.name, on: !a.muted }), { icon: a.muted ? "vol" : "mute" }], ["As loud as it came", () => tell("volume", { input: a.name, db: 0 }), { icon: "undo", key: "0 dB" }], null, ["Every sound", () => (open = true), { icon: "gear" }]]);
  const GROUPS = [["You and your computer", own], ["Videos and pages", a => !own(a) && !overlay(a)], ["Overlays", a => !own(a) && overlay(a)]];
</script>

{#snippet bar(a)}
  {@const db = sliding[a.name] ?? a.volume_db}
  <div class="bar" role="presentation" oncontextmenu={e => more(e, a)} class:off={a.muted} style:--p="calc(14px + (100% - 14px) * {part(db)})">
    <i class="now" class:hot={(L.levels[a.name] ?? -60) > -6} style:width="{a.muted ? 0 : part(L.levels[a.name] ?? -60) * 100}%"></i>
    <input type="range" min="0" max="1" step="0.005" value={part(db)} aria-label="Volume of {a.name}" title={a.name}
      oninput={e => (sliding[a.name] = e.target.value * 60 - 60)}
      onchange={e => { tell("volume", { input: a.name, db: Math.round((e.target.value * 60 - 60) * 10) / 10 }); setTimeout(() => delete sliding[a.name], 800); }}
      ondblclick={() => tell("volume", { input: a.name, db: 0 })}>
    <button title={a.muted ? `Turn ${a.name} on` : `Turn ${a.name} off`} aria-label={a.muted ? `Turn ${a.name} on` : `Turn ${a.name} off`} aria-pressed={!a.muted} onclick={() => tell("mute", { input: a.name, on: !a.muted })}><Icon name={a.muted ? "mute" : a.kind.includes("input_capture") ? "mic" : "vol"} size={17} /></button>
    <span>{word(a)}</span><small>{a.muted ? "Off" : `${Math.round(db)} dB`}</small>
  </div>
{/snippet}

<div class="sound" class:beside={row}>
  <div class="head">{#if !row}<svelte:element this={h}>Sound</svelte:element>{/if}
    {#if listed.length < all.length}<button title="Every sound" onclick={() => (open = true)}>{#if row}<Icon name="gear" size={18} /><span>{all.length}</span>{:else}All {all.length}<Icon name="right" size={15} />{/if}<i style:width="{part(loudest) * 100}%"></i></button>{/if}</div>
  {#each listed as a (a.name)}{@render bar(a)}{:else}<p class="dim">{L.v?.obs.scenes.length ? "OBS has no sound in it" : "Shows when OBS is open"}</p>{/each}
</div>

{#if open}
  <Dialog label="Every sound" width={980} close={() => (open = false)}>
    <div class="mixer"><h2>Every sound</h2>
      {#each GROUPS as [name, of]}{@const some = all.filter(of)}
        {#if some.length}<h3>{name}</h3><div class="grid">{#each some as a (a.name)}{@render bar(a)}{/each}</div>{/if}
      {/each}</div>
  </Dialog>
{/if}

<style>
  .sound { display: grid; grid-template-columns: minmax(0, 1fr); gap: 7px; flex: none; }
  .beside { grid-template-columns: minmax(0, 1fr) auto; gap: 4px 6px; } .beside .bar { background: linear-gradient(90deg, var(--hover) var(--p), var(--raised) var(--p)); } .beside .head { grid-area: 1 / 2 / 3; align-items: stretch; } .beside .head button { width: 54px; height: auto; margin: 0; padding: 0; border-radius: 14px; flex-direction: column; justify-content: center; gap: 2px; background: var(--raised); font-size: 14px; } .beside .head button:hover { background: var(--hover); } .beside .head button:not(:has(i)) { display: none; }
  .head { display: flex; align-items: center; justify-content: space-between; min-height: 28px; } .head > :global(:first-child) { font-size: 19px; }
  .head button { position: relative; overflow: hidden; display: flex; align-items: center; gap: 4px; height: 28px; padding: 0 5px 0 10px; margin-right: -5px; border-radius: 9px; font-weight: 600; font-size: 14px; color: var(--dim); } .head button:hover { background: var(--raised); color: var(--text); }
  .head i { position: absolute; left: 0; bottom: 0; height: 2px; background: var(--moss); transition: width .12s linear; }
  .bar { position: relative; height: 42px; border-radius: 14px; overflow: hidden; display: flex; align-items: center; background: linear-gradient(90deg, var(--hover) var(--p), var(--panel) var(--p)); font-weight: 600; } .bar:focus-within:has(input:focus-visible) { box-shadow: 0 0 0 2px var(--marigold); }
  .now { position: absolute; left: 0; bottom: 0; height: 3px; background: var(--moss); transition: width .12s linear; pointer-events: none; } .hot { background: var(--marigold); }
  .bar button { position: relative; width: 42px; height: 42px; flex: none; display: grid; place-items: center; border-radius: 14px; } .bar button:hover { background: #8883; }
  .bar span, .bar small { position: relative; pointer-events: none; } .bar span { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; } .bar small { padding: 0 19px 0 8px; font-size: 13.5px; font-weight: 500; font-variant-numeric: tabular-nums; }
  .off { color: var(--faint); background: linear-gradient(90deg, var(--raised) var(--p), var(--panel) var(--p)); } .off button { color: var(--red); }
  input { appearance: none; position: absolute; inset: 0 6px; width: calc(100% - 12px); height: 100%; margin: 0; background: none; cursor: ew-resize; outline: none; }
  input::-webkit-slider-runnable-track { height: 42px; background: none; } input::-webkit-slider-thumb { appearance: none; width: 4px; height: 20px; margin-top: 11px; border-radius: 2px; background: var(--dim); } .bar:hover input::-webkit-slider-thumb { background: var(--text); }
  .mixer { padding: 26px 26px 24px; } .mixer h2 { font-size: 28px; } h3 { font-size: 15px; color: var(--dim); margin: 18px 2px 8px; }
  .grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(270px, 1fr)); gap: 8px; } .grid .bar { background: linear-gradient(90deg, var(--hover) var(--p), var(--raised) var(--p)); }
</style>
