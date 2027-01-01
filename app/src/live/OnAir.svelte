<script>
  // While it is live, or rehearsed: the chat, who waits for an answer, the chapters, what
  // viewers see and hear, and the few things to do about it.
  import { onMount } from "svelte";
  import { api } from "../lib/api.js";
  import { tint, seriesOf } from "../lib/projects.js";
  import { clock } from "../lib/time.js";
  import { go, fail, say } from "../shell/shell.svelte.js";
  import { editScene } from "../overlays/store.svelte.js";
  import { act, can, keyOf, onKey } from "../ui/actions.svelte.js";
  import Icon from "../ui/Icon.svelte";
  import { menu } from "../ui/Menu.svelte";
  import { L, at, by, length, mic, overlay, since, stamp, tell } from "./live.svelte.js";
  import Banner from "./Banner.svelte";
  import Chapters from "./Chapters.svelte";
  import Chat from "./Chat.svelte";
  import Delay from "./Delay.svelte";
  import Description from "./Description.svelte";
  import EndBox from "./EndBox.svelte";
  import Monitor from "./Monitor.svelte";
  import Naming from "./Naming.svelte";
  import OnScreen from "./OnScreen.svelte";
  import Scenes from "./Scenes.svelte";
  import Sound from "./Sound.svelte";
  import Stand from "./Stand.svelte";
  import Waiting from "./Waiting.svelte";

  let { on } = $props();
  let v = $derived(L.v), pretend = $derived(v.kind === "rehearse");
  let box = $state(null); // what is open over the page: chapter, mark, note, end, delay, description, name
  let weak = $state(true); // the weak connection card, until it is put away
  let bad = $derived(v.youtube?.stream === "active" && v.youtube.health === "bad");
  $effect(() => { if (!bad) weak = true; });
  let stage = $derived(v.ending_at ? "ending" : v.state.privacy ? "hidden" : v.state.brb ? "break" : v.starting_since ? "soon" : bad && weak ? "weak" : null);
  let m = $derived(mic(v));
  let pushed = $derived(v.state.last_push?.[0]);

  function more(e) {
    menu(e, [
      ["The description", () => (box = "description"), { key: keyOf("live-description") }],
      ["The name of the stream", () => (box = "name")],
      ["Measure the delay", () => (box = "delay"), { key: keyOf("live-delay") }],
      [overlay(v, "captions") ? "Hide captions" : "Show captions", captions, { key: keyOf("live-captions") }], null,
      ["Edit the scene", scene, { key: keyOf("live-scene") }],
      v.state.obs_record === "started" || v.state.obs_record === "resumed" ? ["Stop OBS recording", () => tell("record", { action: "stop" })] : ["Start OBS recording", () => tell("record", { action: "start" })],
      ...(pretend ? [] : [["Copy the link", () => navigator.clipboard.writeText("https://youtu.be/" + v.video_id).then(() => say("Copied"))], ["Open on YouTube", () => window.open("https://youtu.be/" + v.video_id)]]),
    ]);
  }
  const chapter = () => (box = { do: "chapter", t: stamp() }), scene = () => editScene(v.state.scene ?? v.scenes.main), captions = () => tell("overlay", { name: "captions", on: !overlay(v, "captions") });
  onMount(() => can("live", {
    "live-chapter": chapter, "live-mark": () => (box = { do: "mark", t: stamp() }), "live-note": () => (box = { do: "note", t: stamp() }),
    "live-break": () => tell("brb", by), "live-hide": () => tell("privacy", by), "live-description": () => (box = "description"), "live-delay": () => (box = "delay"), "live-scene": scene, "live-captions": captions,
  }));
  function keys(e) {
    if (!on || box || e.repeat || e.target.closest("input, textarea, [contenteditable], dialog, [popover]")) return;
    if (onKey(e, ["live"])) e.preventDefault();
  }
</script>

