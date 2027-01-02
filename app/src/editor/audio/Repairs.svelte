<script>
  // What is wrong with a sound, put right: hum, clicks, crackle, a sharp S. A light shows what it
  // seems to need.
  import { live } from "../seq/clips.svelte.js";
  import Icon from "../../ui/Icon.svelte";
  import Slide from "../../ui/Slide.svelte";
  import Switch from "../../ui/Switch.svelte";
  import Spectrum from "./Spectrum.svelte";
  import { needsOf } from "./sides.svelte.js";
  import { stepOf, withStep } from "./strips.js";
  // `clip`: its id, "" for the recording.
  let { clip = "", chain = [], set } = $props();
  const ROWS = [["hum", "Hum", "The tone of the mains and what rings above it"], ["clicks", "Clicks", "Clicks and pops"], ["ess", "Sharp S", "Softer where an S is sharp"]];
  let need = $derived(needsOf(clip)), open = $state(false), look = $state(false), boxes = $derived(stepOf(chain, "parts")?.values?.boxes ?? []);
  let wants = $derived(["hum", "clicks", "crackle", "ess"].filter(k => need?.[k] && !stepOf(chain, k))), some = $derived(["hum", "clicks", "crackle", "ess"].some(k => stepOf(chain, k)));
  const much = name => { const s = stepOf(chain, name); return s && s.on !== false ? s.values?.amount ?? 0.5 : 0; };
  const put = (name, v, how) => set(withStep(chain, name, v ? { ...(name === "hum" ? { hz: need?.hum ?? 50 } : {}), amount: v } : null), how);
  // Clicks are taken out of the file itself, which is made anew: only when the slider is let go.
  const way = name => { const all = live((v, how) => put(name, v / 100, how)); return name === "clicks" ? { onchange: all.onchange } : all; };
</script>

<button class="head" aria-expanded={open || some} onclick={() => (open = !open)}>Repairs{#if wants.length}<i title="It seems to need some"></i>{/if}<Icon name={open || some ? "down" : "right"} size={16} /></button>
{#if open || some}
  {#each ROWS as [name, label, title]}<div class:wants={wants.includes(name)}><Slide {label} title={wants.includes(name) ? "It seems to need this. " + title : title} value={Math.round(much(name) * 100)} say={v => (v ? v + "%" : "Off")} {...way(name)} /></div>{/each}
  <div class:wants={wants.includes("crackle")}><Switch label="Crackle" title="The tops a microphone cut off when it was too loud are drawn again" on={much("crackle") > 0} set={v => put("crackle", v ? 1 : 0)} /></div>
  <div class="set"><span>Parts of it</span><button class="see" title="See the sound as a picture, and turn down what you box in" onclick={() => (look = true)}>{boxes.length ? (boxes.length === 1 ? "1 box" : boxes.length + " boxes") : "Look at it"}<Icon name="right" size={16} /></button></div>
{/if}
{#if look}<Spectrum {clip} {boxes} set={v => set(withStep(chain, "parts", v.length ? { boxes: v } : null))} close={() => (look = false)} />{/if}

<style>
  .head { display: flex; align-items: center; gap: 6px; font: 600 15.5px var(--ui); margin: 12px 0 2px; height: 28px; text-align: left; } .head :global(svg) { color: var(--dim); } .head:hover { color: var(--marigold-text); }
  i { width: 7px; height: 7px; border-radius: 50%; background: var(--marigold); flex: none; }
  .wants { position: relative; } .wants::before { content: ""; position: absolute; left: -11px; top: 11px; width: 6px; height: 6px; border-radius: 50%; background: var(--marigold); }
  .see { display: flex; align-items: center; gap: 4px; font-weight: 600; } .see :global(svg) { color: var(--dim); } .see:hover { color: var(--marigold-text); }
</style>
