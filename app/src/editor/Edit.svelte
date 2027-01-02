<script>
  // The whole video: the panels at the left, the picture with its player, what is in hand at
  // the right, and the timeline under them all.
  import { hint, keyOf } from "../ui/actions.svelte.js";
  import { onMount, untrack } from "svelte";
  import { app, ui, dock, audio, wantPicture, frame, clock, setMode, loadVideos, keepVideo, stepBack, panelShown, filmOf } from "./core.svelte.js";
  import { wire } from "./wave.js";
  import { everyFrame } from "./frames.js";
  import { tlx, preview, soundOnly, setMode as show } from "./seq.svelte.js";
  import { menu } from "./pop.js";
  import Icon from "../ui/Icon.svelte";
  import { sized } from "../ui/sized.svelte.js";
  import { innerWidth } from "svelte/reactivity/window";
  import Edge from "../ui/Edge.svelte";
  import Full from "../ui/Full.svelte";
  import Dock from "./Dock.svelte";
  import Timeline from "./Timeline.svelte";
  import Cover from "./Cover.svelte";
  import Canvas from "./Canvas.svelte";
  import Stage from "./Stage.svelte";
  import Burn from "./Burn.svelte";
  import Framed from "./Framed.svelte";
  import Films from "./Films.svelte";
  import { colours } from "./layers.js";
  import ClipPanel from "./ClipPanel.svelte";
  import Compare from "./Compare.svelte";
  import CheckSide from "./CheckSide.svelte";
  import Swap from "./Swap.svelte";
  import Frames from "./Frames.svelte";
  import TrimView from "./TrimView.svelte";
  import Viewer from "./Viewer.svelte";
  import Fit from "./files/Fit.svelte";
  import ReadAs from "./files/ReadAs.svelte";
  import Cuts from "./files/Cuts.svelte";
  import Missing from "./files/Missing.svelte";
  import { loadFiles, lostOnes } from "./files.svelte.js";
  import Clock from "./Clock.svelte";
  import Find from "./captions/Find.svelte";
  import { loadCaptions } from "./captions.svelte.js";
  import { redrawOld } from "./elements.svelte.js";
  import Pace from "./clip/Pace.svelte";
  import Some from "./clip/Some.svelte";
  import Transport from "./Transport.svelte";

  let P = $derived(app.P), Q = $derived(app.Q);
  let sound = $derived(soundOnly()), wide = $derived(!dock.open ? "folded" : dock.at === "words" ? "words" : dock.at === "pictures" ? "pictures" : "beside");
  let detail = $state(), overview;
  // The panels' widths. The player keeps 420 of what there is: the left one gives way first.
  let W = $derived(innerWidth.current ?? 1440);
  const insp = sized("inspector", () => (W > 1240 ? 300 : 250), 240, () => Math.min(520, W - 784));
  const side = sized("panel", 434, 248, () => W - 536 - insp.now);
  const cover = sized("cover", 340, 220, () => W - 430 - insp.now);
  // The video that is open; upright: of a filmed recording, its picture is framed for a phone.
  let full = $derived(filmOf(ui.film)), up = $derived(!ui.original && full?.item.vertical && !full.item.vertical.off ? full.item.vertical : null);
  let upright = $derived(!!up && !!P.picture), size = $derived(upright ? [1080, 1920] : Q?.seq.size ?? [1920, 1080]), shape = $derived(size[0] / size[1]);
  let tint = $derived(ui.original ? "" : colours(full?.item.grade)), look = $derived((upright ? "" : closer) + (tint && !upright ? `;filter:${tint}` : "") + (upright ? "opacity:0" : ""));
  const drawn = () => (scrub && smon?.readyState >= 2 ? smon : mon);
  let part = $derived(((9 / 16) * size[1]) / size[0]), left = $derived((1 - part) * (up?.x ?? 0.5)); // of a made picture, what the upright one keeps
  onMount(() => {
    wire(detail, overview);
    loadFiles().then(() => { if (lostOnes().length) ui.missing = true; });
    return everyFrame(() => { frame(); follow(); near(); });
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
    if (audio.paused) { if (!mon.paused) mon.pause(); if (off > 0.004 && !mon.seeking) mon.currentTime = t; return; }
    if (mon.paused) mon.play().catch(() => {});
    if (Math.abs(mon.playbackRate - audio.playbackRate) > 0.01) mon.playbackRate = audio.playbackRate;
    if (off > 0.25 && !mon.seeking) mon.currentTime = t;
  }
  // Closer at every other cut, as `punched` of ac-render makes it: how many cuts are before now.
  let closer = $state("");
  function near() {
    const p = Q?.seq.punch, plan = P?.plan; let n = 0; if (!p || ui.original || !plan) { closer = ""; return; }
    for (let i = 1; i < plan.length && plan[i].start <= audio.currentTime + 0.001; i++) if (Math.abs(plan[i].start - plan[i - 1].end) > 0.02) n++;
    const want = `transform:scale(${p.sizes[n % 2]});transform-origin:${p.about[0] * 100}% ${p.about[1] * 100}%`; if (want !== closer) closer = want;
  }
  // How quick the captions are to read, and titles whose words were changed elsewhere.
  $effect(() => { if (!P?.ready || !Q || tlx.held) return; P.chunks; const wait = setTimeout(() => { loadCaptions(); redrawOld(); }, 120); return () => clearTimeout(wait); });
  let checking = $derived(ui.compare && panelShown("review") && !!P.items[ui.review]);
  $effect(() => { P?.removed; untrack(() => { if (P?.ready && ui.view === "edit") loadVideos(); }); }); // a cut here moves what the videos show

  /* ---- what the picture shows ---- */
  let made = $derived(tlx.mode === "rendered");
  function looks(e) {
    menu(e, [
      ["As edited", () => { setMode(false); show("live"); }, null, !ui.original && !made],
      ["As recorded", () => { show("live"); setMode(true); }, keyOf("original"), ui.original],
      !P.picture && Q?.seq.clips.length && ["As it will be made", () => { setMode(false); show("rendered"); if (Q.preview.stale || !Q.preview.at) preview(); }, null, made && !ui.original],
    ], { under: e.currentTarget });
  }
  let busy = $derived(ui.pic === "making" ? "Getting the picture ready" + (app.job?.kind === "picture" && app.job.fraction ? ` ${Math.round(app.job.fraction * 100)}%` : "") : "");
</script>

<section id="edit" hidden={ui.view !== "edit"}>
  <div class="top {sound ? "sound " + wide : ""}" class:folded={!dock.open} style:--side="{side.now}px" style:--insp="{insp.now}px" style:--cover="{cover.now}px">
    <Dock reset={side.reset} />
    <div class="mid">
      <div class="pic" class:tall={shape < 1} style:--shape={shape}>
        {#if sound}<Cover />{:else}<Canvas {size}>
          {#if ui.pic === "ok" && P.picture}
            <video class="under" bind:this={mon} muted preload="auto" src="media/video?v={encodeURIComponent(P.name)}" disablepictureinpicture disableremoteplayback style={look}></video>
            {#if ui.scrub}<video class="under" bind:this={smon} src="media/scrub?v={encodeURIComponent(P.name)}" muted preload="auto" disablepictureinpicture hidden={!scrub} style={look}></video>{/if}
            {#if upright}<Framed video={full} from={drawn} style={closer + (tint ? ";filter:" + tint : "")} />{/if}
          {/if}
          <Stage />
          {#if up && !upright && !up.fit && !up.layers?.length}<i class="shade" style:width="{left * 100}%"></i><i class="shade" style:width="{(1 - left - part) * 100}%" style:right="0"></i>{/if}
          {#if full && !ui.original}<Burn video={full} {upright} save={change => keepVideo({ ...full.item, ...change })} />{/if}
        </Canvas>{/if}
        {#if checking}<Compare />{:else if ui.cut}{#key ui.cut}<TrimView />{/key}{:else if ui.viewer}{#key ui.viewer.f}<Viewer />{/key}{/if}
        {#if ["slip", "slide"].includes(tlx.held?.how)}<Frames held={tlx.held} />{/if}
        {#if busy}<p class="wait">{busy}</p>{/if}
        {#if !sound}<div class="over"><button onclick={looks}>{ui.original ? "As recorded" : made ? "As it will be made" : "As edited"}<Icon name="down" size={16} /></button><Full class="fill" size={20} /></div>{/if}
      </div>
      <div class="bar">
        <Clock />
        <Transport />
        <div class="end">
          <button class="tool" title="Undo{hint("undo")}" aria-label="Undo" onclick={() => stepBack(false)}><Icon name="undo" /></button>
          <button class="tool" title="Redo{hint("redo")}" aria-label="Redo" onclick={() => stepBack(true)}><Icon name="redo" /></button>
        </div>
      </div>
      <div class="strip"><Films /><canvas id="overview" aria-label="The whole recording" title="The whole recording. Click to go there." bind:this={overview}></canvas></div>
    </div>
    {#if checking}<CheckSide />{:else}<ClipPanel />{/if}
    {#if dock.open && wide !== "pictures" && !(sound && wide === "words")}<Edge size={side} label="The panel's width" style="left: {side.now + (sound ? 90 : 80)}px; top: 60px; bottom: 14px" />{/if}
    {#if sound && wide === "words"}<Edge size={cover} way={-1} label="The cover's width" style="right: {insp.now + cover.now + 22}px; top: 60px; bottom: 118px" />{/if}
    <Edge size={insp} way={-1} label="The right side's width" style="right: {insp.now + 8}px; top: {wide === "pictures" && sound ? "auto; height: 104px" : "12px"}; bottom: 14px" />
    {#if ui.swap}{#key ui.swap}<Swap />{/key}{/if}
  </div>
  <div class="below"><Timeline bind:detail /></div>
  {#if ui.finding}<Find />{/if}{#if ui.pace}<Pace />{/if}{#if ui.some}<Some />{/if}
  {#if ui.viewer && ui.fitting}<Fit />{/if}{#if ui.reading}<ReadAs />{/if}{#if ui.scenes}{#key ui.scenes}<Cuts />{/key}{/if}{#if ui.missing}<Missing />{/if}
</section>

<style>
  section { height: 100vh; display: grid; grid-template-rows: minmax(0, 1fr) auto; }
  .top { --left: calc(var(--side) + 72px); } .top.folded { --left: 72px; }
  .top { position: relative; min-height: 0; padding: 12px 8px 14px; display: grid; grid-template-columns: var(--left) minmax(0, 1fr) var(--insp); gap: 16px 14px; }
  .mid { min-width: 0; min-height: 0; display: grid; grid-template-rows: minmax(0, 1fr) auto 42px; }
  .folded .mid { padding-top: 48px; }
  .below { margin-left: 82px; }
  /* What lies in a corner of the picture keeps to the picture, however wide the room for it. */
  .pic { position: relative; min-height: 0; container-type: size; --corner: calc(50cqw - min(100cqw, 100cqh * var(--shape)) / 2 + 12px); --roof: calc(50cqh - min(100cqh, 100cqw / var(--shape)) / 2 + 12px); }
  .over { position: absolute; right: var(--corner); top: var(--roof); display: flex; gap: 6px; }
  .over :global(button) { height: 34px; padding: 0 10px 0 13px; border-radius: 17px; background: #101011; color: #f6f5f2; font-weight: 500; font-size: 14px; display: flex; align-items: center; gap: 6px; }
  .over :global(.fill) { width: 34px; padding: 0; justify-content: center; } .over :global(button:hover) { background: #262629; }
  .tall { --corner: 0px; --roof: 48px; } .tall .over { flex-direction: column; align-items: flex-end; } /* beside a narrow picture, not on it */
  .wait { position: absolute; left: var(--corner); top: var(--roof); height: 34px; padding: 0 14px; border-radius: 17px; background: #101011; color: #f6f5f2; line-height: 34px; font-size: 14px; font-weight: 500; }
  .bar { display: grid; grid-template-columns: 1fr auto 1fr; align-items: center; height: 62px; gap: 12px; container-type: inline-size; }
  @container (max-width: 612px) { .bar :global(.far) { display: none; } } @container (max-width: 430px) { .bar :global(.five) { display: none; } } @container (max-width: 360px) { .bar :global(.speed) { display: none; } }
  .end { display: flex; justify-content: flex-end; align-items: center; gap: 2px; }
  .strip { display: flex; gap: 8px; min-width: 0; } .shade { position: absolute; top: 0; bottom: 0; background: #000a; pointer-events: none; }
  #overview { flex: 1; min-width: 0; width: 0; height: 42px; border-radius: 13px; background: var(--panel); cursor: pointer; touch-action: none; }
  /* The whole screen is the player's: the picture, its buttons and the strip of it all. */
  :global(:root:fullscreen) .mid { position: fixed; inset: 0; z-index: 30; padding: 12px 16px 14px; background: var(--page); }
  /* Sound alone: the words wide with the cover beside them, or another panel and a wide cover. */
  .sound { gap: 0 14px; grid-template: "nav side pic insp" minmax(0, 1fr) "nav bar bar insp" 62px "nav over over insp" 42px / 68px minmax(0, 1fr) var(--cover) var(--insp); }
  .beside { grid-template: "nav side pic insp" minmax(0, 1fr) "nav side bar insp" 62px "nav side over insp" 42px / 68px var(--side) minmax(0, 1fr) var(--insp); }
  .sound.folded { grid-template: "nav pic insp" minmax(0, 1fr) "nav bar insp" 62px "nav over insp" 42px / 68px minmax(0, 1fr) var(--insp); }
  .pictures { grid-template: "nav side side" minmax(0, 1fr) "nav bar insp" 62px "nav over insp" 42px / 68px minmax(0, 1fr) var(--insp); }
  .sound .mid { display: contents; } .sound .pic { grid-area: pic; } .sound .bar { grid-area: bar; } .sound .strip { grid-area: over; }
  .sound.folded .pic { padding-top: 48px; } .pictures .pic, .pictures > :global(aside) { display: none; } .sound > :global(aside) { grid-area: insp; }
</style>
