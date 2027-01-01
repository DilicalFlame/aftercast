<script>
  // While it records: the chapter you are in and what comes next, what was marked, and the takes
  // so far. Nothing is ever cut from the file, only left out of the edit.
  import { onMount } from "svelte";
  import { api } from "../lib/api.js";
  import { clock } from "../lib/time.js";
  import { fail } from "../shell/shell.svelte.js";
  import { act, can, hint, keyOf, onKey } from "../ui/actions.svelte.js";
  import Dialog from "../ui/Dialog.svelte";
  import { editScene } from "../overlays/store.svelte.js";
  import Icon from "../ui/Icon.svelte";
  import { L, at, by, length, mic, paused, recording, stamp, tell } from "./live.svelte.js";
  import Banner from "./Banner.svelte";
  import Monitor from "./Monitor.svelte";
  import Naming from "./Naming.svelte";
  import OnScreen from "./OnScreen.svelte";
  import Plan from "./Plan.svelte";
  import Scenes from "./Scenes.svelte";
  import Sound from "./Sound.svelte";
  import Takes from "./Takes.svelte";
  import { plan } from "./times.js";

  let { on } = $props();
  let v = $derived(L.v), box = $state(null), note = $state(""), field = $state();
  let now = $derived(length(v)), m = $derived(mic(v)), still = $derived(paused(v));
  let own = $derived(v.state.checkpoints.map(c => ({ ...c, at: at(v, c.pressed_at) ?? 0 })).sort((a, b) => a.at - b.at));
  let here = $derived(own.at(-1)), items = $derived(plan(v.outline));
  let used = $derived(new Set(own.map(c => c.title.toLowerCase()))), next = $derived(items.filter(p => !used.has(p.title.toLowerCase())));
  let min = $derived(items.find(p => p.title.toLowerCase() === here?.title.toLowerCase())?.min), into = $derived(here ? now - here.at : now);
  let list = $derived([
    ...v.state.marks.map(([t, w]) => [t, "star", w || "Good moment"]), ...v.state.notes.map(([t, w]) => [t, "note", w]),
    ...v.state.retakes.map(([a, b]) => [b, "cut", `Cut ${Math.round((Date.parse(b) - Date.parse(a)) / 1000)} seconds`]),
  ].sort((a, b) => Date.parse(b[0]) - Date.parse(a[0])));
  // Silent for too long: heard from the page's own meters, since it opened or was told to be quiet.
  let fine = $state(Date.now()), quiet = $derived(m && !still && recording(v) ? (L.now, (Date.now() - Math.max(L.heard, fine)) / 1000) : 0);
  $effect(() => { if (still) fine = Date.now(); });
  let deaf = $derived(v.record.silent_mic_s > 0 && quiet > v.record.silent_mic_s);
  const pause = () => tell("record", { action: still ? "resume" : "pause" });
  onMount(() => can("record", {
    "live-chapter": () => (box = { do: "chapter", t: stamp() }), "live-mark": () => tell("mark", { pressed_at: stamp(), ...by }), "live-note": () => field.focus(),
    "take-cut": () => tell("retake", { pressed_at: stamp(), ...by }), "take-cut-mark": () => tell("retake", { since_mark: true, pressed_at: stamp(), ...by }),
    "record-pause": pause, "live-hide": () => tell("privacy", by), "live-scene": () => editScene(v.state.scene ?? v.scenes.main),
  }));
  function keys(e) {
    if (!on || box || e.repeat || e.target.closest("input, textarea, [contenteditable], dialog, [popover]")) return;
    if (onKey(e, ["record"])) e.preventDefault();
  }
  let noted = null; // when the note was begun
  function write(e) { if (e.key === "Escape") { note = ""; field.blur(); } if (e.key !== "Enter" || !note.trim()) return; tell("note", { text: note.trim(), pressed_at: noted ?? stamp(), ...by }); note = ""; noted = null; field.blur(); }
</script>

