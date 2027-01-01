<script>
  // Shorts, clips and topic videos cut from the whole one. Each is a title and stretches of
  // the recording in order; it plays here straight from the recording, as it will be
  // exported, and is exported on its own or with the rest. Its parts are in shorts/.
  import { onMount, untrack } from "svelte";
  import { innerWidth, innerHeight } from "svelte/reactivity/window";
  import { everyFrame } from "./frames.js";
  import { app, ui, clock, toast, sendAsk, askBusy, loadVideos, wantPicture, canAsk, typingIn, letGo, stepBack, show } from "./core.svelte.js";
  import { preview } from "./seq.svelte.js";
  import { loadFonts } from "./elements.svelte.js";
  import Icon from "../ui/Icon.svelte";
  import Full, { fillScreen } from "../ui/Full.svelte";
  import { sized } from "../ui/sized.svelte.js";
  import Edge from "../ui/Edge.svelte";
  import { Short } from "./shorts/short.svelte.js";
  import { Play } from "./shorts/play.svelte.js";
  import { Framing } from "./shorts/framing.svelte.js";
  import List from "./shorts/List.svelte";
  import Picture from "./shorts/Picture.svelte";
  import Dock from "./shorts/Dock.svelte";
  import Details from "./shorts/Details.svelte";

  // The widths of the sides and the height of what is under the player, dragged.
  let wide = $derived(innerWidth.current ?? 1440);
  const sideW = sized("shorts.side", 360, 300, () => Math.min(560, wide - 830));
  const listW = sized("shorts.list", () => (wide > 1240 ? 372 : 260), 220, () => Math.min(560, wide - 608 - sideW.now));
  const low = sized("shorts.low", 288, 180, () => (innerHeight.current ?? 778) - 290);

  const short = new Short(), play = new Play(short);
  const TABS = ["timeline", "stretches", "animate", "transcript"];
  let mid = $state(TABS.includes(localStorage.getItem("vdock")) ? localStorage.getItem("vdock") : "timeline"); // what the panel below shows
  const frame = new Framing(short, play, () => bottom === "animate");
  let bottom = $derived(mid === "animate" && !frame.moves ? "timeline" : mid);
  const dock = k => { mid = k; localStorage.setItem("vdock", k); if (k === "animate" && play.free) play.seekItem(play.pos); };
  let side = $state(); // the open part of the side
  let V = $derived(app.V), sel = $derived(short.sel), items = $derived(short.items);
  $effect(() => { if (!sel && items.length) ui.video = items[0].item.id; });
  $effect(() => { if (V?.ready && !items.length && ui.video !== "full") ui.video = "full"; });
  $effect(() => { ui.video; untrack(() => { short.join = null; play.restart(); }); }); // another video: from its start
  $effect(() => { if (!app.job?.running) wantPicture(); });
  // The made video looks unlike the timeline now: brought up to date, only the pieces that
  // changed. A change to sounds alone waits for an export (they are played beside it here).
  onMount(() => { loadVideos().then(() => { if (app.V?.redraw && !app.job?.running) { toast("Updating the small preview. Export makes it full size."); preview(); } }); });
  onMount(() => {
    const end = everyFrame(() => { play.frame(); return !!play.vid && !play.vid.paused; });
    return () => { end(); play.close(); };
  });
  onMount(() => { loadFonts().catch(() => {}); });

  const fresh = () => short.fresh(play.vid?.currentTime || 0);
  const find = () => { side = "chat"; sendAsk(app.Prompts.find(p => p.id === "first0")?.text ?? "Find the shorts, clips and topic videos in this recording. Frame every short with layers."); };
  function key(e) {
    if (typingIn(e) || e.ctrlKey || e.metaKey || e.altKey || !play.vid) return;
    const k = e.key.toLowerCase(), inIt = sel && !play.free;
    if (k === " " || k === "k") play.toggle();
    else if (k === "arrowleft" || k === "j") play.move(e.shiftKey ? -5 : -1);
    else if (k === "arrowright" || k === "l") play.move(e.shiftKey ? 5 : 1);
    else if (k === ",") play.byFrame(-1); else if (k === ".") play.byFrame(1);
    else if (k === "f") fillScreen();
    else if (k === "home" && sel) play.seekItem(0);
    else if (k === "[" && inIt) short.setRange(play.at, { start: +play.source.toFixed(2) });
    else if (k === "]" && inIt) short.setRange(play.at, { end: +play.source.toFixed(2) });
    else if (k === "s" && inIt) short.split(play.at, play.source);
    else return;
    e.preventDefault(); letGo(e);
  }
</script>

<svelte:document onkeydown={key} />

