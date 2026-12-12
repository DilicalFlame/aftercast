<script>
  // The canvas's side panel: what can be put on the video. A click puts it at the playhead,
  // a drag puts it where it is let go (on the picture, or on a track).
  import { onMount } from "svelte";
  import Icon from "./Icon.svelte";
  import { app, ui, audio, api, start, fail, toast, clock } from "./core.svelte.js";
  import { add, addFile, fonts, loadFonts, installFonts, paint, SHAPES, OVERLAYS, STICKERS, addSticker, TEMPLATES, addTemplate, favorites, loadFavorites, addFavorite, removeFavorite } from "./elements.svelte.js";
  import { pick, addClip, scenesTrack, forgetLibrary, addImport } from "./seq.svelte.js";

  let { tab } = $props();
  // Kept as `folder/name`: by folder, the loose ones first.
  let folders = $derived(Object.entries(Object.groupBy(favorites.list, f => f.name.split("/").slice(0, -1).join("/"))).sort(([a], [b]) => a.localeCompare(b)));
  onMount(() => { loadFonts().catch(() => {}); loadFavorites().catch(() => {}); });
  $effect(() => { if (app.job && !app.job.running && app.job.kind === "fonts") loadFonts().catch(() => {}); });
  const TEXTS = [
    ["Heading", "Montserrat", 120, 700], ["Subheading", "Poppins", 72, 700], ["Body text", "Inter", 48, 400],
    ["POSTER", "Anton", 150, 400], ["BEBAS TITLE", "Bebas Neue", 140, 400], ["Elegant serif", "Playfair Display", 100, 700],
    ["Handwritten", "Caveat", 110, 700], ["Script", "Great Vibes", 120, 400], ["Marker", "Permanent Marker", 90, 400],
    ["Comic", "Bangers", 120, 400], ["Mono", "JetBrains Mono", 56, 400], ["हिन्दी शीर्षक", "Yatra One", 110, 400],
  ];
  const item = ([text, font, size, weight]) => ({ kind: "text", text, font, size, weight });
  const carry = (e, it) => e.dataTransfer.setData("application/x-element", JSON.stringify(it));
  const art = (c, s) => { c.width = 120; c.height = s.shape && s.shape !== "frame" ? (120 * SHAPES[s.shape][1]) / SHAPES[s.shape][0] : 68; paint(c, s); };
  const sticker = async (img, name) => {
    const { data } = await api("/api/shape", { drawing: STICKERS[name], look: true });
    img.src = "data:image/png;base64," + data;
  };
  const media = (e, audioToo) => pick(e, audioToo, a => {
    const tracks = app.Q.seq.tracks, t = audioToo ? tracks.find(x => x.kind === "audio") : tracks.find(x => x.kind === "video" && x.id !== scenesTrack() && !x.lock) ?? tracks.find(x => x.kind === "video");
    if (t) addClip(t.id, audio.currentTime, a);
  });
  /* ---- the project's own files: brought in, placed, and starred into the library ---- */
  let files = $state([]), bringing = $state("");
  const reload = () => api("/api/import").then(got => (files = got.files), fail);
  $effect(() => { if (tab === "media") reload(); });
  async function take(list) {
    for (const f of [...list]) {
      bringing = f.name;
      try {
        const r = await fetch("/api/import?name=" + encodeURIComponent(f.name), { method: "POST", headers: { "x-aftercast": "1" }, body: f });
        if (!r.ok) throw new Error(await r.text());
      } catch (e) { fail(e); }
    }
    bringing = ""; reload();
  }
  const src = f => "/media/import?name=" + encodeURIComponent(f.name);
  const keep = f => api("/api/import/keep", { name: f.name }).then(() => toast("In your library, under favorites."), fail);
  const forget = f => api("/api/import/remove", { name: f.name }).then(reload, fail);
  const lift = (e, f) => e.dataTransfer.setData("application/x-import", JSON.stringify(f));
  // Stickers brought in from Telegram: the library's own branch, looked at again after a job.
  let stickers = $state([]);
  $effect(() => { if (tab === "stickers" && !app.job?.running) api("/api/assets").then(got => { forgetLibrary(); stickers = got.assets.filter(a => a.branch === "stickers").reverse(); }, fail); });
  const read = f => new Promise((ok, no) => { const r = new FileReader(); r.onload = () => ok({ name: f.name, data: r.result.split(",")[1] }); r.onerror = no; r.readAsDataURL(f); });
  async function bring(e) {
    const files = [...e.target.files]; e.target.value = "";
    if (files.length) start("/api/assets/sticker", { files: await Promise.all(files.map(read)) });
  }
  function stick(a) { // over the picture, not in place of a scene
    const t = app.Q.seq.tracks.find(x => x.kind === "video" && x.id !== scenesTrack() && !x.lock) ?? app.Q.seq.tracks.find(x => x.kind === "video");
    if (t) addClip(t.id, audio.currentTime, a);
  }
</script>

