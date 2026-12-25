<script>
  // Exporting the whole video: what is made, how far it is, and what to do with it after.
  import { app, ui, start, stop, clock, saveSeq, show, api, fail, loadVideos } from "./core.svelte.js";
  import { copy, scenesTrack, laid, media, clipUrl, exportVideo } from "./seq.svelte.js";
  import Dialog from "../ui/Dialog.svelte";
  import Choose from "../ui/Choose.svelte";
  import Switch from "../ui/Switch.svelte";
  import Icon from "../ui/Icon.svelte";

  let P = $derived(app.P), Q = $derived(app.Q), q = $derived(Q.seq), job = $derived(app.job);
  let clips = $derived(q.clips.some(c => q.tracks.find(t => t.id === c.track)?.kind === "video")), picture = $derived(!!P.picture || clips);
  let what = $state("video"), withShorts = $state(false);
  $effect(() => { if (!picture) what = "sound"; });
  let shorts = $derived(app.V?.items.filter(x => x.item.kind !== "full" && !x.errors.length) ?? []);
  const setSeq = patch => saveSeq({ ...copy(), ...patch });
  const tall = $derived(q.size[1] > q.size[0]), wide = n => (tall ? [Math.round((n * 9) / 16), n] : [Math.round((n * 16) / 9), n]);
  const SIZES = $derived(tall ? [["4K", [2160, 3840]], ["1080p", [1080, 1920]], ["720p", [720, 1280]]] : [["4K", wide(2160)], ["1080p", wide(1080)], ["720p", wide(720)]]);
  let own = $derived(!SIZES.some(([, s]) => s.join() === q.size.join()));
  let face = $derived.by(() => { const c = laid(scenesTrack())[0]?.c; return !c ? "" : c.asset && media(c)?.thumb ? `asset/thumb/${c.asset}` : media(c)?.kind === "image" ? clipUrl(c) : ""; });

  let running = $derived(!!job?.running && ["export", "videos", "video"].includes(job.kind)), other = $derived(!!job?.running && !running);
  let done = $derived(ui.exported && !running);
  let file = $state.raw(null); // { path, bytes }
  const kindOf = () => (ui.exported === "export" ? "sound" : "video");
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
    ui.exported = ""; const ids = withShorts ? shorts.map(x => x.item.id) : [];
    if (what === "sound") return start("api/export");
    if (clips || !P.picture) { if (ids.length) ui.next = ids; return exportVideo(); }
    start("api/videos/export", { ids: ["full", ...ids] });
  }
  const close = () => { ui.exporting = ""; if (done) ui.exported = ""; };
  const size = b => (b > 1e9 ? (b / 1e9).toFixed(1) + " GB" : b > 1e6 ? Math.round(b / 1e6) + " MB" : Math.max(1, Math.round(b / 1e3)) + " KB");
  let name = $derived(P.title || P.name);
</script>

