<script>
  // What can be put on the video. A click puts it at the playhead, a drag puts it where it
  // is let go (on the picture, or on the timeline).
  import { onMount } from "svelte";
  import Icon from "../ui/Icon.svelte";
  import { app, ui, audio, ax, api, start, fail, toast, clock } from "./core.svelte.js";
  import { add, fonts, loadFonts, installFonts, paint, SHAPES, OVERLAYS, STICKERS, addSticker, TEMPLATES, addTemplate, favorites, loadFavorites, addFavorite, removeFavorite } from "./elements.svelte.js";
  import { pick, addClip, addTitle, scenesTrack, forgetLibrary, addImport, change, tlx } from "./seq.svelte.js";
  import { menu } from "./pop.js";

  let tab = $state("text");
  onMount(() => { loadFonts().catch(() => {}); loadFavorites().catch(() => {}); });
  $effect(() => { if (app.job && !app.job.running && app.job.kind === "fonts") loadFonts().catch(() => {}); });
  const TEXTS = [
    ["हर इंसान", "Anek Devanagari", 110, 700], ["Big and loud", "Montserrat", 130, 700], ["Quiet line", "Poppins", 64, 400], ["Name, what they do", "Inter", 48, 400],
    ["POSTER", "Anton", 150, 400], ["Elegant", "Playfair Display", 100, 700], ["Handwritten", "Caveat", 110, 700], ["Marker", "Permanent Marker", 90, 400],
    ["Comic", "Bangers", 120, 400], ["Typewriter", "JetBrains Mono", 56, 400], ["Script", "Great Vibes", 120, 400], ["हिन्दी शीर्षक", "Yatra One", 110, 400],
  ];
  const NAMES = { arrow: "Arrow", rect: "Box", circle: "Circle", line: "Line" }; // others by their own word
  const nice = s => NAMES[s] ?? s[0].toUpperCase() + s.slice(1).replace(/[-_]/g, " ");
  const item = ([text, font, size, weight]) => ({ kind: "text", text, font, size, weight });
  const MOVES = [["Rises", "slide-up"], ["Pops in", "pop"], ["Zooms in", "zoom"]];
  async function moving(how) { await add(item(TEXTS[1])); if (tlx.clip) change(tlx.clip, x => { x.anim_in = how; x.anim_out = "fade"; }); }
  const carry = (e, it) => e.dataTransfer.setData("application/x-element", JSON.stringify(it));
  const art = (c, s) => { c.width = 120; c.height = s.shape && s.shape !== "frame" ? (120 * SHAPES[s.shape][1]) / SHAPES[s.shape][0] : 68; paint(c, s); };
  const sticker = async (img, name) => { const { data } = await api("api/shape", { drawing: STICKERS[name], look: true }); img.src = "data:image/png;base64," + data; };
  const over = () => app.Q.seq.tracks.find(x => x.kind === "video" && x.id !== scenesTrack() && !x.lock) ?? app.Q.seq.tracks.find(x => x.kind === "video"); // over the picture, not in place of a scene
  const place = a => { const t = over(); if (t) addClip(t.id, audio.currentTime, a); };
  const sound = kind => pick(true, a => { const T = app.Q.seq.tracks.filter(x => x.kind === "audio"), t = T.find(x => (kind === "music") === /music/i.test(x.name) && x.id !== "a1") ?? T.at(-1); if (t) addClip(t.id, audio.currentTime, a); }, { first: kind === "music" ? "music" : "" });

  /* ---- the project's own files: brought in, placed, and kept in the library ---- */
  let files = $state([]), bringing = $state(""), over_ = $state(false);
  const reload = () => api("api/import").then(got => (files = got.files), fail);
  $effect(() => { if (tab === "files") reload(); });
  async function take(list) {
    for (const f of [...list]) {
      bringing = f.name;
      try {
        const r = await fetch("api/import?name=" + encodeURIComponent(f.name), { method: "POST", headers: { "x-aftercast": "1" }, body: f });
        if (!r.ok) throw new Error(await r.text());
      } catch (e) { fail(e); }
    }
    bringing = ""; reload();
  }
  const src = f => "media/import?name=" + encodeURIComponent(f.name);
  const fileMenu = (e, f) => { e.preventDefault(); e.stopPropagation(); menu(e, [["Put it at the playhead", () => addImport(f)], ["Keep it in the library, for every project", () => api("api/import/keep", { name: f.name }).then(() => toast("In your library, under favorites."), fail)], "-", ["Remove it from the project", () => api("api/import/remove", { name: f.name }).then(reload, fail)]]); };

  // Stickers brought in from Telegram: the library's own branch, looked at again after a job.
  let stickers = $state([]);
  $effect(() => { if (tab === "stickers" && !app.job?.running) api("api/assets").then(got => { forgetLibrary(); stickers = got.assets.filter(a => a.branch === "stickers").reverse(); }, fail); });
  const read = f => new Promise((ok, no) => { const r = new FileReader(); r.onload = () => ok({ name: f.name, data: r.result.split(",")[1] }); r.onerror = no; r.readAsDataURL(f); });
  async function bring(e) { const got = [...e.target.files]; e.target.value = ""; if (got.length) start("api/assets/sticker", { files: await Promise.all(got.map(read)) }); }

  // Kept as `folder/name`: by folder, the loose ones first.
  let folders = $derived(Object.entries(Object.groupBy(favorites.list, f => f.name.split("/").slice(0, -1).join("/"))).sort(([a], [b]) => a.localeCompare(b)));
  let now = $state(0);
  $effect(() => { const id = setInterval(() => (now = audio.currentTime), 300); return () => clearInterval(id); });