<svelte:window onkeydown={keys} />
<div class="page">
  <Banner />
  <div class="cols">
    <div class="left">
      <section class="ch">
        <p class="past">{#each own.slice(0, -1).slice(-3) as c (c.cid)}<span><Icon name="check" size={15} />{c.title}<small>{clock(c.at)}</small></span>{/each}</p>
        <h1 title={here?.title}>{here?.title ?? "No chapter yet"}</h1>
        {#if min}<div class="gauge" class:late={into > min * 60}><i style:width="{Math.min(100, into / min / 0.6)}%"></i></div>{/if}
        <p class="dim">{here ? `${clock(into)} into this.` : `${clock(now)} so far.`}{min ? ` You planned about ${min} minutes.` : ""}</p>
        {#if still}<div class="halt"><b>Paused</b><p>Nothing is being kept. OBS and your mic stay ready.</p><button class="btn big" onclick={pause}><Icon name="play" size={18} />Go on</button></div>
        {:else}<div class="after"><div>{#if next[0]}<small>Next</small><h2>{next[0].title}</h2>{#if next[1]}<p>Then {next[1].title}</p>{/if}{/if}</div>
          <span>{#if next[0]}<button class="btn raised" onclick={() => tell("checkpoint", { title: next[0].title, pressed_at: stamp(), ...by })}><Icon name="flag" size={16} />Start this chapter</button>{/if}<button class="btn" onclick={() => (box = "plan")}><Icon name="note" size={16} />{items.length ? "Change the plan" : "Plan the chapters"}</button></span></div>{/if}
      </section>
      <section class="panel marks"><h2>Marks and notes</h2>
        <div class="list">{#each list as [t, icon, w]}<div><time>{clock(at(v, t) ?? 0)}</time><Icon name={icon} size={16} /><span title={w}>{w}</span></div>{:else}<p class="dim">Nothing yet</p>{/each}</div>
        <label><input bind:this={field} bind:value={note} placeholder="Write a note" aria-label="Write a note" maxlength="500" onfocus={() => (noted = stamp())} onkeydown={write}><kbd>{keyOf("live-note")}</kbd></label></section>
      <Takes {own} />
      {#if deaf}<div class="deaf" role="alert"><Icon name="mute" size={38} /><div><h1>I cannot hear you</h1><p>{m.name.replace(/^Microphone \((.*)\)$/, "$1")} {m.muted ? "is off" : `has been silent for ${Math.round(quiet)} seconds`}. Still recording.</p></div>
        {#if m.muted}<button class="btn big" onclick={() => { tell("mute", { input: m.name, on: false }); fine = Date.now(); }}><Icon name="mic" size={18} />Turn it on</button>{/if}<button class="btn big" onclick={() => (fine = Date.now() + 60000)}>I am just quiet</button></div>{/if}
    </div>
    <aside><Monitor {on} word="Recording" /><Scenes /><Sound />
      {#if m}<div class="heard"><p><span>Mic was heard</span><b class:red={deaf}>{m.muted ? "It is off" : quiet < 3 ? "Just now" : `${Math.round(quiet)} s ago`}</b></p>{#if v.record.silent_mic_s}<p><span>If it goes quiet</span><b>Warns after {v.record.silent_mic_s} s</b></p>{/if}</div>{/if}<OnScreen h="On screen" /></aside>
  </div>
  <nav aria-label="What to do now">
    <button onclick={() => act("live-chapter", null, ["record"])}><Icon name="flag" size={17} />New chapter<kbd>{keyOf("live-chapter")}</kbd></button><button onclick={() => act("live-mark", null, ["record"])}><Icon name="star" size={17} />Mark<kbd>{keyOf("live-mark")}</kbd></button><button onclick={() => act("live-note", null, ["record"])}><Icon name="note" size={17} />Note<kbd>{keyOf("live-note")}</kbd></button><hr>
    <button title="Leaves it out of the edit. The file keeps it" onclick={() => act("take-cut", null, ["record"])}><Icon name="cut" size={17} />Cut last {v.record.retake_s} s<kbd>{keyOf("take-cut")}</kbd></button><button title="Leaves out everything since the last mark, chapter or cut{hint("take-cut-mark")}" onclick={() => act("take-cut-mark", null, ["record"])}><Icon name="undo" size={17} />Back to last mark</button><hr>
    <button onclick={pause}><Icon name={still ? "play" : "pause"} size={17} />{still ? "Go on" : "Pause"}<kbd>{keyOf("record-pause")}</kbd></button>
    <button aria-pressed={v.state.privacy} onclick={() => act("live-hide", null, ["record"])}><Icon name={v.state.privacy ? "eye" : "lock"} size={17} />{v.state.privacy ? "Show my screen" : "Hide my screen"}<kbd>{keyOf("live-hide")}</kbd></button>
    {#if m}<button class:off={m.muted} onclick={() => tell("mute", { input: m.name, on: !m.muted })}><Icon name={m.muted ? "mute" : "mic"} size={17} />{m.muted ? "Mic off" : "Mic on"}</button>{/if}
    <button class="btn next bare" onclick={() => tell("record", { action: "stop" })}>Stop</button>
  </nav>
</div>

{#if box?.do}<Naming what={box.do} t={box.t} close={() => (box = null)} />
{:else if box === "plan"}<Dialog label="Your plan" width={560} close={() => (box = null)}><div class="plan"><Plan /></div></Dialog>{/if}

<style>
  .page { height: 100%; display: flex; flex-direction: column; padding: 12px 16px 14px; gap: 14px; max-width: 2000px; margin: 0 auto; } .plan { padding: 10px 44px 16px 10px; }
  .cols { flex: 1; min-height: 0; display: grid; grid-template-columns: 3fr minmax(290px, .94fr); gap: 16px; } .left { position: relative; display: grid; grid-template-columns: 1.54fr 1fr; grid-template-rows: minmax(0, 1.28fr) minmax(170px, 1fr); gap: 16px; min-height: 0; min-width: 0; }
  aside { display: flex; flex-direction: column; gap: 18px; overflow: auto; scrollbar-gutter: stable; margin-right: -12px; min-width: 0; } .heard p { display: flex; justify-content: space-between; min-height: 28px; font-size: 14px; } .heard span { color: var(--dim); } .heard .red { color: var(--red); }
  .ch { min-width: 0; padding: 4px 16px 0; display: flex; flex-direction: column; overflow: hidden; } .past { display: flex; gap: 24px; min-height: 24px; white-space: nowrap; overflow: hidden; color: var(--dim); font-weight: 500; } .past span { display: flex; align-items: center; gap: 9px; } .past :global(svg) { color: var(--moss-text); }
  .ch h1 { font-size: clamp(44px, 5.6vw, 84px); line-height: 1.12; font-weight: 800; letter-spacing: -.03em; overflow: hidden; display: -webkit-box; -webkit-box-orient: vertical; -webkit-line-clamp: 2; flex: none; } .gauge { height: 8px; border-radius: 4px; background: var(--hover); max-width: 560px; margin: 8px 0 12px; overflow: hidden; flex: none; } .gauge i { display: block; height: 100%; border-radius: 4px; background: var(--marigold); } .late i { background: var(--red); }
  .after { margin-top: auto; display: flex; align-items: flex-end; justify-content: space-between; gap: 14px; color: var(--text); padding-bottom: 6px; } .after h2 { font-size: 27px; } .after small, .after p { color: var(--dim); font-size: 15px; font-weight: 600; } .after span { display: flex; flex-direction: column; align-items: flex-end; gap: 4px; } .after > div { min-width: 0; } .after .btn { height: 40px; font-size: 14.5px; }
  .halt { margin: auto -16px 0; border-radius: 26px; background: var(--marigold); color: var(--on-marigold); display: flex; align-items: center; gap: 26px; padding: 18px 16px 18px 24px; } .halt b { font: 800 34px var(--head); } .halt p { flex: 1; font-weight: 500; } .halt .btn { background: var(--on-marigold); color: var(--marigold); }
  .marks { padding: 16px 12px 12px; display: flex; flex-direction: column; min-height: 0; min-width: 0; } .marks h2 { font-size: 20px; padding: 0 8px 10px; } .list { flex: 1; min-height: 0; overflow: auto; scrollbar-width: none; } .list > p { padding: 4px 8px; } .list div { display: grid; grid-template-columns: 52px 16px 1fr; gap: 14px; align-items: center; min-height: 38px; font-weight: 500; } time { text-align: right; color: var(--dim); font-size: 14px; font-variant-numeric: tabular-nums; } .list span { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  label { height: 44px; border-radius: 14px; background: var(--raised); display: flex; align-items: center; padding: 0 16px; flex: none; } label:focus-within { box-shadow: inset 0 0 0 2px var(--marigold); } label input { flex: 1; min-width: 0; border: 0; background: none; outline: none; user-select: text; }
  .deaf { position: absolute; inset: 0 0 auto; border-radius: 28px; background: var(--red); color: var(--on-red); display: flex; align-items: center; gap: 12px; padding: 30px 26px 30px 36px; box-shadow: 0 14px 40px #0007; } .deaf div { flex: 1; padding-left: 20px; } .deaf h1 { font-size: 40px; font-weight: 800; } .deaf p { font-weight: 500; } .deaf .btn { background: var(--on-red); color: var(--red); }
  nav { align-self: center; display: flex; align-items: center; gap: 2px; background: var(--raised); border-radius: 20px; padding: 7px 8px 7px 12px; flex: none; } nav > button:not(.btn) { display: flex; align-items: center; gap: 9px; height: 40px; padding: 0 11px; border-radius: 12px; font-weight: 600; font-size: 14.5px; white-space: nowrap; } nav > button:not(.btn):hover { background: var(--hover); } nav [aria-pressed="true"] { color: var(--marigold-text); } nav .off { color: var(--red); } kbd { font: 500 12.5px var(--ui); color: var(--faint); } nav hr { width: 1px; height: 22px; border: 0; background: var(--line); margin: 0 7px; } nav .btn { height: 42px; margin-left: 4px; }
  @media (max-width: 1340px) { nav kbd { display: none; } nav > button:not(.btn) { padding: 0 8px; } }
</style>
