<script>
  // The asset library: every picture, video, GIF and sound, by branch; in a project, the
  // branches it uses. Online: what the free sources have, picked and downloaded into a branch.
  // Over a card, the asset itself plays in a card that follows the pointer.
  import { SvelteSet } from "svelte/reactivity";
  import { app, api, fail, toast, start, poll, secs } from "./core.svelte.js";
  import { menu } from "./pop.js";
  import { lib } from "./library.js";

  let { project = false } = $props();

  let L = $state.raw(null); // what the server sent: assets, project branches, sources
  let mode = $state("here"); // here, online
  let words = $state(""), byMeaning = $state.raw(null), seeking = $state(false);
  let kind = $state(""), branch = $state(""), onlyMine = $state(true);
  let limit = $state(240);
  const picked = new SvelteSet(); // cards selected here
  const opened = new SvelteSet(); // branches unfolded in the tree

  async function reload() { try { L = await api("/api/assets"); } catch (e) { fail(e); } }
  reload();
  // The library's folders are watched by the server: a job it starts by itself shows too.
  $effect(() => { poll(); const t = setInterval(poll, 5000); return () => clearInterval(t); });
  // A library job ended (a download, new files made findable): read the library again.
  let was = false;
  $effect(() => { const on = !!app.job?.running && app.job.kind === "assets"; if (was && !on) reload(); was = on; });

  let mine = $derived(L?.project ?? []);
  const under = (b, root) => b === root || b.startsWith(root + "/");
  const hay = a => (a._hay ??= [a.title, a.caption, a.branch, a.tags, a.kind, a.source].join(" ").toLowerCase());
  let shown = $derived.by(() => {
    if (!L) return [];
    let list = L.assets;
    if (project && onlyMine && mine.length) list = list.filter(a => mine.some(m => under(a.branch, m)));
    if (branch) list = list.filter(a => under(a.branch, branch));
    if (kind) list = list.filter(a => a.kind === kind);
    if (byMeaning) { const at = new Map(byMeaning.map((id, i) => [id, i])); return list.filter(a => at.has(a.id)).sort((a, b) => at.get(a.id) - at.get(b.id)); }
    const ws = words.toLowerCase().split(/\s+/).filter(Boolean);
    return ws.length ? list.filter(a => ws.every(w => hay(a).includes(w))) : list;
  });
  $effect(() => { shown; limit = 240; });

  // The tree of branches, with how many assets each holds.
  let tree = $derived.by(() => {
    const root = { path: "", name: "All", n: 0, kids: new Map() };
    for (const a of L?.assets ?? []) {
      root.n++; let node = root, path = "";
      for (const part of (a.branch || "(top)").split("/")) {
        path = path ? path + "/" + part : part;
        if (!node.kids.has(part)) node.kids.set(part, { path, name: part, n: 0, kids: new Map() });
        node = node.kids.get(part); node.n++;
      }
    }
    return root;
  });
  const isMine = path => mine.some(m => under(path, m));
  async function toggleMine(path) {
    const next = isMine(path) ? mine.filter(m => !under(m, path) && !under(path, m)) : [...mine.filter(m => !under(m, path)), path];
    try { L = { ...L, project: (await api("/api/assets/branches", { branches: next })).project }; } catch (e) { fail(e); }
  }

  async function meaning() {
    const q = words.trim(); if (!q) return (byMeaning = null);
    seeking = true;
    try { byMeaning = (await api("/api/assets/find?q=" + encodeURIComponent(q))).ids; } catch (e) { fail(e); } finally { seeking = false; }
  }

  async function remove(ids) {
    try {
      const { gone } = await api("/api/assets/delete", { ids });
      const set = new Set(gone); L = { ...L, assets: L.assets.filter(a => !set.has(a.id)) };
      for (const id of ids) picked.delete(id);
      toast(gone.length === 1 ? "Deleted." : `Deleted ${gone.length}.`);
    } catch (e) { fail(e); }
  }
  // A description written by hand: Enter keeps it, Escape leaves it as it was.
  let editing = $state(0);
  async function saveCaption(a, text) {
    editing = 0;
    if (text.trim() === (a.caption ?? "").trim()) return;
    try {
      const { caption } = await api("/api/assets/caption", { id: a.id, caption: text });
      L = { ...L, assets: L.assets.map(x => (x.id === a.id ? { ...x, caption, _hay: undefined } : x)) };
      toast("Description kept.");
    } catch (e) { fail(e); }
  }
  function captionKeys(a, e) {
    if (e.key === "Enter") { e.preventDefault(); e.target.blur(); }
    if (e.key === "Escape") { e.stopPropagation(); e.target.value = a.caption ?? ""; editing = 0; }
  }
  const focus = el => { el.focus(); el.select(); };

  function askRemove(ids, e) {
    const one = ids.length === 1 && L.assets.find(a => a.id === ids[0]);
    const what = one ? (one.start != null ? `this scene (the film stays)` : `a${one.id} and its file`) : `${ids.length} assets and their files`;
    menu(e, [[`Delete ${what}`, () => remove(ids)], ["Keep", () => {}]]);
  }

  // Right click on a card (menus.js asks here).
  lib.menu = t => {
    const el = t.closest("[data-asset]"); if (!el) return null;
    const id = +el.dataset.asset, a = L.assets.find(x => x.id === id); if (!a) return null;
    const copy = text => navigator.clipboard.writeText(text).then(() => toast("Copied."), fail);
    const ids = picked.has(id) && picked.size > 1 ? [...picked] : [id];
    return [["Open the file", () => open("/asset/file/" + id)], a.page && ["Open its page", () => open(a.page)], "-",
      a.kind !== "audio" && ["Edit the description", () => (editing = id)],
      ["Copy its name", () => copy("a" + id)], a.credit && ["Copy the credit", () => copy(a.credit)],
      ["Show only its branch", () => (branch = a.branch)], "-",
      [ids.length > 1 ? `Delete the ${ids.length} selected` : "Delete", () => askRemove(ids, lib.at)]];
  };

  /* ---- online ---- */
  let on = $state({ source: "wikimedia-videos", q: "", page: 1, busy: false, items: [], folder: "", more: true });
  const chosen = new SvelteSet(); // ids picked to download
  let into = $state(""); // the branch they go to
  let src = $derived(L?.sources.find(s => s.id === on.source));
  async function search(more) {
    if (!on.q.trim() || on.busy) return;
    on.busy = true; const page = more ? on.page + 1 : 1;
    try {
      const got = await api(`/api/assets/online?source=${on.source}&q=${encodeURIComponent(on.q.trim())}&page=${page}`);
      on.items = more ? [...on.items, ...got.items] : got.items; on.page = page; on.more = got.items.length > 0;
      if (!more) { chosen.clear(); if (!into) into = branch || got.folder; }
    } catch (e) { fail(e); } finally { on.busy = false; }
  }
  function download() {
    const b = into.trim(); if (!b) return toast("Name the branch they go to, like diaries/time.", true);
    const items = on.items.filter(x => chosen.has(x.item.id)).map(x => ({ branch: b, item: x.item }));
    start("/api/assets/download", { source: on.source, items });
    for (const x of on.items) if (chosen.has(x.item.id)) x.have = true;
    chosen.clear(); on.items = [...on.items];
  }
  const playable = url => /\.(webm|mp4|ogv|mov)(\?|#|$)/i.test(url || "");

  /* ---- the card that follows the pointer ---- */
  let hov = $state.raw(null); // { a } here, { o } online
  let card = $state(), px = 0, py = 0, cx = 0, cy = 0, raf = 0, wait = 0, tilt = 0;
  function enter(h, e) {
    clearTimeout(wait);
    wait = setTimeout(() => { if (!hov) { cx = px = e.clientX; cy = py = e.clientY; } hov = h; if (!raf) raf = requestAnimationFrame(follow); }, hov ? 0 : 90);
  }
  function leave() { clearTimeout(wait); wait = setTimeout(() => (hov = null), 60); }
  function follow() {
    raf = 0; if (!hov) return;
    if (!card) { raf = requestAnimationFrame(follow); return; }
    cx += (px - cx) * 0.2; cy += (py - cy) * 0.2;
    tilt += (Math.max(-7, Math.min(7, (px - cx) * 0.06)) - tilt) * 0.2;
    const w = card.offsetWidth, h = card.offsetHeight, gap = 26;
    const x = cx + gap + w > innerWidth - 8 ? cx - gap - w : cx + gap;
    const y = Math.max(8, Math.min(innerHeight - h - 8, cy - h / 2));
    card.style.transform = `translate3d(${x}px, ${y}px, 0) rotate(${tilt}deg)`;
    card.style.visibility = "visible";
    raf = requestAnimationFrame(follow);
  }
  function scene(v, a) { // a scene of a film plays its own stretch, over and over
    if (a.start == null) return;
    if (v.currentTime < a.start - 0.2 || v.currentTime >= a.end) v.currentTime = a.start;
  }
  let ar = $derived.by(() => { // the card's shape
    const a = hov?.a; if (!a || a.kind === "audio") return null;
    return a.w && a.h ? Math.max(0.5, Math.min(2.2, a.w / a.h)) : 16 / 9;
  });

  // Cards come in as the list is scrolled.
  function more(el) {
    const io = new IntersectionObserver(es => { if (es[0].isIntersecting) limit += 240; }, { rootMargin: "600px" });
    io.observe(el); return { destroy: () => io.disconnect() };
  }
  const bars = id => Array.from({ length: 28 }, (_, i) => 20 + ((Math.sin(id * 12.9898 + i * 78.233) * 43758.5453) % 1 + 1) % 1 * 80);
  const KINDS = [["", "All"], ["video", "Videos"], ["image", "Pictures"], ["gif", "GIFs"], ["audio", "Sounds"]];
  function clickCard(a, e) {
    if (e.ctrlKey || e.metaKey || e.shiftKey) { picked.has(a.id) ? picked.delete(a.id) : picked.add(a.id); return; }
    const only = picked.size === 1 && picked.has(a.id); picked.clear(); if (!only) picked.add(a.id);
  }
  function keys(e) {
    if (e.target.closest("input, textarea")) return;
    if ((e.key === "Delete" || e.key === "Backspace") && picked.size && mode === "here") { e.preventDefault(); askRemove([...picked], { clientX: innerWidth / 2 - 120, clientY: innerHeight / 3 }); }
    if (e.key === "Escape") picked.clear();
  }
</script>

<svelte:window onpointermove={e => { px = e.clientX; py = e.clientY; lib.at = { clientX: px, clientY: py }; }} onkeydown={keys} />

{#snippet node(n, depth)}
  {@const kids = [...n.kids.values()].sort((a, b) => a.name.localeCompare(b.name))}
  <div class="bnode" style:--d={depth} aria-current={branch === n.path} class:mine={project && n.path && isMine(n.path)}>
    {#if kids.length}<button class="fold" aria-label={opened.has(n.path) ? "Fold" : "Unfold"} onclick={() => (opened.has(n.path) ? opened.delete(n.path) : opened.add(n.path))}>{opened.has(n.path) || !n.path ? "▾" : "▸"}</button>{:else}<i></i>{/if}
    {#if project && n.path}<input type="checkbox" title="Use this branch in the project" checked={isMine(n.path)} onchange={() => toggleMine(n.path)} />{/if}
    <button class="bname" onclick={() => (branch = branch === n.path ? "" : n.path)}><span>{n.name}</span><small>{n.n}</small></button>
  </div>
  {#if !n.path || opened.has(n.path)}{#each kids as k (k.path)}{@render node(k, depth + 1)}{/each}{/if}
{/snippet}

<section id="library" class:project>
  <aside class="btree">
    <div class="bhead">
      <b>Branches</b>
      {#if project}<button class="tx" aria-pressed={onlyMine} title="Show only the branches this project uses" onclick={() => (onlyMine = !onlyMine)}>This project{#if mine.length}<small> {mine.length}</small>{/if}</button>{/if}
    </div>
    <div class="bscroll">{#if L}{@render node(tree, 0)}{/if}</div>
    {#if project}<p class="bnote">{mine.length ? "The ticked branches are this project's: aftercast assets find --project looks only there." : "Tick the branches this project may use."}</p>{/if}
  </aside>

  <div class="lmain">
    <div class="lbar">
      <div class="seg" role="tablist">
        <button role="tab" aria-selected={mode === "here"} onclick={() => (mode = "here")}>Library</button>
        <button role="tab" aria-selected={mode === "online"} onclick={() => (mode = "online")}>Online</button>
      </div>
      {#if mode === "here"}
        <input type="text" class="grow" placeholder="Find: words as you type, Enter for what it shows" aria-label="Find assets"
          bind:value={words} oninput={() => (byMeaning = null)} onkeydown={e => e.key === "Enter" && meaning()} />
        {#if byMeaning}<button class="tx" aria-pressed="true" title="Back to words" onclick={() => (byMeaning = null)}>By meaning ×</button>{/if}
        {#if seeking}<small class="busy">reading…</small>{/if}
        <div class="kinds">{#each KINDS as [k, name]}<button class="tx" aria-pressed={kind === k} onclick={() => (kind = k)}>{name}</button>{/each}</div>
        <small class="mono count">{shown.length}{branch ? " in " + branch : ""}</small>
      {:else}
        <select bind:value={on.source} aria-label="Source" onchange={() => { on.items = []; chosen.clear(); }}>
          {#each L?.sources ?? [] as s}<option value={s.id} disabled={s.needs_key && !s.has_key}>{s.id}{s.needs_key && !s.has_key ? " (needs a key)" : ""}</option>{/each}
        </select>
        <input type="text" class="grow" placeholder={src?.help ?? "What to look for"} aria-label="Look for" bind:value={on.q} onkeydown={e => e.key === "Enter" && search()} />
        <button class="btn" disabled={on.busy || !on.q.trim()} onclick={() => search()}>{on.busy ? "Looking…" : "Search"}</button>
        <span class="sep"></span>
        <input type="text" class="into" placeholder="into branch" aria-label="Branch to download into" list="branches" bind:value={into} />
        <datalist id="branches">{#each [...new Set(L?.assets.map(a => a.branch))] as b}<option value={b}></option>{/each}</datalist>
        <button class="btn primary" disabled={!chosen.size || app.job?.running} onclick={download}>Download {chosen.size || ""}</button>
      {/if}
    </div>

    {#if mode === "here"}
      <div class="lgrid">
        {#each shown.slice(0, limit) as a (a.id)}
          <button class="acard" data-asset={a.id} class:on={picked.has(a.id)} onclick={e => clickCard(a, e)} ondblclick={() => open("/asset/file/" + a.id)}
            onpointerenter={e => enter({ a }, e)} onpointerleave={leave}>
            {#if a.kind === "audio"}
              <div class="thumb sound">{#each bars(a.id) as h}<i style:height="{h}%"></i>{/each}</div>
            {:else}
              <div class="thumb" class:tiles={a.kind === "video" && a.len} style:background-image={a.thumb ? `url(/asset/thumb/${a.id})` : null}></div>
            {/if}
            {#if editing === a.id}
              <!-- svelte-ignore a11y_click_events_have_key_events -->
              <textarea class="what edit" rows="3" aria-label="Description" use:focus value={a.caption ?? ""}
                onclick={e => e.stopPropagation()} ondblclick={e => e.stopPropagation()} onkeydown={e => captionKeys(a, e)}
                onblur={e => editing === a.id && saveCaption(a, e.target.value)}></textarea>
            {:else}
              <span class="what">{a.caption || a.title || "a" + a.id}</span>
            {/if}
            <small><i class="k {a.kind}"></i>{a.kind}{a.len ? " · " + secs(a.len) : ""}{a.free ? "" : " · credit"}</small>
            <!-- svelte-ignore a11y_click_events_have_key_events -->
            <span class="x" role="presentation" title="Delete" onclick={e => { e.stopPropagation(); askRemove([a.id], e); }}>×</span>
            {#if a.kind !== "audio"}
              <!-- svelte-ignore a11y_click_events_have_key_events -->
              <span class="x pen" role="presentation" title="Edit the description" onclick={e => { e.stopPropagation(); editing = a.id; }}>✎</span>
            {/if}
          </button>
        {:else}
          <div class="empty">{L ? (project && onlyMine && !mine.length ? "Tick branches on the left to use them in this project." : "Nothing here.") : "Reading the library…"}</div>
        {/each}
        {#if shown.length > limit}<div use:more class="sentinel"></div>{/if}
      </div>
    {:else}
      <div class="lgrid">
        {#each on.items as x (x.item.id)}
          <button class="acard" class:on={chosen.has(x.item.id)} class:have={x.have} disabled={x.have}
            onclick={() => (chosen.has(x.item.id) ? chosen.delete(x.item.id) : chosen.add(x.item.id))}
            onpointerenter={e => enter({ o: x.item }, e)} onpointerleave={leave}>
            {#if x.item.preview}<div class="thumb" style:background-image="url({x.item.preview})"></div>
            {:else}<div class="thumb sound">{#each bars(x.item.id.length * 7) as h}<i style:height="{h}%"></i>{/each}</div>{/if}
            <span class="what">{x.item.title || x.item.id}</span>
            <small><i class="k {x.item.kind}"></i>{x.have ? "in the library" : x.item.license}</small>
          </button>
        {:else}
          <div class="empty">{on.busy ? "Looking…" : "Search a source, pick what you want, download it into a branch. It is made findable by itself."}</div>
        {/each}
        {#if on.items.length && on.more}<button class="tx moreon" disabled={on.busy} onclick={() => search(true)}>More</button>{/if}
      </div>
    {/if}
  </div>

  {#if hov && !editing}
    {@const { a, o } = hov}
    <div class="hovercard" bind:this={card} style:--ar={ar ?? "auto"} class:sound={a?.kind === "audio" || o?.kind === "audio"}>
      <div class="media">
        {#if a}
          {#if a.kind === "video"}<video src="/asset/file/{a.id}" muted autoplay playsinline loop={a.start == null}
              onloadedmetadata={e => scene(e.target, a)} ontimeupdate={e => scene(e.target, a)}></video>
          {:else if a.kind === "audio"}<audio src="/asset/file/{a.id}" autoplay></audio><div class="wave">{#each bars(a.id) as h}<i style:height="{h}%"></i>{/each}</div>
          {:else}<img src="/asset/file/{a.id}" alt="" />{/if}
        {:else if o.kind === "audio"}<audio src={o.url} autoplay></audio><div class="wave">{#each bars(o.id.length * 7) as h}<i style:height="{h}%"></i>{/each}</div>
        {:else if o.kind === "video" && playable(o.url)}<video src={o.url} poster={o.preview} muted autoplay playsinline loop></video>
        {:else}<img src={o.kind === "gif" ? o.url : o.preview} alt="" />{/if}
      </div>
      <div class="about">
        <b>{a ? a.caption || a.title || "a" + a.id : o.title || o.id}</b>
        {#if a?.caption && a.title}<span>{a.title}</span>{/if}
        <small class="mono">{#if a}a{a.id} · {a.branch}{a.len ? " · " + secs(a.len) : ""}{a.w ? ` · ${a.w}×${a.h}` : ""}{:else}{o.kind}{/if}</small>
        <small>{(a ? a.license : o.license) || "license unknown"}{(a?.author || o?.author) ? " · " + (a?.author || o?.author) : ""}</small>
      </div>
    </div>
  {/if}
</section>
