<script>
  // Exporting the video that is open: where it goes and which part of it, how far it is, and what
  // was made. A panel, so that the player keeps its place while the settings are looked at.
  import { onMount } from "svelte";
  import { api, app, audio, fail, openPanel, ui, start, stop, clock, show, loadVideos, filmOf } from "./core.svelte.js";
  import { soundOnly } from "./seq.svelte.js";
  import Choose from "../ui/Choose.svelte";
  import Switch from "../ui/Switch.svelte";
  import Icon from "../ui/Icon.svelte";
  import { everyFrame } from "./frames.js";
  import { askOf } from "./export/ask.js";
  import { also, have, look, places, preset, want } from "./export/want.svelte.js";
  import Places from "./export/Places.svelte";
  import Also from "./export/Also.svelte";
  import Guess from "./export/Guess.svelte";
  import Finer from "./export/Finer.svelte";
  import Others from "./export/Others.svelte";
  import Made from "./export/Made.svelte";
  import { lookFaults, serious } from "./check/faults.svelte.js";

  let P = $derived(app.P), job = $derived(app.job), picture = $derived(!soundOnly()), p = $derived(preset());
  let mine = $derived(ui.film === "full" ? null : filmOf(ui.film)), up = $derived(!!mine?.item.vertical && !mine.item.vertical.off); // a video of its own, not the whole
  let shorts = $derived(mine ? [] : app.V?.items.filter(x => x.item.kind !== "full" && !x.errors.length) ?? []), finer = $state(false), others = $state(false);
  let wrong = $derived(serious()), known = $state(false); // known: it is exported with what is wrong
  onMount(lookFaults);
  onMount(() => look(!picture ? "podcast" : up ? "short" : "youtube"));

  let now = $state(audio.currentTime); everyFrame(() => { if (want.part === "frame" && !running && audio.paused) now = audio.currentTime; });
  const PARTS = [["all", "All of it"], ["marks", "Between the marks"], ["clip", "This clip"], ["frame", "This frame"]];
  let at = $derived(places(now));
  let parts = $derived(PARTS.filter(([v]) => v === "all" || (v === "frame" ? picture : at[v]))), part = $derived(parts.some(x => x[0] === want.part) ? want.part : "all");
  let ask = $derived(askOf({ ...$state.snapshot(want), part }, p, at, $state.snapshot(have.about)));
  let long = $derived(ask.frame ? null : ask.from != null ? ask.to - ask.from : P.length), one = $derived(!!ask.frame);
  const SIZES = [[0, "As it is"], [2160, "4K"], [1440, "1440p"], [1080, "1080p"], [720, "720p"], [480, "480p"], [360, "360p"]];

  let running = $derived(!!job?.running && job.kind === "videos"), waits = $derived(running ? "" : job?.waits ?? "");
  let done = $derived(ui.exported && !running && !waits);
  let began = $state(0), first = 0, left = $state("");
  $effect(() => { // how long is left, from how fast it has gone
    const f = job?.fraction ?? 0; if (!running) { began = 0; left = ""; return; }
    if (!began) { began = Date.now(); first = f; return; }
    const s = (Date.now() - began) / 1000; if (s < 4 || f - first < 0.02) return;
    const more = ((1 - f) * s) / (f - first); left = more < 50 ? "Less than a minute left" : `About ${Math.round(more / 60) || 1} ${Math.round(more / 60) > 1 ? "minutes" : "minute"} left`;
  });
  function go() {
    if (wrong.length && !known) { known = true; return; }
    known = false;
    const body = { ids: [ui.film], ask, also: part === "all" ? also() : [], with: want.shorts ? shorts.map(x => x.item.id) : [] };
    ui.exported = ""; start("api/videos/export", body);
  }
  let size = $state.raw({}); // how large and how long, in words
</script>

