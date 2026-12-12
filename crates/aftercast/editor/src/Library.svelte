<script>
  // The asset library: every picture, video, GIF and sound, by branch; in a project, the
  // branches it uses. Online: what the free sources have, picked and downloaded into a branch.
  // Over a card, the asset plays in the card itself; a photo shows whole.
  import { SvelteSet } from "svelte/reactivity";
  import { app, api, fail, toast, start, poll, secs } from "./core.svelte.js";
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
      toast(ids.length === 1 ? "Deleted (a whole file goes to .trash)." : `Deleted ${ids.length} (whole files go to .trash).`);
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
      [ids.length > 1 ? `Delete the ${ids.length} selected` : "Delete", () => remove(ids)]];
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

  /* ---- a card plays what it holds while the pointer is on it ---- */
  let live = $state(null), wait = 0; // the asset id, or online item id, playing
  function enter(id) { clearTimeout(wait); wait = setTimeout(() => (live = id), 150); }
  function leave() { clearTimeout(wait); live = null; }
  function scene(v, a) { // a scene of a film plays its own stretch, over and over
    if (a.start == null) return;
    if (v.currentTime < a.start - 0.2 || v.currentTime >= a.end) v.currentTime = a.start;
  }
  const about = a => [a.caption && a.title, "a" + a.id, a.branch, a.len && secs(a.len), a.w && `${a.w}×${a.h}`,
    a.license || "license unknown", a.author].filter(Boolean).join(" · ");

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
    if ((e.key === "Delete" || e.key === "Backspace") && picked.size && mode === "here") { e.preventDefault(); remove([...picked]); }
    if (e.key === "Escape") picked.clear();
  }
</script>

<svelte:window onkeydown={keys} />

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
            title={about(a)} onpointerenter={() => enter(a.id)} onpointerleave={leave}>
            {#if a.kind === "audio"}
              <div class="thumb sound" class:playing={live === a.id}>{#each bars(a.id) as h}<i style:height="{h}%"></i>{/each}
                {#if live === a.id && editing !== a.id}<audio src="/asset/file/{a.id}" autoplay></audio>{/if}</div>
            {:else}
              <div class="thumb" class:tiles={a.kind === "video" && a.len} style:background-image={a.thumb ? `url(/asset/thumb/${a.id})` : null}>
                {#if live === a.id && editing !== a.id}
                  {#if a.kind === "video"}<video src="/asset/file/{a.id}" muted autoplay playsinline loop={a.start == null}
                      onloadedmetadata={e => scene(e.target, a)} ontimeupdate={e => scene(e.target, a)}></video>
                  {:else}<img class="whole" src="/asset/file/{a.id}" alt="" />{/if}
                {/if}
              </div>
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
            <span class="x" role="presentation" title="Delete" onclick={e => { e.stopPropagation(); remove([a.id]); }}>×</span>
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
            title={[x.item.title, x.item.license, x.item.author].filter(Boolean).join(" · ")}
            onpointerenter={() => enter(x.item.id)} onpointerleave={leave}>
            {#if x.item.preview}<div class="thumb" style:background-image="url({x.item.preview})">
                {#if live === x.item.id}
                  {#if x.item.kind === "video" && playable(x.item.url)}<video src={x.item.url} muted autoplay playsinline loop></video>
                  {:else}<img class="whole" src={x.item.kind === "gif" ? x.item.url : x.item.preview} alt="" />{/if}
                {/if}</div>
            {:else}<div class="thumb sound" class:playing={live === x.item.id}>{#each bars(x.item.id.length * 7) as h}<i style:height="{h}%"></i>{/each}
                {#if live === x.item.id && x.item.kind === "audio"}<audio src={x.item.url} autoplay></audio>{/if}</div>{/if}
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

</section>
