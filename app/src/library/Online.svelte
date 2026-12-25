<script>
  // What the free sources have: chosen, given a folder, and brought in with their credits.
  import { untrack } from "svelte";
  import { api } from "../lib/api.js";
  import { count } from "../lib/time.js";
  import { fail, go, say } from "../shell/shell.svelte.js";
  import Icon from "../ui/Icon.svelte";
  import Ring from "../ui/Ring.svelte";
  import Card from "./Card.svelte";
  import { free, terms } from "./assets.js";
  let { sources, q, asked, all, folders, called, chosen = $bindable(), into = $bindable(), start, onget, busy, onlook } = $props();
  const NAMES = { "openverse-images": ["Openverse", "photos"], "openverse-audio": ["Openverse", "sounds"], "nasa-images": ["NASA", "photos"], "nasa-videos": ["NASA", "videos"], "archive-films": ["Old films"], "wikimedia-videos": ["Wikimedia", "videos"], "wikimedia-gifs": ["Wikimedia", "GIFs"], freesound: ["Freesound"], "pixabay-images": ["Pixabay"] };
  let source = $state("openverse-images"), items = $state.raw(null), page = 1, looking = $state(false), last = $state(false), turn = 0;
  async function look(more) {
    if (!q.trim()) return onlook();
    const me = ++turn; looking = true; if (!more) { items = []; last = false; }
    try {
      page = more ? page + 1 : 1;
      const got = await api(`/api/assets/online?source=${source}&q=${encodeURIComponent(q.trim())}&page=${page}`);
      if (me !== turn) return;
      items = more ? [...items, ...got.items.filter(x => !items.some(y => y.item.id === x.item.id))] : got.items; last = !got.items.length;
      if (!more && !into) into = start || got.folder;
    } catch (e) { if (me === turn) { fail(e); last = true; } } finally { if (me === turn) looking = false; }
  }
  // svelte-ignore state_referenced_locally
  let did = asked;
  $effect(() => { if (asked !== did) { did = asked; untrack(() => look()); } });
  const swap = s => { if (s.needs_key && !s.has_key) return go(`settings/keys/${s.id.split("-")[0]}`); source = s.id; chosen = []; items = null; if (q.trim()) look(); };
  const playable = u => /\.(webm|mp4|ogv|mov|mp3|ogg|wav|gif)(\?|$)/i.test(u ?? "");
  const card = i => ({ id: i.id, kind: i.kind, title: i.title, caption: null });
  const pick = x => { chosen = chosen.some(c => c.item.id === x.item.id) ? chosen.filter(c => c.item.id !== x.item.id) : [...chosen, x]; };
  async function get() {
    const branch = into.trim(); if (!branch) return say("Give the folder a name, like city/night.", true);
    try { await api("/api/assets/download", { source, items: chosen.map(x => ({ branch, item: x.item })) }); const ids = new Set(chosen.map(x => x.item.id)); items = items.map(x => (ids.has(x.item.id) ? { ...x, have: true } : x)); chosen = []; onget(); } catch (e) { fail(e); }
  }
  let what = $derived(chosen.length && chosen.every(x => x.item.kind === "audio") ? "sound" : chosen.every(x => x.item.kind === "video") ? "video" : "picture");
  const more = el => { const io = new IntersectionObserver(s => { if (s[0].isIntersecting && !looking) look(true); }, { rootMargin: "300px" }); io.observe(el); return () => io.disconnect(); };
</script>

