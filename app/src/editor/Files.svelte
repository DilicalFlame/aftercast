<script>
  // Everything the film uses: pictures or rows, by name, date, length or use, in folders of
  // your own. Only the rows in sight are drawn.
  import { onMount } from "svelte";
  import Choose from "../ui/Choose.svelte";
  import Icon from "../ui/Icon.svelte";
  import { api, app, clock, fail, toast, ui } from "./core.svelte.js";
  import { addImport, lasts, PAINT, pick, tlx } from "./seq.svelte.js";
  import { faceOf, goTo, keyOf, loadFiles, look, say, setFolders, setPieces, shelf, urlOf } from "./files.svelte.js";
  import { menu } from "./pop.js";
  import { closest, shown } from "./found.js";
  let { place } = $props(); // puts one from the library

  let want = $state({ rows: false, by: "name", folder: "", stars: 0, colour: "", unused: false, ...JSON.parse(localStorage.getItem("files") ?? "{}") }), words = $state("");
  $effect(() => localStorage.setItem("files", JSON.stringify(want)));
  onMount(loadFiles);
  let used = $derived.by(() => { const n = new Map(); for (const c of app.Q?.seq.clips ?? []) n.set(keyOf(c), (n.get(keyOf(c)) ?? 0) + 1); return n; });
  let list = $derived(shown(shelf.files, { ...want, words, used }));
  let picked = $state([]), naming = $state("");

  /* ---- bringing in ---- */
  let bringing = $state(""), over = $state(false);
  async function take(files) {
    for (const f of [...files]) {
      bringing = f.name;
      try {
        const r = await fetch("api/import?name=" + encodeURIComponent(f.name), { method: "POST", headers: { "x-aftercast": "1" }, body: f });
        if (!r.ok) throw new Error(await r.text());
      } catch (e) { fail(e); }
    }
    bringing = ""; await loadFiles();
  }

  /* ---- only what is in sight ---- */
  let W = $state(0), H = $state(0), top = $state(0);
  let across = $derived(want.rows ? 1 : Math.max(2, Math.floor(W / 190))), tall = $derived(want.rows ? 50 : (W / across) * (9 / 16) + 6);
  let first = $derived(Math.max(0, Math.floor(top / tall) - 1)), last = $derived(Math.ceil((top + H) / tall) + 1);

  /* ---- one of them ---- */
  const id = f => f.key + (f.id ?? "");
  const carry = (e, f) => { tlx.carried = f; e.dataTransfer.setData("application/x-import", JSON.stringify(f)); };
  const put = f => addImport(f);
  function press(e, f) { picked = e.ctrlKey || e.metaKey ? closest(picked, id(f)) : [id(f)]; }
  const these = f => { const all = list.filter(x => picked.includes(id(x))); return all.some(x => id(x) === id(f)) ? [...new Set(all.map(x => x.key))] : [f.key]; };
  let scrub = $state(null); // { id, at }: looked through by moving across it
  function across_(e, f) { if (f.kind !== "video" || f.lost) return; const r = e.currentTarget.getBoundingClientRect(), k = Math.max(0, Math.min(1, (e.clientX - r.left) / r.width)); scrub = { id: id(f), at: (f.from ?? 0) + k * ((f.to ?? f.len ?? 1) - (f.from ?? 0)) }; }
  const follow = f => el => { const t = (scrub?.at ?? 0) * (f.reading?.pace ?? 1) + (f.start ?? 0); const go = () => { if (Math.abs(el.currentTime - t) > 0.04) el.currentTime = t; }; if (el.seeking) el.onseeked = go; else go(); };
  function more(e, f) {
    e.preventDefault(); e.stopPropagation(); if (!picked.includes(id(f))) picked = [id(f)];
    const keys = these(f), at = { ...e, type: "contextmenu", clientX: e.clientX, clientY: e.clientY };
    if (f.from != null) return menu(e, [["Put it at the playhead", () => put(f)], ["Open it", () => look(f)], ["Give it another name", () => (naming = id(f))], "-", ["Remove the piece", () => setPieces(f.key, shelf.files.find(x => x.key === f.key).pieces.filter(p => p.id !== f.id))]]);
    menu(e, [
      ["Put it at the playhead", () => put(f)], ["Open it", () => look(f)], "-",
      [`Stars: ${f.stars || "none"}`, () => menu(at, [0, 1, 2, 3, 4, 5].map(n => [n ? "★".repeat(n) : "None", () => say(keys, { stars: n || null }), null, f.stars === n]))],
      [`Colour: ${f.colour || "none"}`, () => menu(at, ["", ...Object.keys(PAINT)].map(c => [c ? c[0].toUpperCase() + c.slice(1) : "None", () => say(keys, { colour: c || null }), null, f.colour === c]))],
      [f.note ? "Change the note" : "Write a note", () => (naming = "note " + id(f))],
      ["Into a folder", () => menu(at, [...shelf.folders.map(d => [d, () => say(keys, { folder: d }), null, f.folder === d]), f.folder && ["In no folder", () => say(keys, { folder: null })], "-", ["A new folder", () => { let d = "New folder", n = 1; while (shelf.folders.includes(d)) d = `New folder ${++n}`; setFolders([...shelf.folders, d]).then(() => say(keys, { folder: d })).then(() => (naming = "folder " + d)); }]])],
      ["Read it as", () => (ui.reading = f.key)], "-",
      f.file?.startsWith("imports/") && ["Keep it in the library, for every project", () => api("api/import/keep", { name: f.name }).then(() => toast("In your library, under favorites."), fail)],
      f.file?.startsWith("imports/") && ["Remove it from the project", () => api("api/import/remove", { name: f.name }).then(loadFiles, fail)],
    ]);
  }
  const folderMenu = (e, d) => { e.preventDefault(); menu(e, [["Give it another name", () => (naming = "folder " + d)], ["Remove the folder", () => { want.folder = ""; setFolders(shelf.folders.filter(x => x !== d)); }]]); };
  const named = (d, to) => { naming = ""; to = to.trim(); if (to && to !== d) { if (want.folder === d) want.folder = to; setFolders(shelf.folders.map(x => (x === d ? to : x)), [d, to]); } };
  const only = e => menu(e, [["Not used yet", () => (want.unused = !want.unused), null, want.unused], "-", ...[0, 1, 2, 3, 4, 5].map(n => [n ? `${"★".repeat(n)} or more` : "Any stars", () => (want.stars = n), null, want.stars === n]), "-", ...["", ...Object.keys(PAINT)].map(c => [c ? c[0].toUpperCase() + c.slice(1) : "Any colour", () => (want.colour = c), null, want.colour === c])], { under: e.currentTarget });
  const keep = el => { el.focus(); el.select(); };
