<script>
  // Every picture, video and sound that projects can use: yours by folder, and what the free
  // sources online have. The one chosen is large at the side.
  import { onMount, untrack } from "svelte";
  import { api, pathsOf } from "../lib/api.js";
  import { cap, count } from "../lib/time.js";
  import { fail, say, shell } from "../shell/shell.svelte.js";
  import { read } from "../shell/places.js";
  import Choose from "../ui/Choose.svelte";
  import { can, keyOf, onKey } from "../ui/actions.svelte.js";
  import Icon from "../ui/Icon.svelte";
  import { menu } from "../ui/Menu.svelte";
  import Card from "./Card.svelte";
  import Side from "./Side.svelte";
  import Online from "./Online.svelte";
  import { under, words as hay, stars, tagged } from "./assets.js";
  let { place, on } = $props();

  let all = $state.raw(null), sources = $state.raw([]), online = $state(false), job = $state.raw(null);
  let q = $state(""), meant = $state.raw(null), seeking = $state(false), folder = $state(""), kind = $state(""), picks = $state.raw([]), limit = $state(120);
  let writing = $state(false), chosen = $state.raw([]), into = $state(""), asked = $state(0), files = $state(), box = $state(), scroller = $state(), over = $state(false);

  const NEEDS = /GPU venv/; // seeing pictures is a part of its own, got in Settings
  const DOES = { downloading: "Getting them", probe: "Reading new files", scenes: "Finding the scenes", thumbs: "Making small pictures", vectors: "Looking at what they show", captions: "Writing what they show", "drawing stickers": "Drawing stickers" };
  const load = () => api("/api/assets").then(got => { all = got.assets; sources = got.sources; }, fail);
  // Work on the library goes on by itself too: files put in its folders are taken in.
  let ran = false;
  onMount(() => {
    load();
    let timer, gone = false;
    const look = async () => {
      if (on) try { job = await api("/api/job"); const busy = job.running && job.kind === "assets"; if (ran && !busy) { load(); if (job.error && !NEEDS.test(job.error)) say(job.error, true); } ran = busy; } catch { /* asked again */ }
      if (!gone) timer = setTimeout(look, ran ? 700 : 4000);
    };
    look();
    return () => { gone = true; clearTimeout(timer); };
  });
  const follow = () => { ran = true; };
  let working = $derived(job?.running && job.kind === "assets" ? job : null);
  $effect(() => { const w = read(place).q.q; if (w) untrack(() => { q = w; online = false; }); });

  let folders = $derived.by(() => { // each with how many it holds, those inside it too
    const n = new Map();
    for (const a of all ?? []) { let path = ""; for (const part of a.branch.split("/")) { path = path ? `${path}/${part}` : part; if (path) n.set(path, (n.get(path) ?? 0) + 1); } }
    return n;
  });
  let trail = $derived(folder ? folder.split("/").map((_, i, p) => p.slice(0, i + 1).join("/")) : []);
  const inside = up => [...folders.keys()].filter(f => f.startsWith(up && up + "/") && f.split("/").length === (up ? up.split("/").length : 0) + 1).sort((a, b) => folders.get(b) - folders.get(a));
  let steps = $derived(["", ...trail].map(inside).filter((s, i) => !i || s.length)); // the folders at the top, then those in each one picked
  const called = f => cap(f.split("/").at(-1).replace(/-/g, " "));
  let shown = $derived.by(() => {
    let list = all ?? [];
    if (folder) list = list.filter(a => under(a.branch, folder));
    if (kind) list = list.filter(a => (kind === "stars" ? stars(a) : a.kind === kind));
    if (meant) { const at = new Map(meant.map((id, i) => [id, i])); return list.filter(a => at.has(a.id)).sort((a, b) => at.get(a.id) - at.get(b.id)); }
    const ws = q.toLowerCase().split(/\s+/).filter(Boolean);
    return ws.length ? list.filter(a => ws.every(w => hay(a).includes(w))) : list;
  });
  $effect(() => { shown; untrack(() => { limit = 120; if (scroller) scroller.scrollTop = 0; }); });
  let picked = $derived(picks.map(id => all?.find(a => a.id === id)).filter(Boolean));

  async function meaning(like) { // what they show, not the words
    if (online) return asked++;
    if (!like && !q.trim()) return;
    seeking = true;
    try { meant = (await api("/api/assets/find?" + (like ? `like=${like.id}` : `q=${encodeURIComponent(q.trim())}`))).ids; if (like) q = ""; } catch (e) { NEEDS.test(e.message) ? say("Aftercast cannot see pictures yet. Settings, This computer, gets that part.", true) : fail(e); } finally { seeking = false; }
  }
  function pick(a, e) {
    writing = false;
    if (e.ctrlKey) picks = picks.includes(a.id) ? picks.filter(x => x !== a.id) : [...picks, a.id];
    else if (e.shiftKey && picks.length) { const ids = shown.map(x => x.id), i = ids.indexOf(picks.at(-1)), j = ids.indexOf(a.id); picks = [...new Set([...picks, ...ids.slice(Math.min(i, j), Math.max(i, j) + 1)])]; }
    else picks = picks.length === 1 && picks[0] === a.id ? [] : [a.id];
  }
  async function remove(list) {
    try {
      const { gone } = await api("/api/assets/delete", { ids: list.map(a => a.id) }), set = new Set(gone);
      all = all.filter(a => !set.has(a.id)); picks = [];
      say(list.length > 1 ? `${count(list.length, "file")} moved to the library's .trash folder` : "Moved to the library's .trash folder");
    } catch (e) { fail(e); load(); }
  }
  async function move(list, branch) {
    if (!branch.trim()) return;
    try { await api("/api/assets/move", { ids: list.map(a => a.id), branch }); say(`Kept in ${branch} now`); } catch (e) { fail(e); }
    load();
  }
  async function caption(a, text) {
    writing = false;
    if (text.trim() === (a.caption ?? "")) return;
    try { const got = await api("/api/assets/caption", { id: a.id, caption: text }); all = all.map(x => (x.id === a.id ? { ...x, caption: got.caption } : x)); } catch (e) { fail(e); }
  }
  async function tag(a, n, c) { // its stars and its colour: every project sees them
    try { await api("/api/assets/tag", { ids: [a.id], stars: n, colour: c }); all = all.map(x => (x.id === a.id ? tagged(x, n, c) : x)); } catch (e) { fail(e); }
  }
  const openFile = (a, where) => api("/api/assets/open", { id: a.id, folder: where }).catch(fail);
  // The open projects it can go into.
  let projects = $derived(shell.tabs.filter(t => t.id.startsWith("editor/")).map(t => ({ name: decodeURIComponent(t.id.slice(7)), title: t.title, id: t.id })));
  function use(a, p) { window.editors.get(p.name)?.put($state.snapshot(a)); shell.at = p.id; }

  function onmenu(e, a) {
    if (!picks.includes(a.id)) picks = [a.id];
    const list = picks.map(id => all.find(x => x.id === id)).filter(Boolean), many = list.length > 1;
    menu(e, [...(many ? [] : projects.map(p => [`Use in ${p.title}`, () => use(a, p)])),
      ...(many ? [] : [["Open the file", () => openFile(a)], ["Show it in its folder", () => openFile(a, true)], ...(a.page ? [["Open its page", () => window.open(a.page)]] : []), null]),
      ...(many || a.kind === "audio" ? [] : [["Say what it shows", () => (writing = true), { key: keyOf("file-words") }]]), ...(many || !a.ready ? [] : [["Find others like it", () => meaning(a)]]),
      ["Move to another folder", () => moving(e, list)], ...(!many && a.credit ? [["Copy the credit", () => navigator.clipboard.writeText(a.credit).then(() => say("Copied"), fail)]] : []), null,
      [many ? `Delete these ${list.length}` : "Delete", () => remove(list), { bad: true, key: keyOf("file-remove") }]]);
  }
  const moving = (e, list) => menu(e, ["Keep it in", ...[...folders.keys()].sort().map(f => [f, () => move(list, f), { on: list.length === 1 && list[0].branch === f }])]);

  // Files of this computer: dropped anywhere on the page, or chosen.
  async function bring(list) {
    try { const paths = await pathsOf(list); if (!paths.length) return; const { new: n } = await api("/api/assets/add", { paths, branch: folder || "mine" }); say(`${cap(count(n, "file"))} added to ${called(folder || "mine")}`); follow(); load(); } catch (e) { fail(e); }
  }
  function keys(e) {
    if (!on || online || e.target.closest?.("input, textarea, dialog, .menu")) return;
    if (onKey(e, ["library"])) e.preventDefault();
  }
  onMount(() => can("library", {
    "find-here": () => box.focus(), "file-remove": [() => remove(picked), () => picked.length], "let-go": [() => (picks = []), () => picks.length],
    "file-words": [() => (writing = true), () => picked.length === 1 && picked[0].kind !== "audio"], "choose-all": () => (picks = shown.map(a => a.id)),
  }));
  const more = el => { const io = new IntersectionObserver(s => { if (s[0].isIntersecting) limit += 120; }, { root: scroller, rootMargin: "900px" }); io.observe(el); return () => io.disconnect(); };
  const KINDS = [["", "All kinds"], ["image", "Pictures"], ["video", "Videos"], ["gif", "GIFs"], ["audio", "Sounds"], ["stars", "With stars"]];
