<script>
  // What is seldom changed: how fine the picture is, what makes it, and what the file says about itself.
  import Choose from "../../ui/Choose.svelte";
  import Slide from "../../ui/Slide.svelte";
  import Rename from "../../ui/Rename.svelte";
  import Loudness from "../audio/Loudness.svelte";
  import { fine, graded, mixed } from "./ask.js";
  import { by, drop, have, keep, preset, want } from "./want.svelte.js";
  let { one } = $props(); // one: a single picture, which has none of it but the words
  let p = $derived(preset()), naming = $state(false), changed = $derived(["size", "fps", "quality", "rate"].some(k => want[k] != null));
  const RATES = [[0, "As it needs"], [2500, "2.5 Mb/s"], [5000, "5 Mb/s"], [8000, "8 Mb/s"], [16000, "16 Mb/s"], [40000, "40 Mb/s"]];
  const SAYS = [["title", "Title"], ["maker", "Made by"], ["date", "Date"], ["place", "Place", "Not said"], ["licence", "Licence", "Not said"], ["credits", "Credits", "None"]];
  let rate = $derived(want.rate ?? p?.rate ?? 0);
  const fps = v => (want.fps = v === (p?.fps ?? 0) ? null : v);
</script>

{#if p?.picture && !one}<div class="set"><span>Frames a second</span><Choose label="Frames a second" value={want.fps ?? p.fps ?? 0} options={[...new Set([0, 15, 24, 25, 30, 50, 60, p.fps ?? 0])].sort((a, b) => a - b).map(v => [v, v ? String(v) : "As it is"])} pick={fps} /></div>{/if}
{#if graded(p) && !one}
  <Slide label="Quality" value={-(want.quality ?? p.quality ?? have.cq)} min={-36} max={-12} say={v => fine(-v)} onchange={v => (want.quality = -v === (p.quality ?? have.cq) ? null : -v)} />
  <div class="set"><span>At most</span><Choose label="At most" value={rate} options={RATES.some(r => r[0] === rate) ? RATES : [...RATES, [rate, rate / 1000 + " Mb/s"]]} pick={v => (want.rate = v === (p.rate ?? 0) ? null : v)} /></div>
  <div class="set"><span>Made by</span><Choose label="Made by" value={have.encoder} options={[["auto", "By itself"], ["card", "This graphics card"], ["processor", "The processor, slower and a little finer"]]} pick={by} /></div>
{/if}
{#if one}{:else if changed}<div class="set">{#if naming}<Rename value={p.name + " 2"} done={name => { naming = false; if (name) keep(mixed($state.snapshot(p), $state.snapshot(want), name)); }} />{:else}<span>Changed from {p.name}</span><button class="quiet strong" onclick={() => (naming = true)}>Keep as my own</button>{/if}</div>
{:else if p?.own}<div class="set"><span>One of your own</span><button class="quiet strong" onclick={() => drop(p.id)}>Remove it</button></div>{/if}
{#if p?.sound !== "none" && !one}<Loudness {p} />{/if}
<span class="title">In the file</span>
{#each SAYS as [k, name, none = ""]}
  <label><span>{name}</span>{#if k === "credits"}<textarea class="txt" rows="2" placeholder={none} value={want.about[k] ?? have.about[k] ?? ""} oninput={e => (want.about[k] = e.target.value)}></textarea>{:else}<input class="txt" type={k === "date" ? "date" : "text"} placeholder={none} value={want.about[k] ?? have.about[k] ?? ""} oninput={e => (want.about[k] = e.target.value)}>{/if}</label>
{/each}

<style>
  .title { display: block; margin: 14px 2px 6px; font-weight: 700; } label { display: grid; grid-template-columns: 74px 1fr; align-items: center; gap: 8px; margin-bottom: 6px; } label span { color: var(--dim); } textarea { font-size: 14px; }
</style>