<div class="add">
  {#if tab === "text"}
    <button class="btn primary" onclick={() => add(item(["Your text", "Inter", 72, 700]))}>Add a text box</button>
    {#each TEXTS as t}
      <button class="tpreset" style:font-family="'{t[1]}', sans-serif" style:font-weight={t[3]} draggable="true" ondragstart={e => carry(e, item(t))} title="{t[1]}: click, or drag onto the picture" onclick={() => add(item(t))}>{t[0]}</button>
    {/each}
    {#if fonts.fetched < fonts.want}
      <button class="btn small" disabled={app.job?.running} title="Open-licence typefaces, fetched once into your aftercast folder. Any .ttf or .otf you put in its fonts folder is offered too." onclick={installFonts}>Get {fonts.want} open fonts</button>
    {/if}
  {:else if tab === "shapes"}
    <button class="btn" aria-pressed={!!ui.pen} title="Click the picture point by point. Click the first point to close and fill, Enter to leave it a line, Escape to drop it." onclick={() => (ui.pen = ui.pen ? null : { points: [], smooth: false })}>{ui.pen ? "Drawing: click on the picture" : "Pen"}</button>
    {#if ui.pen}<label class="chk"><input type="checkbox" bind:checked={ui.pen.smooth} /> Smooth curves</label>{/if}
    <div class="tiles">
      {#each Object.keys(SHAPES) as shape}
        <button title={shape} draggable="true" ondragstart={e => carry(e, { kind: "shape", shape })} onclick={() => add({ kind: "shape", shape })}><canvas use:art={{ kind: "shape", shape, color: "#e8e8ea" }}></canvas></button>
      {/each}
    </div>
  {:else if tab === "stickers"}
    <div class="tiles">
      {#each Object.keys(STICKERS) as name}<button title={name} aria-label={name} onclick={() => addSticker(name)}><img alt="" use:sticker={name} /></button>{/each}
      {#each stickers as a (a.id)}<button title={a.title} aria-label={a.title} onclick={() => stick(a)}><img loading="lazy" alt="" src="/asset/file/{a.id}" /></button>{/each}
    </div>
    <label class="btn" title="Animated (.tgs) and video (.webm) stickers from Telegram, kept in your library">Import Telegram stickers<input type="file" accept=".tgs,.webm" multiple hidden onchange={bring} /></label>
  {:else if tab === "overlays"}
    <div class="tiles wide">
      {#each Object.entries(OVERLAYS) as [overlay, name]}
        <button draggable="true" ondragstart={e => carry(e, { kind: "overlay", overlay })} onclick={() => add({ kind: "overlay", overlay })}>
          <canvas use:art={{ kind: "overlay", overlay, color: overlay === "leak" || overlay === "tint" ? "#ff9a3c" : overlay === "border" ? "#ffffff" : "#000000" }}></canvas><small>{name}</small></button>
      {/each}
    </div>
  {:else if tab === "saved"}
    <h4>Templates</h4>
    {#each Object.keys(TEMPLATES) as name}<button class="btn" onclick={() => addTemplate(name)}>{name}</button>{/each}
    <h4>Saved</h4>
    {#each folders as [folder, list] (folder)}
      {#if folder}<h5>{folder}</h5>{/if}
      <div class="kept">
        {#each list as f (f.name)}
          <figure>
            <button title="Put it on at the playhead" onclick={() => addFavorite(f.name)}>{#if f.preview}<img src="/api/favorite/preview?name={encodeURIComponent(f.name)}" alt="" />{:else}<Icon name="library" size={22} />{/if}<span>{f.name.split("/").at(-1)}{f.clips > 1 ? ` · ${f.clips}` : ""}</span></button>
            <button class="gone" aria-label="Forget {f.name}" title="Forget it" onclick={() => removeFavorite(f.name)}>✕</button>
          </figure>
        {/each}
      </div>
    {:else}<p class="empty">Pick clips on the canvas or timeline, then Save.</p>{/each}
  {:else if tab === "media"}
    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <div class="imports" ondragover={e => e.preventDefault()} ondrop={e => { e.preventDefault(); if (e.dataTransfer.files.length) take(e.dataTransfer.files); }}>
      <label class="btn primary">{bringing ? `Bringing in ${bringing}…` : "Import"}<input type="file" accept="video/*,audio/*,image/*,.mkv" multiple hidden disabled={!!bringing} onchange={e => { take(e.target.files).then(() => (e.target.value = "")); }} /></label>
      <div class="tiles wide">
        {#each files as f (f.name)}
          <figure>
            <button class="shot" draggable="true" ondragstart={e => lift(e, f)} title="{f.name}: click to put it at the playhead, or drag it onto a track" onclick={() => addImport(f)}>
              {#if f.kind === "video"}<!-- svelte-ignore a11y_media_has_caption --><video src="{src(f)}#t=0.5" preload="metadata" muted draggable="false"></video>
              {:else if f.kind === "audio"}<span class="wavemark">♪</span>
              {:else}<img src={src(f)} alt="" loading="lazy" draggable="false" />{/if}
              <small>{f.name}</small>{#if f.len}<i>{clock(f.len, 0)}</i>{/if}
            </button>
            <button class="star" aria-label="Keep {f.name} in the library" title="Keep it in your library, for every project" onclick={() => keep(f)}><Icon name="star" size={13} /></button>
            <button class="gone" aria-label="Remove {f.name}" title="Remove it from the project" onclick={() => forget(f)}>✕</button>
          </figure>
        {/each}
      </div>
    </div>
    <button class="btn" onclick={e => media(e, false)}>Picture or video from the library</button>
    <button class="btn" onclick={e => media(e, true)}>Sound or music</button>
  {/if}
</div>
