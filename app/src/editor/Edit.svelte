<script>
  // The whole video: the panels at the left, the picture with its player, what is in hand at
  // the right, and the timeline under them all.
  import { onMount, untrack } from "svelte";
  import { app, ui, dock, audio, wantPicture, frame, clock, setMode, loadVideos, keepVideo, stepBack, panelShown } from "./core.svelte.js";
  import { wire } from "./wave.js";
  import { tlx, preview, soundOnly, setMode as show } from "./seq.svelte.js";
  import { menu } from "./pop.js";
  import Icon from "../ui/Icon.svelte";
  import Dock from "./Dock.svelte";
  import Timeline from "./Timeline.svelte";
  import Cover from "./Cover.svelte";
  import Canvas from "./Canvas.svelte";
  import Stage from "./Stage.svelte";
  import Burn from "./Burn.svelte";
  import ClipPanel from "./ClipPanel.svelte";
  import Compare from "./Compare.svelte";
  import CheckSide from "./CheckSide.svelte";
  import Swap from "./Swap.svelte";
  import Transport from "./Transport.svelte";

  let P = $derived(app.P), Q = $derived(app.Q);
  let sound = $derived(soundOnly()), wide = $derived(!dock.open ? "folded" : dock.at === "words" ? "words" : dock.at === "pictures" ? "pictures" : "beside");
  let detail = $state(), overview;
  onMount(() => {
    wire(detail, overview);
    let id; const loop = () => { id = requestAnimationFrame(loop); frame(); follow(); }; loop();
    return () => cancelAnimationFrame(id);
  });

  // The recording's picture follows the sound: one playhead for both.
  let mon = $state(), smon = $state(), scrub = $state(false); // the picture, its small copy, and whether that shows
  $effect(() => { if (ui.view === "edit" && !app.job?.running) wantPicture(); });
  function follow() {
    if (!mon || ui.view !== "edit" || mon.readyState < 1) { if (mon && !mon.paused) mon.pause(); return; }
    const t = audio.currentTime, off = Math.abs(mon.currentTime - t);
    // While the picture is still finding a place, its small copy shows it: that one is there at once.
    const lag = !!smon && smon.readyState >= 1 && audio.paused && (mon.seeking || off > 0.1);
    if (lag && !smon.seeking && Math.abs(smon.currentTime - t) > 0.04) smon.currentTime = t;
    if (scrub !== lag) scrub = lag;
    if (audio.paused) { if (!mon.paused) mon.pause(); if (off > 0.03 && !mon.seeking) mon.currentTime = t; return; }
    if (mon.paused) mon.play().catch(() => {});
    if (Math.abs(mon.playbackRate - audio.playbackRate) > 0.01) mon.playbackRate = audio.playbackRate;
    if (off > 0.25 && !mon.seeking) mon.currentTime = t;
  }
  let checking = $derived(ui.compare && panelShown("review") && !!P.items[ui.review]);
  let full = $derived(app.V?.items.find(x => x.item.kind === "full"));
  $effect(() => { P?.removed; untrack(() => { if (P?.ready && ui.view === "edit") loadVideos(); }); }); // a cut here moves what the videos show

  /* ---- what the picture shows ---- */
  let made = $derived(tlx.mode === "rendered");
  function looks(e) {
    menu(e, [
      ["As edited", () => { setMode(false); show("live"); }, null, !ui.original && !made],
      ["As recorded", () => { show("live"); setMode(true); }, "O", ui.original],
      !P.picture && Q?.seq.clips.length && ["As it will be made", () => { setMode(false); show("rendered"); if (Q.preview.stale || !Q.preview.at) preview(); }, null, made && !ui.original],
    ], { under: e.currentTarget });
  }
  let busy = $derived(ui.pic === "making" ? "Getting the picture ready" + (app.job?.kind === "picture" && app.job.fraction ? ` ${Math.round(app.job.fraction * 100)}%` : "") : "");
</script>

