<script>
  import { onMount, untrack } from "svelte";
  import { app, ui, nr, clock, toast, fail, load, poll, stop, exporting, start, startAgain, show, openProject, onSelection, stepBack, loadVideos, scope, typingIn, doing } from "./core.svelte.js";
  import { menu, closePop, popOpen } from "./pop.js";
  import { menuFor, editKey, palette, lookBox, newProject, helpPop, versionsPop } from "./menus.js";
  import Home from "./Home.svelte";
  import Prepare from "./Prepare.svelte";
  import Edit from "./Edit.svelte";
  import Videos from "./Videos.svelte";
  import Library from "./Library.svelte";
  import Motion from "./Motion.svelte";
  import { exportVideo } from "./seq.svelte.js";

  let P = $derived(app.P), job = $derived(app.job);
  let home = $derived(!P || P.open === false);
  let on = $derived(!!job?.running), claude = $derived(on && job.kind === "assistant");
  // Whether this bar has the Export button: in Video the buttons are there.
  let exports = $derived(!!P?.ready && !["videos", "library", "motion"].includes(ui.view) && !P.scope);
  let out = $derived(exporting() && (exports || ui.view === "videos"));
  $effect(() => { document.title = (home ? (ui.home === "library" ? "Library" : "Projects") : P.title || "Project") + " · aftercast"; });
  $effect(() => { if (home) history.replaceState(null, "", ui.home === "library" ? "#library" : location.pathname); });
  onMount(() => { load().then(poll, fail); });
  $effect(() => { ui.video; ui.folder; untrack(() => { if (app.P?.ready && (app.P.scope?.id ?? "full") !== (ui.video ?? "full")) scope(); }); });

  function tab(v) {
    if (v !== "prepare" && v !== "library" && v !== "motion" && !P?.ready) return toast("Prepare the project first.");
    // With no video made yet, the small one is made first: full size waits for an export.
    if (v === "videos" && !P.videos && !app.job?.running) {
      ui.toVideos = true; toast("Making a small preview. Video opens on it.");
      return start("/api/seq/render", { draft: true });
    }
    if (v === "videos" && !P.videos) return toast("Wait for what is running to finish.");
    show(v);
  }
  function keys(e) {
    if ((e.ctrlKey || e.metaKey) && !e.altKey && e.key.toLowerCase() === "k") { e.preventDefault(); return palette(); }
    // A slider or a button in focus is no place to type: Ctrl Z and Ctrl Y are the edit's.
    if (ui.view === "videos" && (e.ctrlKey || e.metaKey) && ["z", "y"].includes(e.key.toLowerCase()) && !typingIn(e)) { e.preventDefault(); return stepBack(e.shiftKey || e.key.toLowerCase() === "y").then(loadVideos); }
    editKey(e);
  }
  function context(e) { e.preventDefault(); const items = menuFor(e); if (items) menu(e, items); }
</script>

<svelte:document
  onpointerdowncapture={e => (nr.pointer = { clientX: e.clientX, clientY: e.clientY })}
  onselectionchange={onSelection} oncontextmenu={context} onkeydown={keys} />
<!-- a file dropped beside the place for it does not replace the page -->
<svelte:window onwheelcapture={() => popOpen("menu") && closePop()} ondragover={e => e.preventDefault()} ondrop={e => e.preventDefault()} />

