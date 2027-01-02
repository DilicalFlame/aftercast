<script>
  // How loud an export is to be: for which place, what the sound measures now, and what an export
  // changes about it.
  import { app, change, start } from "../core.svelte.js";
  import Choose from "../../ui/Choose.svelte";
  import Num from "../Num.svelte";
  const PLACES = [["", "As it is"], ["-14", "YouTube, -14"], ["-16", "Podcast, -16"], ["-23", "Television, -23"], ["own", "Your own"]];
  let { p = null } = $props(); // the preset of an export, which may ask for one
  let P = $derived(app.P), own = $derived(P.loudness), to = $derived(own ?? p?.loudness ?? null), mine = $state(false), place = $derived(own == null ? "" : !mine && PLACES.some(p => p[0] === String(to)) ? String(to) : "own");
  let more = $derived(P.loud && to != null ? to - P.loud.whole : 0), busy = $derived(!!app.job?.running && app.job.kind === "loud");
  const set = v => change("api/loudness", { lufs: v });
  const pick = v => { mine = v === "own"; set(v === "" ? null : v === "own" ? to ?? -14 : +v); };
  const say = v => v.toFixed(1);
</script>

<span class="title">Loudness</span>
<div class="set"><span>For</span><Choose label="How loud" value={place} options={p?.loudness != null ? [["", `${p.name}, ${p.loudness}`], ...PLACES.slice(1)] : PLACES} {pick} /></div>
{#if place === "own"}<div class="set"><span>Wanted</span><Num value={to} min={-30} max={-8} step={0.5} unit=" LUFS" onchange={set} /></div>{/if}
<div class="set"><span>Measured</span>{#if P.loud}<b title="Its highest peak is {say(P.loud.peak)} dB">{say(P.loud.whole)} LUFS</b>{:else}<button class="quiet strong" disabled={!!app.job?.running} onclick={() => start("api/loud")}>{busy ? "Measuring" + (app.job.fraction ? ` ${Math.round(app.job.fraction * 100)}%` : "") : "Measure it"}</button>{/if}</div>
<p class="what">{!P.loud ? (to == null ? "It is exported as loud as you hear it" : "It is measured when you export") : to == null || Math.abs(more) < 0.3 ? "It stays as loud as it is" : `The export is ${say(Math.abs(more))} dB ${more > 0 ? "louder" : "quieter"}${P.loud.peak + more > -1.8 ? ", its peaks held below -1 dB" : ""}`}</p>

<style>
  .title { display: block; margin: 0 2px 4px; color: var(--dim); font-weight: 500; } .set { margin: 0 2px; } .set .quiet { margin-right: -10px; }
  .what { margin: 2px 2px 14px; color: var(--dim); font-size: 14px; line-height: 1.35; min-height: 2.7em; }
</style>