<section id="edit" hidden={ui.view !== "edit"}>
  <div class="top {sound ? "sound " + wide : ""}" class:folded={!dock.open} style:--left="{dock.open ? dock.width + 72 : 72}px" style:--side="{dock.width}px">
    <Dock />
    <div class="mid">
      <div class="pic">
        {#if sound}<Cover />{:else}<Canvas size={Q?.seq.size ?? [1920, 1080]}>
          {#if ui.pic === "ok" && P.picture}
            <video class="under" bind:this={mon} muted preload="auto" src="media/video?v={encodeURIComponent(P.name)}" disablepictureinpicture disableremoteplayback></video>
            {#if ui.scrub}<video class="under" bind:this={smon} src="media/scrub?v={encodeURIComponent(P.name)}" muted preload="auto" disablepictureinpicture hidden={!scrub}></video>{/if}
          {/if}
          <Stage />
          {#if full && !ui.original}<Burn video={full} save={change => keepVideo({ ...full.item, ...change })} />{/if}
        </Canvas>{/if}
        {#if checking}<Compare />{/if}
        {#if busy}<p class="wait">{busy}</p>{/if}
        {#if !sound}<button class="pill" onclick={looks}>{ui.original ? "As recorded" : made ? "As it will be made" : "As edited"}<Icon name="down" size={16} /></button>{/if}
      </div>
      <div class="bar">
        <p class="clock"><b id="now">0:00</b> <span>of {clock(ui.original ? P.duration : P.length, 0)}{#if !ui.original && P.duration - P.length > 1}, was {clock(P.duration, 0)}{/if}</span></p>
        <Transport />
        <div class="end">
          <button class="tool" title="Undo (Ctrl Z)" aria-label="Undo" onclick={() => stepBack(false)}><Icon name="undo" /></button>
          <button class="tool" title="Redo (Ctrl Shift Z)" aria-label="Redo" onclick={() => stepBack(true)}><Icon name="redo" /></button>
          <button class="btn next bare" id="export" onclick={() => (ui.exporting = "full")}>Export</button>
        </div>
      </div>
      <canvas id="overview" aria-label="The whole recording" title="The whole recording. Click to go there." bind:this={overview}></canvas>
    </div>
    {#if checking}<CheckSide />{:else}<ClipPanel />{/if}
    {#if ui.swap}{#key ui.swap}<Swap />{/key}{/if}
  </div>
  <div><Timeline bind:detail /></div>
</section>

<style>
  section { height: 100vh; display: grid; grid-template-rows: minmax(0, 1fr) auto; }
  .top { position: relative; min-height: 0; padding: 12px 8px 14px; display: grid; grid-template-columns: var(--left) minmax(0, 1fr) 300px; gap: 16px 14px; }
  .mid { min-width: 0; min-height: 0; display: grid; grid-template-rows: minmax(0, 1fr) auto 42px; }
  .folded .mid { padding-top: 48px; }
  .pic { position: relative; min-height: 0; }
  .pill { position: absolute; right: 12px; top: 12px; height: 34px; padding: 0 10px 0 13px; border-radius: 17px; background: #101011; color: #f6f5f2; font-weight: 500; font-size: 14px; display: flex; align-items: center; gap: 6px; }
  .pill:hover { background: #262629; }
  .wait { position: absolute; left: 12px; top: 12px; height: 34px; padding: 0 14px; border-radius: 17px; background: #101011; color: #f6f5f2; line-height: 34px; font-size: 14px; font-weight: 500; }
  .bar { display: grid; grid-template-columns: 1fr auto 1fr; align-items: center; height: 62px; gap: 12px; }
  .clock { white-space: nowrap; overflow: hidden; padding-left: 2px; } .clock b { font: 800 30px var(--head); margin-right: 5px; font-variant-numeric: tabular-nums; } .clock span { color: var(--dim); }
  .end { display: flex; justify-content: flex-end; align-items: center; gap: 2px; } .end .btn { height: 42px; margin-left: 6px; }
  #overview { width: 100%; height: 42px; border-radius: 13px; background: var(--panel); cursor: pointer; touch-action: none; }
  /* Sound alone: the words wide with the cover beside them, or another panel and a wide cover. */
  .sound { gap: 0 14px; grid-template: "nav side pic insp" minmax(0, 1fr) "nav bar bar insp" 62px "nav over over insp" 42px / 68px minmax(0, 1fr) 340px 300px; }
  .beside { grid-template: "nav side pic insp" minmax(0, 1fr) "nav side bar insp" 62px "nav side over insp" 42px / 68px var(--side) minmax(0, 1fr) 300px; }
  .sound.folded { grid-template: "nav pic insp" minmax(0, 1fr) "nav bar insp" 62px "nav over insp" 42px / 68px minmax(0, 1fr) 300px; }
  .pictures { grid-template: "nav side side" minmax(0, 1fr) "nav bar insp" 62px "nav over insp" 42px / 68px minmax(0, 1fr) 300px; }
  .sound .mid { display: contents; } .sound .pic { grid-area: pic; } .sound .bar { grid-area: bar; } .sound #overview { grid-area: over; }
  .sound.folded .pic { padding-top: 48px; } .pictures .pic, .pictures > :global(aside) { display: none; } .sound > :global(aside) { grid-area: insp; }
</style>
