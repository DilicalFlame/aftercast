<script>
  // What a sound has to change: a clip on a sound track, or the sound of a picture in hand.
  import Slide from "../../ui/Slide.svelte";
  import Switch from "../../ui/Switch.svelte";
  import Num from "../Num.svelte";
  import { onMount } from "svelte";
  import { everyFrame } from "../frames.js";
  import { change, dB, gainOf, into, live, put, value, withLine } from "../seq.svelte.js";
  import { PLAIN } from "../audio/duck.js";
  import { mine } from "../audio/lines.js";
  import Steps from "../audio/Steps.svelte";
  import { ax, total } from "../core.svelte.js";
  import { fitSong, heardOf, KINDS, kindOf, setKind, song, songLong } from "../seq/music.svelte.js";
  let { clip: c } = $props();
  let kind = $derived(kindOf(c)), guess = $derived(heardOf(c)), long = $derived(songLong(c.id)), rest = $derived(long ? total() - ax(song(c.id)[0].start) : 0);
  const set = (key, v, how) => change(c.id, x => { if (v == null) delete x[key]; else x[key] = v; }, how);
  let own = $derived(c.keys?.gain), now = $state(0), loud = $derived(own ? Math.round(value(own, now) * 2) / 2 : dB(c.gain ?? 1));
  onMount(() => everyFrame(() => { if (own && Math.abs(into(c) - now) > 0.02) now = into(c); }));
  const level = (d, how) => (own ? change(c.id, x => { x.keys.gain = put(x.keys.gain, into(x), d); }, how) : set("gain", gainOf(d) === 1 ? null : gainOf(d), how));
  const tidy = how => { const out = Object.fromEntries(Object.entries(how).filter(([k, v]) => v !== PLAIN[k])); return Object.keys(out).length ? out : null; };
</script>

<div class="kinds" role="group" aria-label="What kind of sound it is" title={c.sound ? "What it is" : guess ? `It sounds like this, ${Math.round(guess.sure * 100)}% sure. Press to put it right` : "What is it?"}>{#each KINDS as [k, name] (k)}<button aria-pressed={kind === k} class:guess={!c.sound} onclick={() => setKind(c.id, k)}>{name}</button>{/each}</div>
{#if long}<div class="set"><span>Made to last</span><span class="two"><Num plain value={+long.toFixed(1)} min={5} max={3600} step={1} unit=" s" title="Type how long it is to be. It is cut where it goes on alike, and keeps its real ending" onchange={v => fitSong(c.id, v)} /><button class="quiet" disabled={Math.abs(rest - long) < 0.2} title="So that it ends with the video" onclick={() => fitSong(c.id, rest)}>To the end</button></span></div>{/if}
<Slide label={own ? "Loudness here" : "Loudness"} title={own ? "It follows its line on the timeline. This moves the point at the playhead" : null} value={loud} min={-40} max={12} step={0.5} say={v => (v > 0 ? "+" : "") + v + " dB"} {...live(level)} />
{#if own}<button class="quiet" onclick={() => change(c.id, x => { x.keys = withLine(x.keys, "gain"); if (!x.keys) delete x.keys; })}>Take its line away</button>{:else}<div class="chips strip">{#each [["Quiet", -14], ["Under", -8], ["Even", 0], ["Loud", 4]] as [name, d]}<button aria-pressed={Math.abs(dB(c.gain ?? 1) - d) < 0.3} title="{d} dB" onclick={() => set("gain", d ? gainOf(d) : null)}>{name}</button>{/each}</div>{/if}
<Switch label="Goes down when you speak" on={!!c.duck} set={v => set("duck", v || null)} />
{#if c.duck}
  <div class="nums">
    {#each [["by", "By", 0, 40, 1, " dB", "How much quieter it gets"], ["before", "Before", 0, 3, 0.05, " s", "It is down this long before the first word"], ["back", "Back in", 0.1, 8, 0.1, " s", "How slowly it comes back"], ["pause", "After", 0.2, 20, 0.1, " s", "It comes back only after a pause longer than this"]] as [k, label, min, max, step, unit, title]}<Num {label} {title} {min} {max} {step} {unit} value={c.ducking?.[k] ?? PLAIN[k]} base={PLAIN[k]} {...live((v, how) => set("ducking", tidy({ ...c.ducking, [k]: v }), how))} />{/each}
  </div>
  <button class="quiet" title="The line it follows becomes points you can pull. It no longer follows your words" onclick={() => change(c.id, mine)}>Make it mine</button>
{/if}
<Switch label="Starts again at its end" on={!!c.loop} set={v => set("loop", v || null)} />
<Slide label="Left or right" value={Math.round((c.pan ?? 0) * 100)} min={-100} max={100} step={5} say={v => (v ? Math.abs(v) + (v < 0 ? " left" : " right") : "Middle")} {...live((v, how) => set("pan", v ? v / 100 : null, how))} />
<Slide label="Higher or lower" value={c.pitch ?? 0} min={-12} max={12} step={1} say={v => (v ? `${v > 0 ? "+" : ""}${v} half ${Math.abs(v) === 1 ? "tone" : "tones"}` : "As it is")} {...live((v, how) => set("pitch", v || null, how))} />
<Slide label="Fades in over" value={c.fade_in ?? 0} max={5} step={0.1} say={v => v.toFixed(1) + " s"} {...live((v, how) => set("fade_in", v || null, how))} />
<Slide label="Fades out over" value={c.fade_out ?? 0} max={5} step={0.1} say={v => v.toFixed(1) + " s"} {...live((v, how) => set("fade_out", v || null, how))} />
<Steps clip={c.id} chain={c.chain ?? []} set={(v, how) => set("chain", v.length ? v : null, how)} ask={c.id} />
<div class="set"><span>Starts at</span><Num plain value={c.from ?? 0} min={0} step={0.1} unit=" s" title="Where in its file it starts" {...live((v, how) => set("from", v || null, how))} /></div>

<style>.kinds { display: flex; gap: 4px; margin: 2px 0 6px; } .kinds button { flex: 1; height: 30px; border-radius: 10px; font-size: 14px; font-weight: 600; color: var(--dim); background: var(--raised); } .kinds button:hover { color: var(--text); } .kinds [aria-pressed="true"] { background: var(--text); color: var(--page); } .kinds [aria-pressed="true"].guess { background: none; color: var(--text); box-shadow: inset 0 0 0 1.5px var(--faint); } .two { display: flex; align-items: center; gap: 6px; }
.quiet { margin-left: -10px; justify-self: start; } .nums { margin: 4px 0; }</style>
