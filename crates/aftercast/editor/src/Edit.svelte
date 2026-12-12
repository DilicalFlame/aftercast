<script>
  // The edit: the whole recording on top, the transcript beside the panel, and under them
  // the transport and the waveform.
  import { onMount, untrack } from "svelte";
  import { app, ui, dock, setDock, audio, wantPicture, frame, clock, ax, overlap, pickOn, pickDo, toggle, setMode, mark, view, zoom, askAbout, videoFrom, loadVideos } from "./core.svelte.js";
  import { wire } from "./wave.js";
  import { paintUp, lim } from "./layers.js";
  import { menu } from "./pop.js";
  import { hearItems } from "./menus.js";
  import Script from "./Script.svelte";
  import Dock from "./Dock.svelte";
  import Timeline from "./Timeline.svelte";
  import { addTitle } from "./seq.svelte.js";
  import Stage from "./Stage.svelte";
  import ClipPanel from "./ClipPanel.svelte";
  import ClipBar from "./ClipBar.svelte";

  let P = $derived(app.P);
  let detail = $state(), overview;
  // There is one timeline: Video borrows it for the full video.
  let tlhome = $state(), tlnode = $state();
  $effect(() => { const to = ui.canvas && ui.tlSlot ? ui.tlSlot : tlhome; if (to && tlnode && tlnode.parentNode !== to) to.appendChild(tlnode); });
  onMount(() => {
    wire(detail, overview);
    let id; const loop = () => { id = requestAnimationFrame(loop); frame(); follow(); frameUp(); }; loop();
    return () => cancelAnimationFrame(id);
  });
  // The picture follows the sound: one playhead for both.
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
  // A video framed upright is open: the picture is its frame, as in Videos.
  const W = 540, H = 960;
  let upcv = $state();
  let open = $derived(P?.scope && app.V?.picture ? app.V.items.find(x => x.item.id === P.scope.id) : null);
  let up = $derived(open && !open.item.vertical?.off ? open.item.vertical : null);
  $effect(() => { P?.removed; if (P?.scope) untrack(loadVideos); }); // a cut here moves the video's stretches
  function frameUp() {
    if (!upcv || !up || !mon?.videoWidth) return;
    const pic = scrub && smon?.readyState >= 2 ? smon : mon, t = audio.currentTime;
    const i = open.cuts.findIndex(c => t < c.end), c = open.cuts[i < 0 ? open.cuts.length - 1 : i], own = open.item.ranges[i < 0 ? open.cuts.length - 1 : i]?.layers;
    const mine = (up.layers ?? []).filter(l => !l.picked || !!open.item.ranges[i < 0 ? open.cuts.length - 1 : i]?.with?.includes(l.id)); // the video's layers that show in this stretch
    const layers = up.plain ? null : own?.length ? own : mine.length ? mine : null;
    paintUp(upcv.getContext("2d"), pic, W, H, up, layers, c ? lim((t - c.start) / (c.end - c.start), 0, 1) : 0, c ? (c.end - c.start) / c.speed : 0, up.x ?? 0.5);
  }
  // The columns: the rail, the drawer when open, the lines, the monitor with the inspector.
  let cols = $derived(["64px", dock.open && "var(--drawer)", "minmax(320px, 1fr)", ui.monitor && (ui.monitor === "large" ? "min(58vw, 1300px)" : dock.mon + "px")].filter(Boolean).join(" "));
  let moncol = $state();
  function widen(e) {
    e.currentTarget.setPointerCapture(e.pointerId);
    const move = ev => { const r = moncol.getBoundingClientRect(); dock.mon = Math.round(Math.max(320, Math.min(innerWidth * 0.65, r.right - ev.clientX))); if (ui.monitor === "large") ui.monitor = "small"; };
    const el = e.currentTarget, done = () => { el.removeEventListener("pointermove", move); setDock({}); };
    el.addEventListener("pointermove", move); el.addEventListener("pointerup", done, { once: true });
  }
  let picked = $derived(pickOn());
  let read = $derived.by(() => { if (!picked) return ""; const [a, b] = ui.pick; return clock(ax(a), 2) + " → " + clock(ax(b), 2) + "   " + (ui.original ? b - a : ax(b) - ax(a)).toFixed(2) + " s"; });
</script>

