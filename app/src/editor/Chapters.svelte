<script>
  // Chapters and the description under the video: where each part starts and its title, the
  // shift that moves every time on the video together, and the text as it is written.
  import { onMount } from "svelte";
  import { app, audio, ax, un, clock, seekTo, loadPublish, publish, readClock, start, toast } from "./core.svelte.js";
  import { menu } from "./pop.js";
  import Icon from "../ui/Icon.svelte";
  import Num from "./Num.svelte";

  onMount(loadPublish);
  let B = $derived(app.Pub), own = $derived([...(B?.own ?? [])].sort((a, b) => a.vod_t - b.vod_t));
  let sending = $state(false), reads = $state(false), open = $state(null);
  let measuring = $derived(app.job?.running && app.job.kind === "calibrate");
  async function send() { sending = true; if (await publish("push", {})) toast("The description is on YouTube."); sending = false; }
  const here = () => Math.max(0, audio.currentTime - (B.zero ?? 0)); // the playhead, in seconds of the video
  const see = t => { if (B.zero != null) seekTo(Math.max(0, t + B.zero)); };
  // A project of its own is watched as edited: its times are the edit's. A stream's are the video's.
  let local = $derived(!!B && !B.stream), shown = $derived(t => (local ? ax(t) : t));
  const set = (c, change) => publish("chapter", { cid: c.cid, ...change });
  function typed(c, e) { const t = readClock(e.target.value); if (Number.isFinite(t)) set(c, { vod_t: local ? un(t) : t }); else e.target.value = clock(shown(c.vod_t), 0); }
  const shift = ms => publish("offset", { offset_ms: Math.round(ms) });
  const add = () => publish("chapter", { title: "New chapter", vod_t: here() });
  const more = (e, c) => { e.preventDefault(); e.stopPropagation(); menu(e, [["Start it at the playhead", () => set(c, { vod_t: here() })], "-", ["Remove it", () => set(c, { delete: true })]]); };
  const save = e => { if (e.target.value !== B.readme) publish("readme", { text: e.target.value }); };
</script>

<div class="phead"><h2>Chapters</h2>{#if B?.timed}<button class="quiet strong" title="A chapter that starts at the playhead" onclick={add}><Icon name="plus" size={16} />Add one here</button>{/if}</div>
<div class="pbox">
  {#if B?.timed}
    {#each own as c (c.cid)}
      <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
      <div class="prow" class:at={open === c.cid} onclick={() => { open = c.cid; see(c.vod_t); }} oncontextmenu={e => more(e, c)}>
        <input class="when" aria-label="Starts at" value={clock(shown(c.vod_t), 0)} onclick={e => e.stopPropagation()} onchange={e => typed(c, e)}>
        <input class="title say" aria-label="Title" maxlength="100" value={c.title} onchange={e => set(c, { title: e.target.value })} onkeydown={e => { if (e.key === "Enter") e.target.blur(); }}>
        <button class="tool" title="More" aria-label="More" onclick={e => more(e, c)}><Icon name="more" size={18} /></button>
      </div>
    {:else}<p class="none">No chapters yet. YouTube shows them from three on.</p>{/each}
    {#if !local}<div class="shift"><span title={B.calibrated ? "Measured against YouTube's copy" : "The video on YouTube runs a few seconds behind the stream's own clock"}>Every time moved by</span>
      <Num step={0.5} unit=" s" title="How far every time is moved" value={B.offset_ms / 1000} onchange={v => shift(v * 1000)} />
      {#if B.video_id}<button class="quiet" disabled={!!app.job?.running} title="Finds the first ten minutes of the video on YouTube in the recording. About half a minute" onclick={() => start("api/publish/calibrate")}>{measuring ? "Measuring" : B.calibrated ? "Measure again" : "Measure it"}</button>{/if}</div>{/if}
  {/if}
  {#if B}
    <div class="ghead desc">Description<small></small><small class="count">{B.chars != null ? B.chars.toLocaleString() + " of 5,000" : ""}</small></div>
    {#if reads}<pre>{B.description ?? ""}</pre>
    {:else}<textarea class="txt" spellcheck="false" aria-label="The description" title="The chapters and links in it are filled in when it is read" value={B.readme} onblur={save}></textarea>{/if}
    {#if B.error}<p class="bad">{B.error}</p>{/if}
  {/if}
</div>
{#if B}<div class="foot">
  {#if B.video_id}<button class="btn small raised bare" disabled={sending || B.pushed || !!B.error} onclick={send}>{B.pushed ? "On YouTube" : sending ? "Sending" : "Send to YouTube"}</button>{/if}
  <button class="btn small bare" aria-pressed={reads} onclick={() => (reads = !reads)}>{reads ? "Write it" : "As it reads"}</button></div>{/if}

<style>
  .pbox { display: flex; flex-direction: column; }
  input { border: 0; background: none; outline: none; min-width: 0; } input:focus { box-shadow: 0 2px 0 var(--marigold); }
  .when { width: 58px; text-align: right; color: var(--dim); font-size: 14px; font-variant-numeric: tabular-nums; } .title { flex: 1; font-size: 16px; font-weight: 500; }
  .tool { color: var(--dim); opacity: 0; } .prow:hover .tool, .tool:focus-visible { opacity: 1; }
  .shift { display: flex; align-items: center; gap: 8px; padding: 6px 10px; color: var(--dim); font-size: 14.5px; }
  .desc .count { flex: none; }
  textarea.txt { flex: 1; min-height: 180px; margin: 2px 8px; width: auto; background: var(--page); font-size: 14.5px; }
  pre { font: 500 14.5px/1.5 var(--ui); white-space: pre-wrap; overflow-wrap: anywhere; margin: 2px 12px; }
  .bad { padding: 6px 12px; } .foot { display: flex; gap: 4px; padding: 8px 14px 14px; } .btn[disabled] { opacity: .5; }
</style>
