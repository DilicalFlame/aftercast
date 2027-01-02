<script>
  // The mixer, in the timeline's place: a strip for the voice, for every sound track, and for all
  // of it, each with its meter. A strip's values are the track's own.
  import { onMount } from "svelte";
  import { app, audio, ui } from "../core.svelte.js";
  import { everyFrame } from "../frames.js";
  import { hint } from "../../ui/actions.svelte.js";
  import Icon from "../../ui/Icon.svelte";
  import Num from "../Num.svelte";
  import { choose, dB, live, tlx } from "../seq/clips.svelte.js";
  import { levelAt, setStrip, slide, solo, stepOf, strips, withStep } from "./strips.js";
  import { bus } from "../seq/music.svelte.js";
  import { WAYS } from "./record.js";
  import Choose from "../../ui/Choose.svelte";
  import { again, held, loud, peaks } from "./graph.js";
  import { response } from "./tone.js";

  let list = $derived(strips()), target = $derived(app.P.loudness ?? -14);
  const LOW = -48, tall = db => Math.max(0, Math.min(1, (db - LOW) / (0 - LOW))), level = x => 20 * Math.log10(x || 1e-6);
  const open = id => { choose(null); ui.strip = ui.strip === id ? "" : id; };
  const curve = v => Array.from({ length: 30 }, (_, i) => `${i ? "L" : "M"}${((i / 29) * 84).toFixed(1)} ${(11 - Math.max(-10, Math.min(10, response(v, 20 * 1000 ** (i / 29)) * 0.6))).toFixed(1)}`).join("");

  let carry = $state(""), onto = $state(""); // a strip dragged by its name onto another: the two go through one group

  // The meters move with the sound, past the page's own state: what they show is gone at once.
  let moved = $state({}); // where a strip that moves is now
  let box = $state(), over = $state({}), says = $state({}); const tops = new Map();
  onMount(() => everyFrame(() => {
    for (const el of box?.querySelectorAll("[data-meter]") ?? []) {
      const id = el.dataset.meter, now = performance.now(), p = peaks(id);
      [0, 1].forEach(i => {
        const v = audio.paused ? 0 : p[i] ?? 0, key = id + i, was = tops.get(key) ?? { v: 0, t: 0, y: 0 }; if (v >= was.v || now - was.t > 1000) { was.v = v; was.t = now; }
        was.y = Math.max(v, was.y * 0.88); tops.set(key, was); const bar = el.children[i]; // falls slowly, so that it can be read
        bar.style.setProperty("--y", tall(level(was.y)).toFixed(3)); bar.style.setProperty("--top", tall(level(was.v)).toFixed(3)); if (v > 1 && !over[id]) over[id] = true;
      });
    }
    for (const el of box?.querySelectorAll("[data-held]") ?? []) el.style.transform = `scaleX(${Math.min(1, Math.max(0, -held(el.dataset.held) / 18)).toFixed(3)})`;
    const now = {}; for (const s of list) for (const k of ["gain", "pan"]) { const v = levelAt(s.id, k, audio.currentTime); if (v !== undefined) now[s.id + k] = k === "gain" ? Math.round(dB(v) * 2) / 2 : Math.round(v * 20) / 20; }
    for (const k in { ...moved, ...now }) if (moved[k] !== now[k]) { if (now[k] === undefined) delete moved[k]; else moved[k] = now[k]; }
    const next = { now: say(loud.short), all: say(loud.whole), peak: say(loud.peak) }; for (const k in next) if (says[k] !== next[k]) says[k] = next[k];
  }));
  const say = v => (v > -69 ? v.toFixed(1) : "-");
  const place = v => Math.max(0, Math.min(100, ((v + 36) / 28) * 100)); // -36 to -8 LUFS along the gauge
  let heard = $derived(says.now && says.now !== "-" ? +says.now : null);
</script>