<div class="phead"><h2>{running ? "Exporting" : done ? "It is ready" : "Export"}</h2><small>{done || long == null ? "" : clock(long, 0)}</small></div>
<div class="pbox">
  <div class="in">
    {#if running || waits}
      <b class="huge">{running ? Math.round((job.fraction || 0) * 100) : 0}%</b><div class="bar"><i style:width="{running ? (job.fraction || 0) * 100 : 0}%"></i></div>
      <p>{waits || left || "Starting"}{#if job.batch?.length > 1}. {job.batch.filter(e => e.state === "done").length} of {job.batch.length} done{/if}</p>
    {:else if done}
      <Made id={ui.film} again={() => (ui.exported = "")} shorts={picture && !mine ? () => { ui.exported = ""; show("videos"); loadVideos(); } : null} />
    {:else if have.presets.length}
      {#if !one}<Places {picture} />{/if}
      <div class="set"><span>What</span><Choose label="What" value={part} options={parts} pick={v => (want.part = v)} /></div>
      {#if p?.picture && !one && !up}<div class="set"><span>Size</span><Choose label="Size" value={want.size ?? p.size ?? 0} options={SIZES} pick={v => (want.size = v === (p.size ?? 0) ? null : v || null)} /></div>{/if}
      {#if p?.notes && !one}<label class="set"><span>Across it</span><input class="txt" placeholder="Nothing" maxlength="40" bind:value={want.mark}></label>{/if}
      {#if p && !p.picture && !one}<div class="set"><span>As</span><Choose label="As" value={want.tracks} options={[[false, "One file"], [true, "Each track, as WAV"]]} pick={v => (want.tracks = v)} /></div>{/if}
      {#if have.chapters && !one && !ask.tracks && ["m4a", "mp3", "mp4", "mov", "mkv", "webm"].includes(p?.file)}<Switch label="With chapters" on={want.chapters} set={v => (want.chapters = v)} />{/if}
      {#if shorts.length && part === "all"}<Switch label="With {shorts.length} {shorts.length > 1 ? "shorts" : "short"}" on={want.shorts} set={v => (want.shorts = v)} />{/if}
      {#if part === "all"}<Also />{/if}
      <div class="gap"></div>
      {#if !one}<Guess id={ui.film} {ask} tell={(line, by, old) => (size = { line, by, old })} />{:else}<p>A PNG of the frame under the playhead, as the export shows it</p>{/if}
      <button class="fold" aria-expanded={finer} onclick={() => (finer = !finer)}>Finer<span class={{ turned: finer }}><Icon name="down" size={16} /></span></button>
      {#if finer}<Finer {one} />{/if}
      {#if !mine}<button class="fold" aria-expanded={others} onclick={() => (others = !others)}>For other editors<span class={{ turned: others }}><Icon name="down" size={16} /></span></button>
      {#if others}<Others />{/if}{/if}
    {/if}
  </div>
</div>
<footer>
  {#if running || waits}<button class="btn raised big" onclick={stop}>Stop</button>
  {:else if done}<button class="btn next big" onclick={() => api("api/out", { what: ui.film, open: "folder" }).catch(fail)}><Icon name="folder" />Show the file</button>
  {:else}{#if size.line && !one}<p class={["size", { old: size.old }]} title={size.by}>{size.line}</p>{/if}{#if mine?.errors.length}<p>{mine.errors[0]}</p>{/if}{#if known && wrong.length}<p class="wrong" title={wrong.map(f => f.words).join("\n")}><Icon name="warn" size={17} /><span>{wrong[0].words}{wrong.length > 1 ? `, and ${wrong.length - 1} more` : ""}</span><button class="quiet strong" onclick={() => { known = false; openPanel("review"); }}>See {wrong.length > 1 ? "them" : "it"}</button></p>{/if}<button class="btn next big" title="Saved in the project's out folder" disabled={!p || !!mine?.errors.length} onclick={go}><Icon name="up" />{known && wrong.length ? "Export anyway" : "Export"}</button>{/if}
</footer>

<style>
  .wrong { display: flex; align-items: center; gap: 8px; color: var(--text); } .wrong span { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; } .wrong :global(svg) { color: var(--red); flex: none; }
  .in { padding: 0 8px; } label .txt { width: 170px; height: 34px; } p { margin: 0 2px 10px; color: var(--dim); } .gap { height: 10px; }
  .huge { display: block; font: 800 64px/1 var(--head); font-variant-numeric: tabular-nums; } .bar { height: 10px; border-radius: 5px; background: var(--hover); overflow: hidden; margin: 14px 0; } .bar i { display: block; height: 100%; background: var(--marigold); border-radius: 5px; transition: width .4s; }
  .fold { display: flex; align-items: center; justify-content: space-between; width: 100%; height: 38px; padding: 0 2px; font-weight: 700; }
  .fold span { display: grid; } .turned { transform: rotate(180deg); }
  footer { flex: none; padding: 10px 14px 14px; } footer p { margin-bottom: 8px; } .size { color: var(--text); font-weight: 600; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; } .old { opacity: .6; } footer .btn { width: 100%; justify-content: center; }
</style>