<section class:none={!sel} style:--left="{listW.now}px" style:--right="{sideW.now}px" style:--low="{low.now}px">
  <Edge size={listW} label="The list's width" style="left: {listW.now + 11}px; top: 12px; bottom: 12px" />
  {#if sel}<Edge size={sideW} way={-1} label="The right side's width" style="right: {sideW.now + 11}px; top: 12px; bottom: 12px" />
    <Edge size={low} way={-1} flat label="The height of what is under the player" style="left: {listW.now + 24}px; right: {sideW.now + 24}px; bottom: {low.now + 10}px" />{/if}
  <List {items} src={play.src} onfind={find} onfresh={fresh} />

  {#if sel}
  <div class="mid" class:lower={listW.now < 336}>
    <Picture {short} {play} {frame} animating={bottom === "animate"} />
    <div class="play">
      <div class="time"><b>{clock(play.free ? play.source : play.pos, 0)}</b><small>{play.free ? "in the recording" : "of " + clock(sel.length, 0)}</small></div>
      <div role="group" aria-label="Playback"><button class="tool five" title="Back five seconds (Shift and the left arrow)" aria-label="Back five seconds" onclick={() => play.step(-5)}><Icon name="b10" /></button><button class="tool" title="One frame back (the comma)" aria-label="One frame back" onclick={() => play.byFrame(-1)}><Icon name="stepb" /></button><button class="go" title="Play or pause (Space)" aria-label={play.playing ? "Pause" : "Play"} onclick={play.toggle}><Icon name={play.playing ? "pause" : "play"} size={22} /></button><button class="tool" title="One frame on (the full stop)" aria-label="One frame on" onclick={() => play.byFrame(1)}><Icon name="stepf" /></button><button class="tool five" title="On five seconds (Shift and the right arrow)" aria-label="On five seconds" onclick={() => play.step(5)}><Icon name="f10" /></button><button class="tool" class:lit={play.round} aria-pressed={play.round} title="Play it round and round" aria-label="Round and round" onclick={() => (play.round = !play.round)}><Icon name="loop" size={18} /></button></div>
      <div class="end"><Full /><button class="tool" title="Undo (Ctrl Z)" aria-label="Undo" onclick={() => stepBack().then(loadVideos)}><Icon name="undo" /></button><button class="tool" title="Redo (Ctrl Y)" aria-label="Redo" onclick={() => stepBack(true).then(loadVideos)}><Icon name="redo" /></button></div>
    </div>
    <Dock {short} {play} {frame} {bottom} ondock={dock} />
  </div>

  <Details {short} {play} {frame} bind:side />
  {:else}
    <div class="first"><Icon name="phone" size={56} />{#if V?.ready}<h1>Cut your first short</h1><p>{canAsk() ? "Claude looks through what you said for moments that stand on their own." : "Start one from anywhere in the recording."}</p>
      <div>{#if canAsk()}<button class="btn big next bare" disabled={askBusy()} onclick={find}>Find some</button>{/if}<button class="btn big raised" onclick={fresh}>Start one yourself</button></div>
      {:else if V?.why}<h1>Not prepared yet</h1><p>Shorts need the recording listened to first.</p><div><button class="btn big raised" onclick={() => show("prepare")}>Prepare it</button></div>
      {:else}<h1>Getting it ready</h1>{/if}</div>
  {/if}
</section>

<style>
  section { position: absolute; inset: 0; display: grid; grid: minmax(0, 1fr) / var(--left) minmax(0, 1fr) var(--right); gap: 12px; padding: 12px; } section.none { grid-template-columns: var(--left) minmax(0, 1fr); } h1 { font: 700 25px var(--head); }
  small { color: var(--dim); font-size: 14.5px; }
  .lit { color: var(--marigold-text) !important; }
  .mid { min-width: 0; min-height: 0; display: grid; grid: minmax(0, 1fr) 66px var(--low) / minmax(0, 1fr); }
  :global(:root:fullscreen) .mid { position: fixed; inset: 0; z-index: 30; padding: 12px; background: var(--page); grid-template-rows: minmax(0, 1fr) 66px; } :global(:root:fullscreen .dock) { display: none; }
  .lower { padding-top: 50px; } /* a narrow list: the tabs reach over the player */ @container (max-width: 470px) { .time small { display: none; } } @container (max-width: 420px) { .five, .play [aria-pressed] { display: none; } }
  .play { container-type: inline-size; display: grid; grid-template-columns: 1fr auto 1fr; align-items: center; padding: 0 2px; } .play > div { display: flex; align-items: center; gap: 4px; } .play .time { align-items: baseline; gap: 10px; }
  .time b { font: 800 28px var(--head); font-variant-numeric: tabular-nums; } .end { justify-content: flex-end; }
  .go { width: 44px; height: 44px; border-radius: 50%; background: var(--text); color: var(--page); display: grid; place-items: center; margin: 0 2px; } .go:hover { background: var(--dim); }
  .first { border-radius: 24px; background: var(--sky); color: var(--on-sky); display: grid; place-content: center; justify-items: center; gap: 10px; text-align: center; } .first h1 { font: 800 44px var(--head); margin-top: 10px; }
  .first p { font-size: 18px; max-width: 34ch; } .first div { display: flex; gap: 8px; margin-top: 16px; } .first .raised { background: var(--on-sky); color: var(--sky); }
</style>
