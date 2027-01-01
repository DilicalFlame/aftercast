<script>
  // How one strip of the mixer sounds, at the right: the voice, a track, or all of it.
  import { ui } from "../core.svelte.js";
  import { dB, gainOf, live } from "../seq/clips.svelte.js";
  import { setStrip, strips } from "./strips.js";
  import Icon from "../../ui/Icon.svelte";
  import Slide from "../../ui/Slide.svelte";
  import Steps from "./Steps.svelte";

  let s = $derived(strips().find(x => x.id === ui.strip));
  const pan = v => (v ? Math.abs(v) + (v < 0 ? " left" : " right") : "Middle");
</script>

{#if s}{#key s.id}
  <header><span class="face"><Icon name={s.icon} size={20} /></span><div class="grow"><b class="say" title={s.name}>{s.name}</b><small>{s.whole ? "Every sound together" : s.id === "voice" ? "What you recorded" : "Every sound on this track"}</small></div>
    <button class="tool" title="Close" aria-label="Close" onclick={() => (ui.strip = "")}><Icon name="close" size={18} /></button></header>
  <div class="box">
    <Steps id={s.id} chain={s.chain} set={(chain, how) => setStrip(s.id, { chain }, how)} ask={s.id === "voice" ? "" : null} />
    <h3>Level</h3>
    {#if s.keys}<div class="set"><span>It moves</span><button class="quiet" onclick={() => setStrip(s.id, { keys: undefined })}>Let it stand still</button></div>{/if}
    <Slide label="Loudness" value={dB(s.gain)} min={-40} max={12} step={0.5} say={v => (v > 0 ? "+" : "") + v + " dB"} {...live((d, how) => setStrip(s.id, { gain: gainOf(d) }, how))} />
    {#if !s.whole}<Slide label="Left or right" value={Math.round(s.pan * 100)} min={-100} max={100} step={5} say={pan} {...live((v, how) => setStrip(s.id, { pan: v / 100 }, how))} />{/if}
  </div>
{/key}{/if}

<style>
  header { display: flex; align-items: center; gap: 12px; padding: 14px 14px 10px; background: none; height: auto; } .grow { min-width: 0; flex: 1; }
  .face { width: 42px; height: 42px; border-radius: 12px; background: var(--raised); display: grid; place-items: center; flex: none; }
  b { font: 600 17px var(--head); display: block; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; } small { color: var(--dim); font-size: 14px; }
  h3 { font: 600 15.5px var(--ui); margin: 14px 0 2px; }
  .box { flex: 1; min-height: 0; overflow-y: auto; padding: 0 16px 16px; display: grid; grid-template-columns: minmax(0, 1fr); align-content: start; gap: 2px; }
</style>
