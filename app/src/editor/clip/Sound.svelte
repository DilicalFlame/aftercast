<script>
  // What a sound has to change: a clip on a sound track, or the sound of a picture in hand.
  import Slide from "../../ui/Slide.svelte";
  import Switch from "../../ui/Switch.svelte";
  import Num from "../Num.svelte";
  import { change, dB, gainOf, live } from "../seq.svelte.js";
  import Steps from "../audio/Steps.svelte";
  let { clip: c } = $props();
  const set = (key, v, how) => change(c.id, x => { if (v == null) delete x[key]; else x[key] = v; }, how);
</script>

<Slide label="Loudness" value={dB(c.gain ?? 1)} min={-40} max={12} step={0.5} say={v => (v > 0 ? "+" : "") + v + " dB"} {...live((d, how) => set("gain", gainOf(d) === 1 ? null : gainOf(d), how))} />
<div class="chips strip">{#each [["Quiet", -14], ["Under", -8], ["Even", 0], ["Loud", 4]] as [name, d]}<button aria-pressed={Math.abs(dB(c.gain ?? 1) - d) < 0.3} title="{d} dB" onclick={() => set("gain", d ? gainOf(d) : null)}>{name}</button>{/each}</div>
<Switch label="Goes down when you speak" on={!!c.duck} set={v => set("duck", v || null)} />
<Switch label="Starts again at its end" on={!!c.loop} set={v => set("loop", v || null)} />
<Slide label="Left or right" value={Math.round((c.pan ?? 0) * 100)} min={-100} max={100} step={5} say={v => (v ? Math.abs(v) + (v < 0 ? " left" : " right") : "Middle")} {...live((v, how) => set("pan", v ? v / 100 : null, how))} />
<Slide label="Higher or lower" value={c.pitch ?? 0} min={-12} max={12} step={1} say={v => (v ? `${v > 0 ? "+" : ""}${v} half ${Math.abs(v) === 1 ? "tone" : "tones"}` : "As it is")} {...live((v, how) => set("pitch", v || null, how))} />
<Slide label="Fades in over" value={c.fade_in ?? 0} max={5} step={0.1} say={v => v.toFixed(1) + " s"} {...live((v, how) => set("fade_in", v || null, how))} />
<Slide label="Fades out over" value={c.fade_out ?? 0} max={5} step={0.1} say={v => v.toFixed(1) + " s"} {...live((v, how) => set("fade_out", v || null, how))} />
<Steps clip={c.id} chain={c.chain ?? []} set={(v, how) => set("chain", v.length ? v : null, how)} ask={c.id} />
<div class="set"><span>Starts at</span><Num plain value={c.from ?? 0} min={0} step={0.1} unit=" s" title="Where in its file it starts" {...live((v, how) => set("from", v || null, how))} /></div>