<section id="edit" hidden={ui.view !== "edit"}>
  <canvas id="overview" aria-label="Whole recording" bind:this={overview}></canvas>
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div class="main" style:grid-template-columns={cols} style:--drawer="{dock.width}px">
    <Dock />
    <Script />
    {#if ui.monitor}
    <div class="moncol" bind:this={moncol}>
      <div class="mresize" title="Drag to resize the monitor" onpointerdown={widen}></div>
      {#if ui.monitor && (ui.pic === "none" || (ui.pic && !P.picture))}
        <div class="monitor voice"><Stage /></div>
      {:else if ui.monitor && ui.pic}
        <div class="monitor" class:up={!!up && ui.pic === "ok"}>
          {#if up && ui.pic === "ok"}<canvas bind:this={upcv} width={W} height={H} title="The video as it will be" onclick={toggle}></canvas>{/if}
          {#if ui.pic === "ok"}<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
          <video disablepictureinpicture disableremoteplayback controlslist="nodownload noremoteplayback noplaybackrate" bind:this={mon} muted preload="auto" src="/media/video?v={encodeURIComponent(P.name)}" title="Click to play or pause, double click for {ui.monitor === 'large' ? 'small' : 'large'}" onclick={toggle} ondblclick={() => (ui.monitor = ui.monitor === "large" ? "small" : "large")}></video>
          {#if ui.scrub}<video class="scrubpic" bind:this={smon} src="/media/scrub?v={encodeURIComponent(P.name)}" muted preload="auto" disablepictureinpicture disableremoteplayback hidden={!scrub}></video>{/if}
          <button class="play" aria-label={ui.playing ? "Pause" : "Play"} onclick={toggle}><svg width="12" height="12" viewBox="0 0 18 18"><path d={ui.playing ? "M3 2h4v14H3zM11 2h4v14h-4z" : "M4 2l12 7-12 7z"} /></svg></button>
          {#if !up}<Stage base />{/if}
          {:else}<small>Getting the picture ready{app.job?.kind === "picture" && app.job.fraction ? " " + Math.round(app.job.fraction * 100) + "%" : ""}</small>{/if}
        </div>
      {/if}
      <div class="insp"><ClipPanel /></div>
    </div>
    {/if}
  </div>
  <footer>
    <div class="transport">
      <button class="play" id="play" aria-label={ui.playing ? "Pause" : "Play"} onclick={toggle}><svg width="14" height="14" viewBox="0 0 18 18"><path d={ui.playing ? "M3 2h4v14H3zM11 2h4v14h-4z" : "M4 2l12 7-12 7z"} /></svg></button>
      <div class="clock"><b id="now">0:00.0</b><small id="src"></small></div>
      {#if picked}
        <div class="tools" id="seltools">
          <span class="mono">{read}</span>
          <button title="Play the selection (Space)" onclick={() => pickDo("play")}>Play</button>
          <button aria-pressed={ui.loop} title="Play it again and again (L)" onclick={() => pickDo("loop")}>Loop</button>
          <button title="Hear the join with the selection gone (V)" onclick={() => pickDo("preview")}>Preview</button>
          <button class="go" data-sel="cut" title="Cut the selection (Delete)" onclick={() => pickDo("cut")}>Cut</button>
          {#if !P.scope}<button title="Silence it and keep its time (Q)" onclick={() => pickDo("mute")}>Silence</button>{/if}
          {#if overlap(ui.pick[0], ui.pick[1], P.removed) >= 0.05}<button title="Put what was cut here back in" onclick={() => pickDo("restore")}>Restore</button>{/if}
          <button title="Transcribe this stretch again, with any model" onclick={e => menu(e, hearItems(ui.pick))}>Hear again</button>
          <button title="Ask Claude about this stretch" onclick={() => askAbout(...ui.pick)}>Ask Claude</button>
          <button title="A short or a clip of this stretch, in Video" onclick={() => videoFrom(...ui.pick)}>Make a video</button>
          {#if ui.video}<button title="One more stretch of the video open in Video" onclick={() => videoFrom(...ui.pick, true)}>Add to the video</button>{/if}
          <button title="Fill the view with the selection (E)" onclick={() => pickDo("zoom")}>Zoom</button>
          <button title="Clear the selection (Esc)" aria-label="Clear the selection" onclick={() => pickDo("clear")}>×</button>
        </div>
      {/if}
      {#if !picked}<ClipBar />{/if}
      <span class="grow"></span>
      {#if P?.scope}<div class="tools"><button class="scope" title="Audio is this video's: only its stretches, and a cut here is a cut in it. Click for the full video." onclick={() => (ui.video = "full")}><b>{P.scope.title}</b> ×</button></div>{/if}
      {#if ui.pic}<div class="tools"><button aria-pressed={!!ui.monitor} title="The monitor beside the lines: small, large, hidden" onclick={() => (ui.monitor = { small: "large", large: "", "": "small" }[ui.monitor])}>Monitor{ui.monitor === "large" ? " large" : ""}</button></div>{/if}
      <div class="tools"><button title="Mark this spot to come back to (M)" onclick={() => mark()}>Mark</button><button title="A title over the picture at the playhead" onclick={() => addTitle()}>Title</button></div>
      <div class="tools" aria-label="Zoom">
        <button title="Zoom out (-, or Ctrl and the wheel)" aria-label="Zoom out" onclick={() => zoom(2)}>-</button>
        <button title="Show all of it (0)" onclick={() => view(0, Infinity)}>Fit</button>
        <button title="Zoom in (+, or Ctrl and the wheel)" aria-label="Zoom in" onclick={() => zoom(0.5)}>+</button>
      </div>
      <div class="seg" aria-label="What plays">
        <button aria-pressed={!ui.original} onclick={() => setMode(false)}>Edit</button>
        <button aria-pressed={ui.original} onclick={() => setMode(true)}>Original</button>
      </div>
      <select aria-label="Speed" bind:value={ui.rate}>{#each [1, 1.25, 1.5, 2] as r}<option value={r}>{r}x</option>{/each}</select>
    </div>
    <div bind:this={tlhome}><div bind:this={tlnode}><Timeline bind:detail /></div></div>
  </footer>
</section>