<div class="mixer">
  <div class="side">
    <button class="back" title="Back to the timeline{hint("mixer")}" onclick={() => (ui.mixer = false)}><Icon name="left" size={16} />Timeline</button>
    <div class="loud" title="As the players measure it. It starts again when you go back">
      <b>{says.now ?? "-"}</b><small>LUFS now</small>
      <div class="gauge"><i class="zone" style:left="{place(target - 1)}%" style:width="{place(target + 1) - place(target - 1)}%"></i>{#if heard != null}<i class="here" style:left="{place(heard)}%"></i>{/if}</div>
      <p><span>All of it</span><span>{says.all ?? "-"}</span></p><p><span>Highest peak</span><span class:bad={+says.peak > -1}>{says.peak ?? "-"}</span></p><p><span>Wanted</span><span>{target}</span></p>
      <button class="again" onclick={again}>Start again</button>
    </div>
    <div class="moves" title="While it plays, what you move in the mixer is written as points, and plays again like that"><span>Keep my moves</span><Choose label="Keep my moves" value={tlx.moves} options={WAYS} pick={v => (tlx.moves = v)} /></div>
  </div>
  <div class="strips" bind:this={box}>
    {#each list as s (s.id)}
      {@const even = stepOf(s.chain, "even")}{@const tone = stepOf(s.chain, "tone")?.values ?? {}}
      <section class:on={ui.strip === s.id} class:whole={s.whole} class:onto={onto === s.id} class:bused={!!s.to}
        ondragover={e => { if (carry && carry !== s.id && s.id !== "voice" && !s.whole) { e.preventDefault(); onto = s.id; } }} ondragleave={() => (onto = "")} ondrop={e => { e.preventDefault(); if (carry) bus(carry, s.id); carry = onto = ""; }}
        class:off={s.off || (tlx.solo.length && !tlx.solo.includes(s.id) && !s.whole)} aria-label={s.name}>
        <button class="name" title={s.to ? `${s.name}: its sound. It goes through ${s.to}` : `${s.name}: its sound. Drag it onto another to make a group`} draggable={s.id !== "voice" && !s.whole} ondragstart={e => { carry = s.id; e.dataTransfer.effectAllowed = "move"; e.dataTransfer.setData("text/plain", s.id); }} ondragend={() => (carry = onto = "")} onclick={() => open(s.id)}><Icon name={s.icon} size={16} /><span>{s.name}</span></button>
        <button class="tone" title="Its tone" aria-label="The tone of {s.name}" onclick={() => open(s.id)}><svg viewBox="0 0 84 22" preserveAspectRatio="none" aria-hidden="true"><path d={curve(tone)} /></svg></button>
        <div class="row" title="Even: loud words come down, quiet ones come up"><Num label="Even" value={Math.round((even ? even.values?.amount ?? 0.5 : 0) * 100)} min={0} max={100} unit="%" base={0} plain {...live((v, how) => setStrip(s.id, { chain: withStep(s.chain, "even", v ? { amount: v / 100 } : null) }, how))} /><i class="held"><i data-held={s.id}></i></i></div>
        {#if s.whole}<div class="row"></div>{:else}<input class="pan" type="range" min="-100" max="100" step="5" value={(moved[s.id + "pan"] ?? s.pan) * 100} aria-label="Left or right" title="{s.pan ? Math.round(Math.abs(s.pan) * 100) + (s.pan < 0 ? " left" : " right") : "Middle"}. Double click: the middle"
          oninput={e => slide(s.id, "pan", e.target.value / 100)} onchange={e => slide(s.id, "pan", e.target.value / 100, true)} ondblclick={() => slide(s.id, "pan", 0, true)}>{/if}
        <div class="fade">
          <input type="range" min="-40" max="12" step="0.5" value={moved[s.id + "gain"] ?? Math.max(-40, dB(s.gain))} aria-label="How loud {s.name} is" title="Double click: as it was" oninput={e => slide(s.id, "gain", +e.target.value)} onchange={e => slide(s.id, "gain", +e.target.value, true)} ondblclick={() => slide(s.id, "gain", 0, true)}>
          <div class="meter" data-meter={s.id}><i></i><i></i></div>
          <button class="red" class:lit={over[s.id]} title={over[s.id] ? "It was too loud. Press to put the light out" : "Lights when it is too loud"} aria-label="Too loud" onclick={() => (over[s.id] = false)}></button>
        </div>
        <div class="foot">
          {#if !s.whole}<button aria-pressed={s.off} title={s.off ? "Sound back on" : "Silence it"} aria-label="Silence {s.name}" onclick={() => setStrip(s.id, { off: !s.off })}><Icon name={s.off ? "mute" : "vol"} size={15} /></button>
          <button aria-pressed={tlx.solo.includes(s.id)} class="solo" title="Hear only this. With Ctrl, beside the others picked. An export has them all" aria-label="Hear only {s.name}" onclick={e => solo(s.id, e.ctrlKey)}>S</button>{/if}
          <Num value={moved[s.id + "gain"] ?? dB(s.gain)} min={-40} max={12} step={0.5} base={0} title="How loud it is, in dB" plain ontry={v => slide(s.id, "gain", v)} onchange={v => slide(s.id, "gain", v, true)} />
        </div>
      </section>
    {/each}
  </div>
</div>

<style>
  .mixer { position: absolute; inset: 0; z-index: 4; background: var(--ink); display: grid; grid-template-columns: 184px minmax(0, 1fr); }
  .side { padding: 2px 16px 10px 4px; display: flex; flex-direction: column; min-height: 0; overflow: hidden auto; }
  .back { display: flex; align-items: center; gap: 6px; height: 30px; padding: 0 10px 0 6px; border-radius: 9px; color: var(--dim); font-weight: 600; font-size: 14px; align-self: start; flex: none; } .back:hover { background: var(--raised); color: var(--text); }
  .loud { padding: 8px 8px 0; } .loud b { font: 700 28px/1 var(--head); font-variant-numeric: tabular-nums; display: inline-block; min-width: 72px; } .loud small { color: var(--dim); font-size: 13px; }
  .gauge { position: relative; height: 8px; border-radius: 4px; background: var(--hover); margin: 10px 0 8px; } .zone { position: absolute; top: 0; bottom: 0; background: var(--moss); border-radius: 3px; } .here { position: absolute; top: -3px; bottom: -3px; width: 3px; margin-left: -1px; border-radius: 2px; background: var(--text); }
  p { margin: 0; display: flex; justify-content: space-between; font-size: 13.5px; line-height: 1.65; color: var(--dim); } p span:last-child { color: var(--text); font-weight: 600; font-variant-numeric: tabular-nums; } p .bad { color: var(--red) !important; }
  .again { color: var(--dim); font-size: 13.5px; height: 26px; } .again:hover { color: var(--text); }
  .moves { margin-top: auto; padding: 6px 8px 0; display: grid; color: var(--dim); font-size: 13.5px; } .moves :global(.choose) { margin-left: -8px; height: 30px; font-size: 14px; color: var(--text); justify-self: start; }
  .strips { display: flex; gap: 6px; padding: 2px 8px 10px 0; overflow: auto hidden; min-height: 0; }
  section { flex: none; width: 104px; border-radius: 14px; background: var(--panel); padding: 6px 10px 8px; display: flex; flex-direction: column; gap: 4px; min-height: 0; height: auto; border: 2px solid transparent; } section.on { border-color: var(--faint); } section.whole { position: sticky; right: 0; background: var(--raised); margin-left: auto; }
  section.onto { border-color: var(--marigold); } .bused { box-shadow: inset 0 3px 0 -1px var(--marigold); }
  .off > :not(.foot) { opacity: .45; }
  .name { display: flex; align-items: center; gap: 6px; height: 24px; font-weight: 600; font-size: 14px; flex: none; min-width: 0; } .name span { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; } .name :global(svg) { color: var(--dim); } .name:hover { color: var(--marigold-text); }
  .tone { height: 24px; flex: none; border-radius: 6px; background: var(--page); overflow: hidden; } .tone svg { width: 100%; height: 100%; } .tone path { fill: none; stroke: var(--marigold); stroke-width: 1.6; vector-effect: non-scaling-stroke; } .tone:hover { background: var(--hover); }
  .row { height: 26px; flex: none; position: relative; } .row :global(.num) { width: 100%; justify-content: space-between; height: 20px; } .held { position: absolute; left: 0; right: 0; bottom: 2px; height: 3px; border-radius: 2px; background: var(--hover); overflow: hidden; } .held i { display: block; height: 100%; background: var(--marigold); transform: scaleX(0); transform-origin: right; }
  input { appearance: none; margin: 0; background: none; cursor: pointer; }
  .pan { width: 100%; height: 18px; flex: none; } .pan::-webkit-slider-runnable-track { height: 3px; border-radius: 2px; background: linear-gradient(90deg, var(--hover) 49%, var(--faint) 49% 51%, var(--hover) 51%); } .pan::-webkit-slider-thumb { appearance: none; width: 12px; height: 12px; margin-top: -4.5px; border-radius: 50%; background: var(--text); }
  .fade { flex: 1; min-height: 40px; position: relative; display: grid; grid-template-columns: 1fr 26px; } .fade input { writing-mode: vertical-lr; direction: rtl; width: 26px; height: 100%; justify-self: center; min-height: 0; } .fade input::-webkit-slider-runnable-track { width: 4px; border-radius: 2px; background: var(--hover); } .fade input::-webkit-slider-thumb { appearance: none; width: 24px; height: 12px; margin-left: -10px; border-radius: 4px; background: var(--text); box-shadow: 0 1px 4px #0006; }
  .meter { display: flex; gap: 3px; padding-top: 12px; } .meter i { flex: 1; border-radius: 2px; background: var(--hover); position: relative; overflow: hidden; }
  .meter i::before { content: ""; position: absolute; inset: 0; background: linear-gradient(0deg, var(--moss) 62%, var(--marigold) 80%, var(--red) 97%); clip-path: inset(calc(100% - var(--y, 0) * 100%) 0 0 0); } .meter i::after { content: ""; position: absolute; left: 0; right: 0; height: 2px; bottom: calc(var(--top, 0) * 100% - 2px); background: var(--text); }
  .red { position: absolute; right: 0; top: 0; width: 26px; height: 9px; border-radius: 3px; background: var(--hover); } .red.lit { background: var(--red); }
  .foot { display: flex; align-items: center; gap: 3px; height: 24px; flex: none; } .foot button { width: 22px; height: 22px; border-radius: 6px; display: grid; place-items: center; color: var(--dim); background: var(--raised); font-weight: 700; font-size: 12px; flex: none; } .whole .foot { justify-content: center; } .foot button:hover { color: var(--text); background: var(--hover); } .foot [aria-pressed="true"] { background: var(--red); color: var(--on-red); } .foot .solo[aria-pressed="true"] { background: var(--marigold); color: var(--on-marigold); }
  .foot :global(.num) { margin-left: auto; padding: 0; min-width: 0; white-space: nowrap; } .foot :global(.num b) { font-size: 12.5px; } .whole .foot :global(.num) { margin: 0; }
</style>
