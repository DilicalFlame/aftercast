<script>
  // What a sound goes through: its tone, how even it is, its two sides. The same for a clip, a
  // track, the voice and all of it.
  import { onMount } from "svelte";
  import { everyFrame } from "../frames.js";
  import { live } from "../seq/clips.svelte.js";
  import Slide from "../../ui/Slide.svelte";
  import Num from "../Num.svelte";
  import Choose from "../../ui/Choose.svelte";
  import Icon from "../../ui/Icon.svelte";
  import Tone from "./Tone.svelte";
  import { numbers } from "./even.js";
  import { stepOf, withStep } from "./strips.js";
  import { heldOf } from "./mixer.js";
  import { held } from "./graph.js";
  import { onlySide } from "./sides.svelte.js";
  import Repairs from "./Repairs.svelte";
  import Places from "./Places.svelte";
  import Takes from "./Takes.svelte";
  // `id`: the strip, or `clip`: the clip. `ask`: whose sides are looked at ("": the recording).
  let { id = null, clip = null, chain = [], set, ask = null } = $props();

  let even = $derived(stepOf(chain, "even")), five = $derived(numbers(even?.values ?? { amount: 0 })), sides = $derived(stepOf(chain, "sides")?.values ?? {});
  let finer = $state(false), bar = $state(), only = $derived(ask == null ? null : onlySide(ask));
  const put = (name, values, how) => set(withStep(chain, name, values), how);
  const evenly = (v, how) => put("even", v ? { amount: v / 100 } : null, how);
  const one = (k, v, how) => put("even", { amount: 0.5, ...even?.values, [k]: v }, how);
  const side = (patch, how) => { const v = { ...sides, ...patch }; if (!v.how) delete v.how; if (v.width === 1) delete v.width; put("sides", v, how); };
  onMount(() => everyFrame(() => { if (bar) bar.style.transform = `scaleX(${Math.min(1, Math.max(0, -(clip ? heldOf(clip) : held(id)) / 18)).toFixed(3)})`; }));
</script>

{#if only && !sides.how}<button class="offer" onclick={() => side({ how: only })}><Icon name="swap" size={18} /><span><b>{only === "left" ? "Left" : "Right"} to both</b><small>Only the {only} side has sound</small></span></button>{/if}
{#if id === "voice"}<Takes />{/if}
{#if ask != null}<Repairs clip={ask} {chain} {set} />{/if}
<h3>Tone</h3>
<Tone {id} {clip} values={stepOf(chain, "tone")?.values ?? {}} set={(v, how) => put("tone", v, how)} />
<Slide label="Even" title="Loud words come down and quiet ones come up" value={Math.round((even ? even.values?.amount ?? 0.5 : 0) * 100)} say={v => (v ? v + "%" : "As it is")} {...live(evenly)} />
<div class="held" title="How much it holds back right now"><i bind:this={bar}></i></div>
<button class="finer" aria-expanded={finer} disabled={!even} onclick={() => (finer = !finer)}>Finer<Icon name={finer && even ? "down" : "right"} size={16} /></button>
{#if finer && even}
  <div class="nums">
    <Num label="From" title="What is louder than this is held back" value={+five.threshold.toFixed(1)} min={-60} max={0} step={0.5} unit=" dB" {...live((v, how) => one("threshold", v, how))} />
    <Num label="To one" title="So many dB more become one" value={+five.ratio.toFixed(1)} min={1} max={20} step={0.1} {...live((v, how) => one("ratio", v, how))} />
    <Num label="Grabs in" title="How fast it takes hold" value={five.attack} min={0.1} max={500} step={1} unit=" ms" {...live((v, how) => one("attack", v, how))} />
    <Num label="Lets go in" title="How slowly it lets go" value={five.release} min={10} max={3000} step={10} unit=" ms" {...live((v, how) => one("release", v, how))} />
    <Num label="Lifted" title="All of it is louder by this after" value={+five.makeup.toFixed(1)} min={0} max={30} step={0.5} unit=" dB" {...live((v, how) => one("makeup", v, how))} />
  </div>
{/if}
<Places {chain} {set} />
<h3>Sides</h3>
<div class="set"><span>Heard</span><Choose label="Which side is heard" value={sides.how ?? ""} options={[["", "As recorded"], ["left", "Left in both"], ["right", "Right in both"], ["swap", "Swapped"]]} pick={v => side({ how: v })} /></div>
<Slide label="Width" value={Math.round((sides.width ?? 1) * 100)} min={0} max={200} step={5} say={v => (v ? (v === 100 ? "As it is" : v + "%") : "One point")} {...live((v, how) => side({ width: v / 100 }, how))} />

<style>
  h3 { font: 600 15.5px var(--ui); margin: 14px 0 4px; }
  .held { height: 4px; border-radius: 2px; background: var(--hover); overflow: hidden; margin: 2px 0 4px; } .held i { display: block; height: 100%; background: var(--marigold); transform: scaleX(0); transform-origin: right; }
  .finer { display: flex; align-items: center; gap: 4px; height: 28px; color: var(--dim); font-weight: 500; font-size: 14px; } .finer:hover:not(:disabled) { color: var(--text); } .finer:disabled { opacity: .5; }
  .offer { display: flex; align-items: center; gap: 12px; padding: 10px 14px; margin: 8px 0 0; border-radius: 14px; background: var(--raised); text-align: left; } .offer:hover { background: var(--hover); } .offer b { display: block; font-weight: 600; } small { color: var(--dim); font-size: 14px; }
</style>