<nav class="chips" aria-label="Where to look">{#each sources as s (s.id)}{@const [n, k] = NAMES[s.id] ?? [s.id]}<button aria-pressed={source === s.id} class:shut={s.needs_key && !s.has_key} title={s.needs_key && !s.has_key ? "It needs a free key: press to add one" : s.help?.replace(/ \((no )?key.*$/, "")} onclick={() => swap(s)}>{#if s.needs_key && !s.has_key}<Icon name="lock" size={14} />{/if}{n}{#if k}<small>{k}</small>{/if}</button>{/each}</nav>
<div class="body">
  <div class="wall">
    {#each items ?? [] as x (x.item.id)}<Card a={card(x.item)} tick on={chosen.some(c => c.item.id === x.item.id)} disabled={x.have} note={x.have ? "In your library" : ""} src={playable(x.item.url) ? x.item.url : null} thumb={x.item.preview} onclick={() => pick(x)} />{/each}
    {#if looking}<div class="say"><span class="wait"><Ring size={44} /></span></div>{:else if items && !items.length}<div class="say"><h2>Nothing found there</h2></div>{:else if !items}<div class="say"><h2>Free pictures, videos and sounds</h2><p>Type what you need and press Enter.</p></div>{:else if !last}{#key items}<div class="more" {@attach more}></div>{/key}{/if}
    <span class="rest"></span>
  </div>
  {#if chosen.length}
    <aside><h2>{chosen.length} chosen</h2>
      <div class="list">{#each chosen as x (x.item.id)}<div class="one">{#if x.item.preview}<img src={x.item.preview} alt="">{:else}<i><Icon name="music" size={18} /></i>{/if}<span><b>{x.item.title || "Untitled"}</b><small title={x.item.license}>{terms(x.item.license, free(x.item.license))}</small></span><button title="Leave it out" aria-label="Leave it out" onclick={() => pick(x)}><Icon name="close" size={15} /></button></div>{/each}</div>
      <label title="A new name makes a new folder"><small>Put them in</small><input class="txt" list="folders" spellcheck="false" bind:value={into} placeholder="city/night"></label><datalist id="folders">{#each [...folders.keys()].sort() as f}<option value={f}>{called(f)}</option>{/each}</datalist>
      <button class="btn next" disabled={busy} title={busy ? "The library is still being updated" : "Their credits are kept, and added to your description when you use one"} onclick={get}><Icon name="down2" size={18} />Get {count(chosen.length, what)}</button></aside>
  {/if}
</div>

<style>
  nav { padding: 12px 24px 12px 0; margin-left: -4px; flex: none; flex-wrap: nowrap; overflow-x: auto; scrollbar-width: none; } .shut { opacity: .6; }
  .body { flex: 1; min-height: 0; display: flex; gap: 14px; padding: 0 18px 18px 0; } .wall { flex: 1; min-width: 0; overflow: auto; display: flex; flex-wrap: wrap; align-content: flex-start; gap: 8px; padding: 3px 3px 24px; margin-left: -3px; scrollbar-width: thin; } .rest { flex: 1e6 0 0; } .more { width: 100%; height: 1px; }
  .say { width: 100%; padding: 12vh 0; text-align: center; } .say h2 { font-size: 26px; } .say p { color: var(--dim); margin-top: 6px; font-size: 16px; } .wait { display: inline-block; color: var(--hover); animation: turn 1.6s linear infinite; } @keyframes turn { to { transform: rotate(360deg); } }
  aside { width: 284px; flex: none; background: var(--panel); border-radius: 20px; padding: 18px; display: flex; flex-direction: column; gap: 14px; align-items: stretch; } aside h2 { font-size: 21px; } .list { flex: 1; min-height: 0; overflow: auto; scrollbar-width: none; }
  .one { display: flex; align-items: center; gap: 12px; padding: 5px 0; } .one img, .one i { width: 64px; height: 46px; border-radius: 10px; object-fit: cover; flex: none; background: var(--raised); display: grid; place-items: center; } .one span { flex: 1; min-width: 0; } .one b, .one small { display: block; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; } .one b { font-weight: 600; font-size: 14.5px; } .one small, label small { color: var(--dim); font-size: 13.5px; } .one button { width: 28px; min-height: 0; height: 28px; display: grid; place-items: center; color: var(--dim); opacity: 0; } .one:hover button, .one button:focus-visible { opacity: 1; }
  label { display: grid; gap: 6px; } aside .btn { align-self: flex-start; } .btn:disabled { opacity: .5; }
</style>