{#snippet picked()}{#if face && what !== "sound"}<img src={face} alt="">{:else}<div class="cover"><Icon name={picture ? "film" : "mic"} size={44} /><b>{name}</b></div>{/if}{/snippet}

<Dialog width={860} label="Export" {close}>
  <div class="box">
    <h1>{running ? "Exporting" : done ? "It is ready" : "Export"}</h1>
    {#if running}
      <div class="two">
        <div>{@render picked()}<h2>{name}</h2><p class="dim">{clock(P.length, 0)}</p></div>
        <div class="how"><b class="huge">{Math.round((job.fraction || 0) * 100)}%</b><p class="dim">{left || "Starting"}</p><div class="bar"><i style:width="{(job.fraction || 0) * 100}%"></i></div>
          {#if job.batch?.length > 1}<p>{job.batch.filter(e => e.state === "done").length} of {job.batch.length} done</p>{/if}
          <p class="dim end">You can close this and keep working. The tab shows how far it is.</p></div>
      </div>
      <footer><span class="grow"></span><button class="btn bare" onclick={stop}>Stop</button><button class="btn next bare" onclick={close}>Keep working</button></footer>
    {:else if done}
      <div class="ready">{@render picked()}<div class="grow"><h2>{name}</h2><p>{clock(P.length, 0)}{file ? ", " + size(file.bytes) : ""}</p><button class="btn dark" onclick={() => openFile("play")}><Icon name="play" size={20} />Play it</button></div></div>
      <div class="cards">
        <button onclick={() => openFile("folder")}><Icon name="folder" /><b>Show the file</b><small>{file?.path.split(/[\\/]/).pop() ?? ""}</small></button>
        {#if picture}<button onclick={() => { close(); show("videos"); loadVideos(); }}><Icon name="phone" /><b>Make shorts from it</b><small>Upright, with captions</small></button>{/if}
        <button onclick={() => (ui.exported = "")}><Icon name="redo" /><b>Export again</b><small>Another size or kind</small></button>
      </div>
    {:else}
      <div class="two">
        <div>{@render picked()}<h2>{name}</h2><p class="dim">{clock(P.length, 0)}</p>
          {#if what === "video" && shorts.length}<h3>With it</h3><Switch label="{shorts.length} {shorts.length > 1 ? "shorts" : "short"}" on={withShorts} set={v => (withShorts = v)} />{/if}</div>
        <div class="opts">
          {#if clips && !P.picture}<span>What</span><div class="chips">{#each [["video", "Video"], ["sound", "Sound alone"]] as [v, t]}<button aria-pressed={what === v} onclick={() => (what = v)}>{t}</button>{/each}</div>{/if}
          {#if what === "video"}
            <span>Size</span><div class="chips">{#each SIZES as [t, s]}<button aria-pressed={q.size.join() === s.join()} title={s.join(" x ")} onclick={() => setSeq({ size: s })}>{t}</button>{/each}{#if own}<button aria-pressed="true">{q.size.join(" x ")}</button>{/if}</div>
            <span>Frames a second</span><div class="chips">{#each [...new Set([24, 30, 60, q.fps])].sort((a, b) => a - b) as f}<button aria-pressed={q.fps === f} onclick={() => setSeq({ fps: f })}>{f}</button>{/each}</div>
            <span>Kind</span><div class="chips">{#each [["mp4", "MP4"], ["webm", "WebM"], ["mov", "MOV"], ["mkv", "MKV"], ["gif", "GIF"]] as [v, t]}<button aria-pressed={(q.format ?? "mp4") === v} title={v === "mp4" ? null : "Beside an MP4"} onclick={() => setSeq({ format: v === "mp4" ? undefined : v })}>{t}</button>{/each}</div>
          {:else}<span>Kind</span><p>M4A, as podcasts want it</p><span>Loudness</span><p>{P.loudness == null ? "As recorded" : P.loudness + " LUFS"}</p>{/if}
          <p class="dim where"><Icon name="folder" size={16} />Saved in the project's out folder</p>
        </div>
      </div>
      <footer><span class="grow dim">{other ? "Something else is running. It can start after that." : ""}</span><button class="btn next bare big" disabled={other} onclick={go}>Export</button></footer>
    {/if}
  </div>
</Dialog>

<style>
  .box { padding: 32px 34px 30px; min-height: 440px; display: flex; flex-direction: column; } h1 { font: 800 38px var(--head); margin: 0 0 20px; } h2 { font: 700 20px var(--head); margin: 14px 2px 2px; } h3 { font: 700 19px var(--head); margin: 22px 2px 6px; } p { margin: 2px; }
  .two { display: grid; grid-template-columns: 360px 1fr; gap: 34px; flex: 1; } img, .cover { width: 100%; aspect-ratio: 16/9; object-fit: cover; border-radius: 22px; } .cover { background: var(--rose); color: var(--on-rose); display: grid; place-content: center; justify-items: center; gap: 8px; } .cover b { font: 700 20px var(--head); }
  .opts > span { display: block; margin: 0 8px 4px; color: var(--dim); font-weight: 500; } .opts > .chips { margin-bottom: 18px; flex-wrap: nowrap; } .opts > p { margin: 0 8px 18px; font-weight: 600; } .opts .where { display: flex; gap: 10px; align-items: center; font-weight: 500; } .dim { color: var(--dim); }
  footer { display: flex; align-items: center; gap: 8px; margin-top: 16px; }
  .huge { font: 800 84px/1 var(--head); font-variant-numeric: tabular-nums; } .bar { height: 10px; border-radius: 5px; background: var(--hover); overflow: hidden; margin: 18px 0; } .bar i { display: block; height: 100%; background: var(--marigold); border-radius: 5px; transition: width .4s; } .how { display: flex; flex-direction: column; } .end { margin-top: auto; }
  .ready { display: flex; align-items: center; gap: 26px; padding: 18px; border-radius: 26px; background: var(--moss); color: var(--on-moss); } .ready img, .ready .cover { width: 300px; } .ready h2 { font-size: 26px; margin-top: 0; } .dark { background: var(--on-moss); color: var(--moss); margin-top: 14px; }
  .cards { display: grid; grid-auto-flow: column; grid-auto-columns: 1fr; gap: 10px; margin-top: 12px; } .cards button { display: grid; justify-items: start; gap: 4px; padding: 18px; border-radius: 20px; background: var(--raised); text-align: left; min-width: 0; } .cards button:hover { background: var(--hover); } .cards b { font-weight: 600; margin-top: 8px; } .cards small { color: var(--dim); max-width: 100%; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
</style>
