<script>
  // Exporting the video that is open: what is made, how far it is, and what to do with it after. A
  // panel, so that the player keeps its place while the settings are looked at.
  import { app, ui, start, stop, clock, saveSeq, show, api, fail, loadVideos, filmOf } from "./core.svelte.js";
  import { copy, scenesTrack, laid, media, clipUrl, exportVideo } from "./seq.svelte.js";
  import Choose from "../ui/Choose.svelte";
  import Switch from "../ui/Switch.svelte";
  import Icon from "../ui/Icon.svelte";
  import { exportThese } from "./shorts/exports.js";

  let P = $derived(app.P), Q = $derived(app.Q), q = $derived(Q.seq), job = $derived(app.job);
  let clips = $derived(q.clips.some(c => q.tracks.find(t => t.id === c.track)?.kind === "video")), picture = $derived(!!P.picture || clips);
  let mine = $derived(ui.film === "full" ? null : filmOf(ui.film)), up = $derived(!!mine?.item.vertical && !mine.item.vertical.off); // a video of its own, not the whole
  let what = $state("video"), withShorts = $state(false);
  $effect(() => { if (!picture) what = "sound"; });
  let shorts = $derived(app.V?.items.filter(x => x.item.kind !== "full" && !x.errors.length) ?? []);
  const setSeq = patch => saveSeq({ ...copy(), ...patch });
  const tall = $derived(q.size[1] > q.size[0]), wide = n => (tall ? [Math.round((n * 9) / 16), n] : [Math.round((n * 16) / 9), n]);
  const SIZES = $derived(tall ? [["4K", [2160, 3840]], ["1080p", [1080, 1920]], ["720p", [720, 1280]]] : [["4K", wide(2160)], ["1080p", wide(1080)], ["720p", wide(720)]]);
  let own = $derived(!SIZES.some(([, s]) => s.join() === q.size.join()));
  let face = $derived.by(() => { const c = laid(scenesTrack())[0]?.c; return !c ? "" : c.asset && media(c)?.thumb ? `asset/thumb/${c.asset}` : media(c)?.kind === "image" ? clipUrl(c) : ""; });

  let running = $derived(!!job?.running && ["export", "videos", "video"].includes(job.kind) || (!!ui.next && job?.kind === "video")), other = $derived(!!job?.running && !running);
  let done = $derived(ui.exported && !running);
  let file = $state.raw(null); // { path, bytes }
  const kindOf = () => (mine ? mine.item.id : ui.exported === "export" ? "sound" : "video");
  $effect(() => { if (done) api("api/out", { what: kindOf() }).then(f => (file = f), fail); });
  const openFile = how => api("api/out", { what: kindOf(), open: how }).catch(fail);

  let began = $state(0), first = 0, left = $state("");
  $effect(() => { // how long is left, from how fast it has gone
    const f = job?.fraction ?? 0; if (!running) { began = 0; left = ""; return; }
    if (!began) { began = Date.now(); first = f; return; }
    const s = (Date.now() - began) / 1000; if (s < 4 || f - first < 0.02) return;
    const more = ((1 - f) * s) / (f - first); left = more < 50 ? "Less than a minute left" : `About ${Math.round(more / 60) || 1} ${Math.round(more / 60) > 1 ? "minutes" : "minute"} left`;
  });
  function go() {
    ui.exported = ""; if (mine) return exportThese([mine.item.id]); const ids = withShorts ? shorts.map(x => x.item.id) : [];
    if (what === "sound") return start("api/export");
    if (clips || !P.picture) { if (ids.length) ui.next = ids; return exportVideo(); }
    start("api/videos/export", { ids: ["full", ...ids] });
  }
  const size = b => (b > 1e9 ? (b / 1e9).toFixed(1) + " GB" : b > 1e6 ? Math.round(b / 1e6) + " MB" : Math.max(1, Math.round(b / 1e3)) + " KB");
  let name = $derived(mine?.item.title || P.title || P.name);
</script>