</script>

<svelte:window onkeydown={keys} />
<input type="file" multiple class="sr" tabindex="-1" aria-hidden="true" accept="image/*,video/*,audio/*" bind:this={files} onchange={e => { bring(e.target.files); e.target.value = ""; }}>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div class="library" class:over ondragover={e => { if (e.dataTransfer.types.includes("Files")) { e.preventDefault(); over = true; } }} ondragleave={e => { if (e.target === e.currentTarget) over = false; }} ondrop={e => { over = false; if (e.dataTransfer.files.length) { e.preventDefault(); online = false; bring(e.dataTransfer.files); } }}>
  <header>
    <h1>Library</h1>
    <label class="find"><Icon name="search" size={19} /><input bind:this={box} bind:value={q} placeholder={online ? "What are you looking for?" : "A picture, a sound, a feeling"} title={online ? "Enter looks for it" : "Words as you type. Enter finds by what they show"} aria-label="Find" oninput={() => (meant = null)} onkeydown={e => { if (e.key === "Enter") meaning(); else if (e.key === "Escape" && (q || meant)) { e.stopPropagation(); q = ""; meant = null; } }}>
      {#if seeking}<small>Looking</small>{:else if meant}<button class="by" title="Back to all of them" onclick={() => { meant = null; q = ""; }}>By what they show<Icon name="close" size={14} /></button>{/if}</label>
    {#if working}<span class="work"><i style:width="{working.fraction * 100}%"></i><b>{DOES[working.label] ?? "Looking at new files"}</b><button title="Stop" aria-label="Stop" onclick={() => api("/api/stop", {}).catch(fail)}><Icon name="close" size={14} /></button></span>{/if}
    <span class="gap"></span>
    {#if !online}<button class="btn" title="From this computer. You can drop them here too" onclick={() => files.click()}><Icon name="plus" size={18} />Add files</button>{/if}
    <div class="which" role="radiogroup" aria-label="Where"><button role="radio" aria-checked={!online} onclick={() => (online = false)}>Mine{#if all}<small>{all.length.toLocaleString("en-IN")}</small>{/if}</button><button role="radio" aria-checked={online} onclick={() => (online = true)}>Online</button></div>
  </header>
  {#if online}
    <Online {sources} {q} {asked} {all} {folders} {called} bind:chosen bind:into start={folder} onget={follow} busy={!!working} onlook={() => box.focus()} />
  {:else}
    <nav aria-label="Folders"><div class="steps">{#each steps as list, i}<div class="chips strip">
      {#if !i}<button aria-pressed={!folder} onclick={() => (folder = "")}>Everything</button>{/if}
      {#each list as f (f)}<button aria-pressed={trail.includes(f)} title={count(folders.get(f), "file")} onclick={() => (folder = f)}>{called(f)}</button>{/each}
    </div>{/each}</div><Choose label="Which kinds" value={kind} options={KINDS} pick={k => (kind = k)} /></nav>
    <div class="body">
      <div class="wall" bind:this={scroller} oncontextmenu={e => menu(e, [["Add files", () => files.click(), { icon: "plus" }], ["Choose all", () => (picks = shown.map(a => a.id)), { icon: "check" }], ["Look online", () => { online = true; }, { icon: "globe" }]])}>
        {#each shown.slice(0, limit) as a (a.id)}<Card {a} on={picks.includes(a.id)} onclick={e => pick(a, e)} oncontextmenu={e => onmenu(e, a)} ondblclick={() => openFile(a)} />{/each}
        {#if shown.length > limit}{#key limit}<div class="more" {@attach more}></div>{/key}{/if}
        {#if all && !shown.length}<div class="none"><h2>{all.length ? "Nothing like that here" : "Nothing in it yet"}</h2>{#if all.length && q && !meant}<button class="btn raised" onclick={() => meaning()}>Find by what they show</button><button class="btn" onclick={() => { online = true; asked++; }}>Look online</button>{:else if !all.length}<button class="btn next" onclick={() => files.click()}><Icon name="plus" size={18} />Add files</button><button class="btn" onclick={() => (online = true)}>Look online</button>{/if}</div>{/if}
        <span class="rest"></span>
      </div>
      {#if picked.length}<Side {picked} {projects} {use} {called} bind:writing {caption} {remove} onmove={e => moving(e, picked)} open={openFile} {tag} />{/if}
    </div>
  {/if}
</div>

<style>
  .library { height: 100%; display: flex; flex-direction: column; padding: 22px 0 0 32px; position: relative; } .library.over::after { content: ""; position: absolute; inset: 8px; border-radius: 20px; border: 3px solid var(--marigold); pointer-events: none; z-index: 3; }
  header { display: flex; align-items: center; gap: 12px; padding-right: 32px; flex: none; } h1 { font-size: 40px; font-weight: 800; margin-right: 26px; } .gap { flex: 1; }
  .find { display: flex; align-items: center; gap: 12px; height: 48px; width: 460px; min-width: 200px; padding: 0 16px; border-radius: 15px; background: var(--panel); color: var(--dim); cursor: text; } .find:focus-within { box-shadow: inset 0 0 0 2px var(--marigold); } .find input { flex: 1; min-width: 0; border: 0; background: none; outline: 0; font: 500 16px var(--ui); color: var(--text); user-select: text; } .find small { font-size: 14px; }
  .by { display: flex; align-items: center; gap: 6px; min-height: 0; height: 28px; padding: 0 10px; border-radius: 9px; background: var(--hover); color: var(--text); font-size: 13.5px; font-weight: 600; white-space: nowrap; }
  .work { position: relative; overflow: hidden; display: flex; align-items: center; gap: 4px; height: 36px; max-width: 230px; border-radius: 12px; background: var(--panel); padding: 0 4px 0 12px; font-size: 14px; } .work i { position: absolute; left: 0; bottom: 0; height: 3px; background: var(--marigold); transition: width .3s; } .work b { font-weight: 500; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; } .work button { width: 28px; height: 28px; min-height: 0; display: grid; place-items: center; color: var(--dim); flex: none; }
  .which { display: flex; background: var(--panel); border-radius: 15px; padding: 4px; flex: none; } .which button { height: 36px; padding: 0 17px; border-radius: 12px; font-weight: 600; color: var(--dim); display: flex; align-items: center; gap: 8px; } .which small { font-weight: 500; font-size: 14px; } .which [aria-checked="true"] { background: var(--text); color: var(--page); }
  nav { display: flex; align-items: flex-start; gap: 10px; padding: 12px 24px 12px 0; margin-left: -4px; flex: none; } .steps { flex: 1; min-width: 0; display: grid; gap: 4px; }
  .body { flex: 1; min-height: 0; display: flex; gap: 14px; padding-right: 18px; } .wall { flex: 1; min-width: 0; overflow: auto; display: flex; flex-wrap: wrap; align-content: flex-start; gap: 8px; padding: 3px 3px 24px; margin-left: -3px; }
  .rest { flex: 1e6 0 0; } .more { width: 100%; height: 1px; } .none { width: 100%; padding: 12vh 0; display: flex; flex-wrap: wrap; justify-content: center; gap: 10px; } .none h2 { width: 100%; text-align: center; font-size: 26px; margin-bottom: 8px; }
</style>
