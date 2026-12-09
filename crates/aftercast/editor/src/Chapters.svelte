<script>
  // Chapters: where each starts on the video, its title, and the one shift that moves every
  // time on the video (chapters, questions answered) together.
  import { onMount } from "svelte";
  import { app, audio, clock, seekTo, loadPublish, publish, readClock, start, toast } from "./core.svelte.js";
  let sending = $state(false);
  async function send() { sending = true; if (await publish("push", {})) toast("The description is on YouTube."); sending = false; }
  let measuring = $derived(app.job?.running && app.job.kind === "calibrate");

  onMount(loadPublish);
  let B = $derived(app.Pub);
  let own = $derived([...(B?.own ?? [])].sort((a, b) => a.vod_t - b.vod_t));
  let fresh = $state("");
  const here = () => Math.max(0, audio.currentTime - (B.zero ?? 0)); // the playhead, in seconds of the video
  const see = t => { if (B.zero != null) seekTo(Math.max(0, t + B.zero)); };
  const set = (c, change) => publish("chapter", { cid: c.cid, ...change });
  function typed(c, e) { const t = readClock(e.target.value); if (Number.isFinite(t)) set(c, { vod_t: t }); else e.target.value = clock(c.vod_t, 0); }
  const shift = ms => publish("offset", { offset_ms: Math.round(ms) });
  async function add() { if (fresh.trim() && await publish("chapter", { title: fresh, vod_t: here() })) fresh = ""; }
</script>

{#if !B}
  <div class="empty">…</div>
{:else if !B.timed}
  <p class="note">Chapters belong to a stream: they are times on its video on YouTube. This project has none.</p>
{:else}
  <div class="item"><div class="grow">Shift every time<br><small>{B.calibrated ? "Measured against YouTube's copy." : "Not measured. The video on YouTube runs a few seconds behind the clock."}</small></div>
    <button class="tx" aria-label="One second earlier" onclick={() => shift(B.offset_ms - 1000)}>-1</button>
    <input type="number" step="0.5" style="width:70px" aria-label="Shift, seconds" value={B.offset_ms / 1000} onchange={e => shift(+e.target.value * 1000)}>
    <button class="tx" aria-label="One second later" onclick={() => shift(B.offset_ms + 1000)}>+1</button></div>
  <p class="note" style="margin-top:8px"><button class="btn small" disabled={!!app.job?.running || !B.video_id} title="Fetches the sound of the first ten minutes of the video from YouTube and finds it in the recording. About half a minute." onclick={() => start("/api/publish/calibrate")}>{measuring ? "Measuring…" : B.calibrated ? "Measure again" : "Measure it"}</button>{#if measuring} {app.job.label ?? ""}{/if}</p>
  {#each own as c (c.cid)}
    <div class="item chapter" data-cid={c.cid}>
      <input type="text" class="mono" style="width:78px" aria-label="Starts at" value={clock(c.vod_t, 0)} onchange={e => typed(c, e)}>
      <input type="text" class="grow" aria-label="Title" maxlength="100" value={c.title} onchange={e => set(c, { title: e.target.value })}>
      <button class="tx" title="Show this moment" onclick={() => see(c.vod_t)}>Go</button>
      <button class="tx" title="Start it at the playhead" onclick={() => set(c, { vod_t: here() })}>Here</button>
      <button class="tx" aria-label="Delete the chapter" onclick={() => set(c, { delete: true })}>×</button>
    </div>
  {/each}
  <div class="item"><input type="text" class="grow" placeholder="New chapter at the playhead" maxlength="100" bind:value={fresh} onkeydown={e => e.key === "Enter" && add()}>
    <button class="btn small" disabled={!fresh.trim()} onclick={add}>Add</button></div>
  <p class="note" style="margin-top:14px">As the description lists them{B.chapters.length < 3 ? " (YouTube shows chapters only from three on)" : ""}:</p>
  <pre class="lines">{B.chapters.map(c => c.ts + " " + c.title).join("\n")}</pre>
  <p class="note">{#if B.video_id}<button class="btn small" class:primary={!B.pushed && !B.error} disabled={sending || B.pushed || !!B.error} title="Put the description, with these chapters, under the video on YouTube" onclick={send}>{B.pushed ? "On YouTube" : "Send to YouTube"}</button>{/if} {B.error ?? ""}</p>
{/if}