</script>

<div class="phead"><h2>Add</h2></div>
<div class="chips strip">{#each [["text", "Text"], ["shapes", "Shapes"], ["stickers", "Stickers"], ["effects", "Effects"], ["files", "Files"], ["saved", "Saved"]] as [v, t]}<button aria-pressed={tab === v} onclick={() => (tab = v)}>{t}</button>{/each}</div>
<div class="pbox">
  {#if tab === "text"}
    <button class="btn small next" onclick={() => add(item(["Your text", "Inter", 72, 700]))}><Icon name="plus" size={18} />Add a text box</button>
    <div class="grid two">{#each TEXTS as t}<button class="tile say" style:font-family="'{t[1]}', Figtree, var(--hindi)" style:font-weight={t[3]} draggable="true" title={t[1]} ondragstart={e => carry(e, item(t))} onclick={() => add(item(t))}>{t[0]}</button>{/each}</div>
    <h3>Comes in moving</h3>
    <div class="grid three">{#each MOVES as [name, how]}<button class="tile low" onclick={() => moving(how)}>{name}</button>{/each}</div>
    {#if fonts.fetched < fonts.want}<button class="quiet strong" disabled={app.job?.running} title="Open typefaces, fetched once into your aftercast folder. Any .ttf or .otf you put in its fonts folder is offered too" onclick={installFonts}><Icon name="down2" size={16} />Get {fonts.want} open fonts</button>{/if}
  {:else if tab === "shapes"}
    <div class="grid four">
      <button class="tile sq" class:on={!!ui.pen} title="Click the picture point by point. The first point again closes it, Enter leaves it a line, Escape drops it" onclick={() => (ui.pen = ui.pen ? null : { points: [], smooth: false })}><Icon name="pen" size={24} /><small>Pen</small></button>
      {#each Object.keys(SHAPES) as shape}<button class="tile sq" title={nice(shape)} aria-label={nice(shape)} draggable="true" ondragstart={e => carry(e, { kind: "shape", shape })} onclick={() => add({ kind: "shape", shape })}><canvas use:art={{ kind: "shape", shape, color: "#94938f" }}></canvas></button>{/each}
    </div>
    {#if ui.pen}<button class="quiet strong" aria-pressed={ui.pen.smooth} onclick={() => (ui.pen.smooth = !ui.pen.smooth)}>{ui.pen.smooth ? "Curved between the points" : "Straight between the points"}</button>{/if}
  {:else if tab === "stickers"}
    <div class="grid four">
      {#each Object.keys(STICKERS) as name}<button class="tile sq" title={nice(name)} aria-label={nice(name)} onclick={() => addSticker(name)}><img alt="" use:sticker={name} /></button>{/each}
      {#each stickers as a (a.id)}<button class="tile sq" title={a.title} aria-label={a.title} onclick={() => place(a)}><img loading="lazy" alt="" src="asset/file/{a.id}" /></button>{/each}
    </div>
    <label class="quiet strong" title="Animated (.tgs) and video (.webm) stickers, kept in your library"><Icon name="plus" size={16} />From Telegram<input type="file" accept=".tgs,.webm" multiple hidden onchange={bring} /></label>
  {:else if tab === "effects"}
    <h3>Over the picture</h3>
    <div class="grid two">{#each Object.entries(OVERLAYS) as [overlay, name]}<button class="tile pic" draggable="true" ondragstart={e => carry(e, { kind: "overlay", overlay })} onclick={() => add({ kind: "overlay", overlay })}><canvas use:art={{ kind: "overlay", overlay, color: overlay === "leak" || overlay === "tint" ? "#ff9a3c" : overlay === "border" ? "#ffffff" : "#000000" }}></canvas><small>{name}</small></button>{/each}</div>
    <h3>Sound</h3>
    <div class="grid two"><button class="tile low" onclick={() => sound("")}><Icon name="spark" size={18} />A sound</button><button class="tile low" onclick={() => sound("music")}><Icon name="music" size={18} />Music</button></div>
  {:else if tab === "files"}
    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <div class="drop" class:over={over_} ondragover={e => { e.preventDefault(); over_ = true; }} ondragleave={() => (over_ = false)} ondrop={e => { e.preventDefault(); over_ = false; if (e.dataTransfer.files.length) take(e.dataTransfer.files); }}>
      <div class="two_"><label class="btn small next"><Icon name="plus" size={18} />{bringing ? "Bringing it in" : "Bring in a file"}<input type="file" accept="video/*,audio/*,image/*,.mkv" multiple hidden disabled={!!bringing} onchange={e => { take(e.target.files).then(() => (e.target.value = "")); }} /></label>
        <button class="btn small raised bare" onclick={() => pick(false, place)}>From the library</button></div>
      <div class="grid two">
        {#each files as f (f.name)}
          <button class="tile pic" draggable="true" title={f.name} ondragstart={e => { tlx.carried = f; e.dataTransfer.setData("application/x-import", JSON.stringify(f)); }} ondragend={() => (tlx.carried = null)} onclick={() => addImport(f)} oncontextmenu={e => fileMenu(e, f)}>
            {#if f.kind === "video"}<!-- svelte-ignore a11y_media_has_caption --><video src="{src(f)}#t=0.5" preload="metadata" muted draggable="false"></video>{:else if f.kind === "audio"}<Icon name="music" size={26} />{:else}<img src={src(f)} alt="" loading="lazy" draggable="false" />{/if}
            <small>{f.name}{f.len ? ", " + clock(f.len, 0) : ""}</small></button>
        {/each}
      </div>
      {#if !files.length}<p class="none">Pictures, videos and sounds for this project. Drop them here.</p>{/if}
    </div>
  {:else}
    <h3>Ready made</h3>
    <div class="grid two">{#each Object.keys(TEMPLATES) as name}<button class="tile low" onclick={() => addTemplate(name)}>{name}</button>{/each}</div>
    {#each folders as [folder, list] (folder)}
      <h3>{folder || "Yours"}</h3>
      <div class="grid two">{#each list as f (f.name)}<button class="tile pic" title={f.name} onclick={() => addFavorite(f.name)} oncontextmenu={e => { e.preventDefault(); e.stopPropagation(); menu(e, [["Forget it", () => removeFavorite(f.name)]]); }}>{#if f.preview}<img src="api/favorite/preview?name={encodeURIComponent(f.name)}" alt="" />{:else}<Icon name="layers" size={24} />{/if}<small>{f.name.split("/").at(-1)}</small></button>{/each}</div>
    {:else}<p class="none">Right click a clip, then "Save to the library", and it is here in every project.</p>{/each}
  {/if}
</div>
{#if ["text", "shapes", "effects"].includes(tab)}<p class="hint">Drag one onto the picture, or click to add it at {clock(ax(now), 0)}.</p>{/if}

<style>
  .chips { padding: 2px 8px 6px; gap: 0; } .chips button { padding: 0 11px; }
  .pbox { padding: 4px 8px 10px 12px; }
  .grid { display: grid; gap: 6px; margin: 10px 0; } .two { grid-template-columns: 1fr 1fr; } .three { grid-template-columns: repeat(3, 1fr); } .four { grid-template-columns: repeat(4, 1fr); }
  .tile { position: relative; min-height: 84px; border-radius: 16px; background: var(--page); display: flex; align-items: center; justify-content: center; gap: 9px; font-size: 21px; overflow: hidden; padding: 6px; text-align: center; line-height: 1.15; }
  .tile:hover, .tile.on { background: var(--raised); } .tile.on { box-shadow: inset 0 0 0 2px var(--marigold); }
  .low { min-height: 56px; font: 600 15px var(--ui); } .sq { min-height: 0; aspect-ratio: 1.12; flex-direction: column; gap: 4px; } .sq canvas, .sq img { max-width: 74%; max-height: 74%; object-fit: contain; }
  .pic { aspect-ratio: 16/9; min-height: 0; padding: 0; } .pic canvas, .pic img, .pic video { width: 100%; height: 100%; object-fit: cover; } .pic canvas { background: linear-gradient(135deg, #8a8a8f, #5c5c62); }
  small { font: 500 13.5px var(--ui); color: var(--dim); } .pic small { position: absolute; left: 8px; bottom: 7px; max-width: calc(100% - 16px); padding: 2px 8px; border-radius: 8px; background: #101011cc; color: #f6f5f2; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  h3 { font: 600 15.5px var(--ui); margin: 16px 8px 0; } h3:first-child { margin-top: 6px; }
  .two_ { display: flex; flex-wrap: wrap; gap: 6px; } label { cursor: pointer; }
  .drop { min-height: 100%; border-radius: 16px; } .drop.over { outline: 2px dashed var(--marigold); }
  .hint { color: var(--dim); font-size: 14px; margin: 0; padding: 8px 20px 14px; }
</style>