</script>

{#snippet edits(value, done)}<input class="txt name" aria-label="Its name" {value} use:keep onclick={e => e.stopPropagation()} onpointerdown={e => e.stopPropagation()} onblur={e => done(e.target.value)} onkeydown={e => { e.stopPropagation(); if (e.key === "Enter") e.target.blur(); if (e.key === "Escape") { e.target.value = value; e.target.blur(); } }}>{/snippet}

<div class="bar">
  <label class="tool in" title={bringing ? "Bringing in " + bringing : "Bring in a file. Or drop it below"} aria-label="Bring in a file"><Icon name="plus" size={20} /><input type="file" accept="video/*,audio/*,image/*,.mkv" multiple hidden disabled={!!bringing} onchange={e => { take(e.target.files).then(() => (e.target.value = "")); }} /></label>
  <button class="tool" title="From the library" aria-label="From the library" onclick={() => pick(false, place)}><Icon name="book" size={18} /></button>
  <label class="seek"><Icon name="search" size={16} /><input type="text" placeholder="Search" aria-label="Search the files" bind:value={words}></label>
  <Choose label="In what order" value={want.by} options={[["name", "By name"], ["date", "Newest"], ["length", "Longest"], ["use", "Most used"]]} pick={v => (want.by = v)} />
  <button class="tool" aria-pressed={want.unused || !!want.stars || !!want.colour} title="Only some of them" aria-label="Only some of them" onclick={only}><Icon name="filter" size={18} /></button>
  <button class="tool" title={want.rows ? "As pictures" : "As rows"} aria-label={want.rows ? "As pictures" : "As rows"} onclick={() => (want.rows = !want.rows)}><Icon name={want.rows ? "pic" : "list"} size={18} /></button>
</div>
{#if shelf.folders.length}<div class="chips strip folders"><button aria-pressed={!want.folder} onclick={() => (want.folder = "")}>All</button>{#each shelf.folders as d (d)}{#if naming === "folder " + d}{@render edits(d, v => named(d, v))}{:else}<button aria-pressed={want.folder === d} title={d} onclick={() => (want.folder = d)} ondblclick={() => (naming = "folder " + d)} oncontextmenu={e => folderMenu(e, d)} ondragover={e => e.preventDefault()} ondrop={e => { e.preventDefault(); const it = e.dataTransfer.getData("application/x-import"); if (it) { const f = JSON.parse(it); say(these(f), { folder: d }); } }}>{d}</button>{/if}{/each}</div>{/if}
<!-- svelte-ignore a11y_no_static_element_interactions -->
<div class="all" class:over bind:clientWidth={W} bind:clientHeight={H} onscroll={e => (top = e.currentTarget.scrollTop)} ondragover={e => { if (e.dataTransfer.types.includes("Files")) { e.preventDefault(); over = true; } }} ondragleave={() => (over = false)} ondrop={e => { over = false; if (e.dataTransfer.files.length) { e.preventDefault(); take(e.dataTransfer.files); } }}>
  <div style:height="{Math.ceil(list.length / across) * tall}px">
    {#each list.slice(first * across, last * across) as f, i (id(f))}
      {@const n = first * across + i}
      {@const uses = f.from == null ? used.get(f.key) ?? 0 : 0}
      <div class="one" class:row={want.rows} class:on={picked.includes(id(f))} class:piece={f.from != null} class:lost={f.lost} style:left="{((n % across) / across) * 100}%" style:top="{Math.floor(n / across) * tall}px" style:width="calc({100 / across}% - 6px)" style:height="{tall - 6}px"
        title="{f.words || f.name}{f.note ? "\n" + f.note : ""}{f.lost ? "\nIt is not where it was" : "\nDouble click to look at it, drag it onto the timeline"}" role="button" tabindex="0" draggable={!naming && !f.lost}
        onclick={e => press(e, f)} ondblclick={() => !f.lost && look(f)} onkeydown={e => { if (e.key === "Enter") look(f); }} oncontextmenu={e => more(e, f)} onpointermove={e => across_(e, f)} onpointerleave={() => (scrub = null)}
        ondragstart={e => carry(e, f)} ondragend={() => (tlx.carried = null)}>
        <span class="face">{#if f.kind === "audio"}<Icon name="music" size={want.rows ? 18 : 26} />{:else if f.lost}<Icon name="warn" size={22} />{:else}<img src={faceOf(f, f.from != null ? f.from * (f.reading?.pace ?? 1) : f.start ?? undefined)} alt="" draggable="false" loading="lazy">{#if scrub?.id === id(f)}<!-- svelte-ignore a11y_media_has_caption --><video src={urlOf(f)} muted preload="auto" {@attach follow(f)}></video><i class="line" style:left="{((scrub.at - (f.from ?? 0)) / ((f.to ?? f.len ?? 1) - (f.from ?? 0))) * 100}%"></i>{/if}{/if}</span>
        {#if naming === id(f)}{@render edits(f.words, v => { naming = ""; if (v.trim()) setPieces(f.key, shelf.files.find(x => x.key === f.key).pieces.map(p => (p.id === f.id ? { ...p, words: v.trim() } : p))); })}
        {:else if naming === "note " + id(f)}{@render edits(f.note, v => { naming = ""; say(f.key, { note: v.trim() || null }); })}
        {:else}<span class="what">{#if f.from != null}<Icon name="cut" size={13} />{/if}{f.words || f.name}</span>{/if}
        <small>{#if f.stars}<b>{"★".repeat(f.stars)}</b>{/if}{f.kind === "image" ? "" : clock(f.len == null ? 0 : lasts(f), 0)}</small>
        {#if f.colour && f.from == null}<i class="colour" style:background={PAINT[f.colour]}></i>{/if}
        {#if uses}<button class="used" title="Used {uses === 1 ? "once" : uses + " times"}. Press to go there" aria-label="Go to where it is used" onclick={e => { e.stopPropagation(); goTo(f); }}></button>{/if}
        <button class="plus" title="Put it at the playhead" aria-label="Put it at the playhead" onclick={e => { e.stopPropagation(); put(f); }}><Icon name="plus" size={16} /></button>
      </div>
    {/each}
  </div>
  {#if !list.length}<p class="none">{shelf.files.length ? "None of your files is like that." : "Pictures, videos and sounds for this project. Drop them here."}</p>{/if}
</div>

<style>
  .in { cursor: pointer; background: var(--marigold); color: var(--on-marigold); margin-right: 2px; } .in:hover { background: var(--marigold-ring); color: var(--on-marigold); }
  .bar { display: flex; align-items: center; gap: 2px; padding: 2px 8px 0 12px; } .seek { flex: 1; min-width: 60px; height: 36px; display: flex; align-items: center; gap: 8px; padding: 0 12px; border-radius: 12px; background: var(--raised); color: var(--dim); } .seek input { flex: 1; min-width: 0; border: 0; background: none; outline: none; color: var(--text); font-size: 15px; } .seek:focus-within { outline: 2px solid var(--marigold); }
  .tool[aria-pressed="true"] { color: var(--marigold-text); }
  .folders { padding: 6px 8px 0; } .folders button { max-width: 160px; overflow: hidden; text-overflow: ellipsis; } .name { height: 32px; min-width: 0; width: 140px; }
  .all { position: relative; flex: 1; min-height: 0; overflow-y: auto; margin: 8px 4px 8px 12px; border-radius: 14px; } .all.over { outline: 2px dashed var(--marigold); } .all > div { position: relative; }
  .one { position: absolute; border-radius: 14px; overflow: hidden; background: var(--page); cursor: default; } .one:hover { background: var(--raised); } .one.on::after { content: ""; position: absolute; inset: 0; border: 2px solid var(--marigold); border-radius: inherit; pointer-events: none; }
  .face { position: absolute; inset: 0; display: grid; place-items: center; color: var(--dim); } .face img, .face video { position: absolute; inset: 0; width: 100%; height: 100%; object-fit: cover; } .line { position: absolute; top: 0; bottom: 0; width: 2px; background: var(--marigold); }
  .what { position: absolute; left: 7px; bottom: 6px; max-width: calc(100% - 64px); padding: 1px 8px; border-radius: 8px; background: #101011cc; color: #f6f5f2; font: 500 13px/20px var(--ui); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; } .what :global(svg) { display: inline; vertical-align: -2px; margin-right: 4px; }
  small { position: absolute; right: 7px; bottom: 6px; padding: 1px 6px; border-radius: 8px; background: #101011cc; color: #f6f5f2; font: 500 12.5px/20px var(--ui); } small:empty { display: none; } small b { color: var(--marigold); font-weight: 400; margin-right: 4px; letter-spacing: -1px; }
  .colour { position: absolute; left: 0; top: 0; bottom: 0; width: 4px; } .one .name { position: absolute; left: 6px; bottom: 5px; width: calc(100% - 12px); z-index: 2; }
  .used { position: absolute; left: 8px; top: 6px; width: 22px; height: 22px; display: grid; place-items: center; } .used::before { content: ""; width: 9px; height: 9px; border-radius: 50%; background: var(--marigold); box-shadow: 0 0 0 2px #101011cc; }
  .plus { position: absolute; right: 7px; top: 6px; width: 26px; height: 26px; border-radius: 9px; background: #101011cc; color: #f6f5f2; display: grid; place-items: center; opacity: 0; } .one:hover .plus, .plus:focus-visible { opacity: 1; }
  .row { display: flex; align-items: center; } .row .face { position: relative; inset: auto; width: 74px; height: 100%; flex: none; overflow: hidden; } .row .what { position: static; flex: 1; max-width: none; background: none; color: var(--text); font-size: 15px; padding: 0 10px; } .row small { position: static; background: none; color: var(--dim); font-size: 13.5px; margin-right: 74px; } .row .used { left: auto; right: 42px; top: 11px; } .row .plus { top: 9px; background: none; color: var(--dim); } .row .name { position: static; flex: 1; margin: 0 8px; } .row .used::before { box-shadow: none; }
  .row.piece { margin-left: 22px; width: calc(100% - 28px) !important; } .lost { opacity: .55; }
  .none { color: var(--dim); padding: 12px 8px; }
</style>