<header>
  <div class="brand"><i class="mark"></i>
    {#if !home}<button class="crumb" id="crumb" title="All projects" onclick={() => (on ? toast("Wait for the running job, or stop it.") : openProject(null))}>Projects</button><span class="sep">/</span>{/if}
    <b id="title">{home ? "aftercast" : P.title || "Project"}</b><span id="sub"></span>
  </div>
  {#if home}
    <div class="seg" role="tablist" aria-label="Page">
      <button role="tab" aria-selected={ui.home !== "library"} onclick={() => (ui.home = "projects")}>Projects</button>
      <button role="tab" aria-selected={ui.home === "library"} onclick={() => (ui.home = "library")}>Library</button>
    </div>
  {/if}
  <div class="seg" role="tablist" aria-label="View" hidden={home}>
    <button role="tab" aria-selected={ui.view === "prepare"} onclick={() => tab("prepare")}>Prepare{#if P?.lines_stale || P?.audio_stale}<i class="dot"></i>{/if}</button>
    <button role="tab" aria-selected={ui.view === "edit"} onclick={() => tab("edit")}>Audio</button>
    <button role="tab" aria-selected={ui.view === "videos"} disabled={P?.ready && !P.videos && !app.Q?.seq.clips.length} title={P?.ready && !P.videos ? (app.Q?.seq.clips.length ? "Makes a small preview, then opens. Exports are full size" : "Make a video first: plan the storyboard, or record one") : "Shorts, clips and the full video, cut from the picture"} onclick={() => tab("videos")}>Video</button>
    <button role="tab" aria-selected={ui.view === "motion"} onclick={() => tab("motion")}>Motion</button>
    <button role="tab" aria-selected={ui.view === "library"} onclick={() => tab("library")}>Library</button>
  </div>
  <div class="right">
    {#if on && !out}
      <div class="pill" class:busy={claude} id="pill">
        <span>{doing(job)}</span>
        <div class="bar"><i style:width="{job.fraction * 100}%"></i></div>
        <span class="mono">{claude ? "" : Math.round(job.fraction * 100) + "%"}</span>
        <button class="tx" id="stop" title="Stop here. What is done is kept." onclick={stop}>Stop</button>
      </div>
    {/if}
    {#if P?.ready}<span class="len mono" title="Length of the edit, of the recording"><b>{clock(P.length, 0)}</b> of {clock(P.duration, 0)}</span>{/if}
    <button class="btn small" id="look" title="Appearance" aria-label="Appearance" onclick={lookBox}>Aa</button>
    <button class="btn small" id="goto" title="Go to a series, a project or a command" onclick={() => palette()}>Go to<kbd>Ctrl K</kbd></button>
    {#if P?.ready}<button class="btn small" title="Every change to the edit, kept: go back to any of them" onclick={versionsPop}>History</button>{/if}
    {#if !home}<button class="btn small" id="help" aria-label="Keyboard shortcuts" onclick={helpPop}>?</button>{/if}
    {#if exports}
      {#if out}<span class="mono" title={doing(job)}>Exporting {Math.round(job.fraction * 100)}%</span><button class="btn" id="stop" title="Stop here. What is done is kept." onclick={stop}>Stop</button>{/if}
      {#if app.Q?.seq.clips.length}<button class="btn" class:primary={!app.Q.final.at || app.Q.preview.stale} id="export" title="Export the edit with its timeline: the video at full size, or the sound alone" disabled={on} onclick={e => menu(e, [["Video, full size", exportVideo], ["Sound alone", () => start("/api/export")], app.Q.final.at && "-", app.Q.final.at && ["Play the exported video", () => open("/media/final")]])}>Export</button>
      {:else}<button class="btn" class:primary={P.out.stale} id="export" title="Export the edit as one file" disabled={on} onclick={() => start("/api/export")}>{P.out.stale ? "Export" : "Exported"}</button>{/if}
    {/if}
  </div>
</header>

{#if home}
  {#if ui.home === "library"}<Library />{:else if app.H}<Home />{:else}<section></section>{/if}
{:else}
  {#if ui.view === "library"}<Library project />{/if}
  {#if ui.view === "motion"}<Motion />{/if}
  {#if P.ready}<Edit />{/if}
  {#if P.ready && ui.view === "videos"}<Videos />{/if}
  {#if app.S}<Prepare />{/if}
{/if}

{#if app.toast}
  <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions, a11y_no_noninteractive_element_interactions -->
  <div id="toast" class:bad={app.toast.bad} role="status" onclick={e => { if (e.target.dataset.again) { app.toast = null; startAgain(); } }}>{@html app.toast.html}</div>
{/if}