<svelte:window onkeydown={keys} />
<div class="page">
  <Banner />
  <div class="cols" class:staged={stage}>
    <Chat />
    {#if stage}<Stand {stage} away={() => (weak = false)} />
    {:else}<Waiting /><Chapters name={chapter} />{/if}
    <aside>
      <Monitor {on} word={pretend ? "Rehearsal" : "Live"} />
      <Scenes /><Sound />
      <section class="desc"><div><h2>Description</h2><button onclick={() => (pretend ? (box = "description") : tell("sync"))}>{pretend ? "Read it" : "Send again"}</button></div>
        <button class="gauge" title="Read or change it" aria-label="The description" onclick={() => (box = "description")}><i style:width="{Math.min(100, (v.description?.length ?? 0) / 50)}%" class:red={v.render_error}></i></button>
        <p><span>{(v.description?.length ?? 0).toLocaleString("en-IN")} of 5,000</span><span class:red={v.render_error}>{v.render_error ? "It has a mistake" : pretend ? "Not sent anywhere" : pushed ? `On YouTube, ${since(pushed) < 60 ? "just now" : Math.round(since(pushed) / 60) + " min ago"}` : "Not sent yet"}</span></p></section>
      <OnScreen h="On screen" />
    </aside>
  </div>
  <nav aria-label="What to do now">
    <button onclick={() => act("live-chapter", null, ["live"])}><Icon name="flag" size={17} />New chapter<kbd>{keyOf("live-chapter")}</kbd></button>
    <button onclick={() => act("live-mark", null, ["live"])}><Icon name="star" size={17} />Mark<kbd>{keyOf("live-mark")}</kbd></button>
    <button onclick={() => act("live-note", null, ["live"])}><Icon name="note" size={17} />Note<kbd>{keyOf("live-note")}</kbd></button><hr>
    <button aria-pressed={v.state.brb} onclick={() => act("live-break", null, ["live"])}><Icon name="cup" size={17} />{v.state.brb ? "Come back" : "Take a break"}<kbd>{keyOf("live-break")}</kbd></button>
    <button aria-pressed={v.state.privacy} onclick={() => act("live-hide", null, ["live"])}><Icon name={v.state.privacy ? "eye" : "lock"} size={17} />{v.state.privacy ? "Show my screen" : "Hide my screen"}<kbd>{keyOf("live-hide")}</kbd></button><hr>
    {#if m}<button class:off={m.muted} title={m.name} onclick={() => tell("mute", { input: m.name, on: !m.muted })}><Icon name={m.muted ? "mute" : "mic"} size={17} />{m.muted ? "Mic off" : "Mic on"}</button>{/if}
    <button class="tool" title="More to do" aria-label="More to do" onclick={more}><Icon name="more" size={18} /></button>
    <button class="btn {pretend ? 'next' : 'stop'} bare" onclick={() => (box = "end")}>{pretend ? "End rehearsal" : "End stream"}</button>
  </nav>
</div>

{#if box?.do}<Naming what={box.do} t={box.t} close={() => (box = null)} />
{:else if box === "name"}<Naming what="name" close={() => (box = null)} />
{:else if box === "end"}<EndBox close={() => (box = null)} />
{:else if box === "delay"}<Delay close={() => (box = null)} />
{:else if box === "description"}<Description close={() => (box = null)} />{/if}

<style>
  .page { height: 100%; display: flex; flex-direction: column; padding: 12px 16px 14px; gap: 14px; max-width: 2000px; margin: 0 auto; }
  .cols { flex: 1; min-height: 0; display: grid; grid-template-columns: minmax(230px, 1.02fr) minmax(280px, 1.14fr) minmax(210px, .86fr) minmax(290px, 1fr); gap: 16px; }
  .staged > :global(:nth-child(2)) { grid-column: 2 / 4; }
  aside { display: flex; flex-direction: column; gap: 14px; overflow: auto; scrollbar-gutter: stable; margin-right: -12px; padding-bottom: 6px; min-width: 0; }
  .desc > div { display: flex; justify-content: space-between; align-items: center; } h2 { font-size: 19px; } .desc > div button { font-size: 13.5px; font-weight: 500; height: 30px; padding: 0 8px; border-radius: 9px; color: var(--dim); } .desc > div button:hover { background: var(--raised); color: var(--text); }
  .gauge { display: block; width: 100%; height: 14px; min-height: 0; position: relative; } .gauge::before, .gauge i { content: ""; position: absolute; left: 0; top: 5px; height: 4px; border-radius: 2px; width: 100%; background: var(--raised); } .gauge i { background: var(--moss); } .gauge i.red { background: var(--red); }
  .desc p { display: flex; justify-content: space-between; font-size: 13.5px; color: var(--dim); } p .red { color: var(--red); }
  nav { align-self: center; display: flex; align-items: center; gap: 2px; background: var(--raised); border-radius: 20px; padding: 7px 8px 7px 12px; flex: none; }
  nav > button:not(.btn, .tool) { display: flex; align-items: center; gap: 9px; height: 40px; padding: 0 11px; border-radius: 12px; font-weight: 600; font-size: 14.5px; white-space: nowrap; } nav > button:not(.btn):hover { background: var(--hover); }
  nav [aria-pressed="true"] { color: var(--marigold-text); } nav .off { color: var(--red); }
  kbd { font: 500 12.5px var(--ui); color: var(--faint); margin-left: 1px; } nav hr { width: 1px; height: 22px; border: 0; background: var(--line); margin: 0 7px; } nav .btn { height: 42px; margin-left: 4px; }
  @media (max-width: 1180px) { kbd { display: none; } nav > button:not(.btn, .tool) { padding: 0 8px; } }
</style>
