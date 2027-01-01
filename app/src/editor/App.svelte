<script>
  import { onMount, untrack } from "svelte";
  import { app, ui, nr, tab, clock, toast, fail, load, poll, start, startAgain, show, openPanel, seekTo, audio, onSelection, loadVideos, scope, filmOf, only } from "./core.svelte.js";
  import { menu } from "./pop.js";
  import { choose, picked, putAsset, soundOnly } from "./seq.svelte.js";
  import { menuFor, editKey } from "./menus.js";
  import "./does.js";
  import { act, actionOf, loadActions, possible } from "../ui/actions.svelte.js";
  import { inSight } from "./frames.js";
  import Prepare from "./Prepare.svelte";
  import Edit from "./Edit.svelte";
  import Shorts from "./Shorts.svelte";
  import Motion from "./Motion.svelte";
  import Menu from "../ui/Menu.svelte";
  import Lost from "./Lost.svelte";
  import Job from "./Job.svelte";

  nr.picked = picked;
  let P = $derived(app.P), job = $derived(app.job);
  // With a short open, the project tells the length of that: the whole of it is with the videos.
  let long = $derived((P?.scope && app.V?.items.find(x => x.item.kind === "full")?.length) || P?.length);
  let shorts = $derived(app.V?.items.filter(x => x.item.kind !== "full").length);
  $effect(() => { if (P) tab.title((only && filmOf(only)?.item.title) || P.title || P.name, only ? "phone" : P.ready && soundOnly() ? "mic" : "film"); });
  $effect(() => { tab.busy(job?.running ? job.fraction : null); }); // the tab shows how far it is
  loadActions().catch(fail);
  const loaded = load().then(() => { poll(); if (app.P?.ready) loadVideos(); }, fail);
  onMount(() => tab.ready({
    asked: (part, q) => loaded.then(() => { // a link: "editor/<project>/spelling?t=8"
      if (part) { if (["prepare", "edit", "videos", "shorts", "motion"].includes(part)) open(part === "shorts" ? "videos" : part); else if (app.P?.ready) { open("edit"); openPanel(part); } }
      if (q.film) ui.film = q.film;
      if (q.t && app.P?.ready) seekTo(+q.t);
    }),
    actions: possible, act, // for Ctrl K, which is the window's
    put: a => loaded.then(() => putAsset(a)),
    shown: on => { inSight(on); if (!on) { audio.pause(); if (document.fullscreenElement) document.exitFullscreen(); } },
  }));
  // What is open decides what the edit is: the one in Shorts, or the one over the timeline.
  $effect(() => { ui.video; ui.film; ui.folder; ui.view; untrack(() => { if (app.P?.ready) scope(); }); });
  $effect(() => { ui.film; untrack(() => choose(null)); });

  function open(v) {
    if (["edit", "videos"].includes(v) && !P?.ready) return toast("Get the project ready first");
    // With no video made yet, the small one is made first: full size waits for an export.
    if (v === "videos" && !P.videos && !app.job?.running) {
      ui.toVideos = true; toast("Making a small preview. Shorts opens on it");
      return start("api/seq/render", { draft: true });
    }
    if (v === "videos" && !P.videos) return toast("Wait for what is running to finish");
    if (v === "videos" && ui.view === "edit" && ui.film !== "full") { ui.video = ui.film; ui.board = false; }
    show(v);
  }
  function keys(e) {
    if (actionOf(e, ["app"]) || (e.ctrlKey && !e.altKey && e.key >= "1" && e.key <= "9")) { e.preventDefault(); return tab.key(e); } // the app's own
    editKey(e);
  }
  function context(e) { e.preventDefault(); const items = menuFor(e); if (items) menu(e, items); }
</script>

<svelte:document
  onpointerdowncapture={e => (nr.pointer = { clientX: e.clientX, clientY: e.clientY })}
  onselectionchange={onSelection} oncontextmenu={context} onkeydown={keys} />
<!-- a file dropped beside the place for it does not replace the page -->
<svelte:window ondragover={e => e.preventDefault()} ondrop={e => e.preventDefault()} />

<nav class="chips views" aria-label="Parts">
  <button aria-pressed={ui.view === "prepare"} onclick={() => open("prepare")}>Prepare{#if P?.lines_stale || P?.audio_stale}<i class="dot" title="The recording changed since"></i>{/if}</button>
  <button aria-pressed={ui.view === "edit"} disabled={!P?.ready} onclick={() => { ui.film = only ?? "full"; open("edit"); }}>{P && !P.picture && !app.Q?.seq.clips.length ? "Recording" : "Video"}{#if P?.ready}<small>{clock(long, 0)}</small>{/if}</button>
  <button aria-pressed={ui.view === "videos"} disabled={!P?.ready || (!P.videos && !app.Q?.seq.clips.length)} title={P?.ready && !P.videos ? "Shorts are cut from a picture: add some to this recording first" : null} onclick={() => { ui.board = true; open("videos"); }}>Shorts{#if P?.ready}<small>{shorts ?? 0}</small>{/if}</button>
  <button aria-pressed={ui.view === "motion"} disabled={!P} onclick={() => open("motion")}>Motion</button>
</nav>

{#if P}
  {#if ui.view === "motion"}<Motion />{/if}
  {#if P.ready}<Edit />{/if}
  {#if P.ready && ui.view === "videos"}<Shorts />{/if}
  {#if app.S}<Prepare />{/if}
{/if}

<Job own={ui.view === "motion" ? "motion" : null} />
{#if P?.lost && !ui.without}<Lost />{/if}
<Menu />

{#if app.toast}
  <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions, a11y_no_noninteractive_element_interactions -->
  <div id="toast" class:bad={app.toast.bad} role="status" onclick={e => { if (e.target.dataset.out) { app.toast = null; show("edit"); openPanel("export"); } else if (e.target.dataset.again) { app.toast = null; startAgain(); } }}>{@html app.toast.html}</div>
{/if}