{#snippet picked()}
  <div class="top"><div class="face">{#if face && what !== "sound"}<img src={face} alt="">{:else}<Icon name={picture ? "film" : "mic"} size={24} />{/if}</div>
    <h3 class="say">{name}</h3></div>
{/snippet}

<div class="phead"><h2>{running ? "Exporting" : done ? "It is ready" : "Export"}</h2><small>{clock(P.length, 0)}{done && file ? ", " + size(file.bytes) : ""}</small></div>
<div class="pbox">
  <div class="in">
    {@render picked()}
    {#if running}
      <b class="huge">{Math.round((job.fraction || 0) * 100)}%</b><div class="bar"><i style:width="{(job.fraction || 0) * 100}%"></i></div>
      <p>{left || "Starting"}{#if job.batch?.length > 1}. {job.batch.filter(e => e.state === "done").length} of {job.batch.length} done{/if}</p>
    {:else if done}
      <div class="after">
        <button onclick={() => openFile("folder")} title={file?.path.split(/[\\/]/).pop()}><Icon name="folder" />Show the file</button>
        {#if picture && !mine}<button onclick={() => { ui.exported = ""; show("videos"); loadVideos(); }}><Icon name="phone" />Make shorts from it</button>{/if}
        <button onclick={() => (ui.exported = "")}><Icon name="redo" />Export again</button>
      </div>
    {:else}
      {#if clips && !P.picture && !mine}<span>What</span><div class="chips">{#each [["video", "Video"], ["sound", "Sound alone"]] as [v, t]}<button aria-pressed={what === v} onclick={() => (what = v)}>{t}</button>{/each}</div>{/if}
      {#if what === "video"}
        <span>Size</span><div class="chips">{#if up}<button aria-pressed="true">1080 x 1920</button>{:else}{#each SIZES as [t, s]}<button aria-pressed={q.size.join() === s.join()} title={s.join(" x ")} onclick={() => setSeq({ size: s })}>{t}</button>{/each}{#if own}<button aria-pressed="true">{q.size.join(" x ")}</button>{/if}{/if}</div>
        <span>Frames a second</span><div class="chips">{#each [...new Set([24, 30, 60, q.fps])].sort((a, b) => a - b) as f}<button aria-pressed={q.fps === f} onclick={() => setSeq({ fps: f })}>{f}</button>{/each}</div>
        <span>Kind</span><div class="chips">{#each [["mp4", "MP4"], ["webm", "WebM"], ["mov", "MOV"], ["mkv", "MKV"], ["gif", "GIF"]] as [v, t]}<button aria-pressed={(q.format ?? "mp4") === v} title={v === "mp4" ? null : "Beside an MP4"} onclick={() => setSeq({ format: v === "mp4" ? undefined : v })}>{t}</button>{/each}</div>
        {#if shorts.length && !mine}<Switch label="With {shorts.length} {shorts.length > 1 ? "shorts" : "short"}" on={withShorts} set={v => (withShorts = v)} />{/if}
      {:else}<div class="set"><span>Kind</span><b>M4A</b></div><div class="set"><span>Loudness</span><b>{P.loudness == null ? "As recorded" : P.loudness + " LUFS"}</b></div>{/if}
    {/if}
  </div>
</div>
<footer>
  {#if running}<button class="btn raised big" onclick={stop}>Stop</button>
  {:else if done}<button class="btn next big" onclick={() => openFile("play")}><Icon name="play" />Play it</button>
  {:else}{#if other}<p>Something else is running. It can start after that.</p>{:else if mine?.errors.length}<p>{mine.errors[0]}</p>{/if}<button class="btn next big" title="Saved in the project's out folder" disabled={other || !!mine?.errors.length} onclick={go}><Icon name="up" />Export</button>{/if}
</footer>

<style>
  .in { padding: 0 8px; } .top { display: flex; align-items: center; gap: 14px; margin: 2px 0 16px; } h3 { font: 700 18px/1.2 var(--head); margin: 0; min-width: 0; } p { margin: 0 2px; color: var(--dim); }
  .face { width: 104px; flex: none; aspect-ratio: 16/9; border-radius: 12px; overflow: hidden; background: var(--rose); color: var(--on-rose); display: grid; place-items: center; } img { width: 100%; height: 100%; object-fit: cover; }
  .in > span { display: block; margin: 0 2px 4px; color: var(--dim); font-weight: 500; } .chips { margin: 0 -4px 14px; }
  .huge { display: block; font: 800 64px/1 var(--head); font-variant-numeric: tabular-nums; } .bar { height: 10px; border-radius: 5px; background: var(--hover); overflow: hidden; margin: 14px 0; } .bar i { display: block; height: 100%; background: var(--marigold); border-radius: 5px; transition: width .4s; }
  .after button { display: flex; align-items: center; gap: 12px; width: 100%; height: 44px; padding: 0 12px; margin-bottom: 4px; border-radius: 13px; font-weight: 600; } .after button:hover { background: var(--raised); }
  footer { flex: none; padding: 10px 14px 14px; } footer p { margin-bottom: 8px; } footer .btn { width: 100%; justify-content: center; }
</style>
