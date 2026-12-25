<script>
  // Everything in the scene, the front one on top: chosen, hidden, locked, dragged into another
  // order, and put in folders that are only here.
  import { L } from "../live/live.svelte.js";
  import Icon from "../ui/Icon.svelte";
  import { menu } from "../ui/Menu.svelte";
  import Rename from "../ui/Rename.svelte";
  import { api } from "../lib/api.js";
  import { fail, say } from "../shell/shell.svelte.js";
  import { ALL, O, docked, file, folderKey, folders, inFolder, keepFolders, linked, lock, newFolder, open, pick, picked, rename, see, show, stack, unfold } from "./store.svelte.js";
  let { all, onmenu, onadd, naming = $bindable(null) } = $props();
  let scenes = $derived(L.v?.obs.scenes ?? []), plus = $state(), scene = $state(), sift = $state(), over = $state.raw(null);
  const SORTS = { overlays: "Overlays", pictures: "Cameras, screens and files", sound: "Sound" };
  const sort = l => (l.overlay ? "overlays" : /mic|vol/.test(l.icon) ? "sound" : "pictures");
  let listed = $derived(all.filter(l => !O.view.sift?.includes(sort(l)) && !(O.view.shownOnly && !l.on)));
  // A folder stands where its front layer is, with all of its own under it.
  let rows = $derived.by(() => {
    const out = [], seen = new Set();
    for (const l of listed) {
      const f = inFolder(l);
      if (!f) { out.push({ l }); continue; }
      if (seen.has(f.id)) continue;
      seen.add(f.id);
      const own = listed.filter(x => inFolder(x)?.id === f.id);
      out.push({ f, own });
      if (f.open) out.push(...own.map(l => ({ l, deep: true })));
    }
    for (const f of O.folders[O.scene]?.list ?? []) if (!seen.has(f.id)) out.push({ f, own: [] });
    return out;
  });
  function choose(e, l) {
    if (e.shiftKey && O.picks.length) { // all between
      const keys = rows.filter(r => r.l).map(r => r.l.key), a = keys.indexOf(O.picks.at(-1)), b = keys.indexOf(l.key);
      O.picks = [...new Set([...O.picks, ...keys.slice(Math.min(a, b), Math.max(a, b) + 1)])];
    } else pick(l.key, e.ctrlKey);
  }
  const dropped = r => { // the dragged one goes over this one
    const l = dragged; over = null; dragged = null;
    if (!l || r.l?.key === l.key) return;
    const into = r.f ?? inFolder(r.l);
    if (into || inFolder(l)) file([l], into?.id);
    if (r.l) { const from = all.findIndex(x => x.key === l.key), to = all.findIndex(x => x.key === r.l.key); stack(l, from < to ? to - 1 : to); }
  };
  let dragged = null;
  const sifting = () => menu(event, [...Object.entries(SORTS).map(([k, name]) => [name, () => see({ sift: O.view.sift?.includes(k) ? O.view.sift.filter(x => x !== k) : [...(O.view.sift ?? []), k] }), { on: !O.view.sift?.includes(k) }])], { under: sift });
  const folderMenu = (e, f, own) => menu(e, [["Rename", () => (naming = f.id)], [own.some(l => l.on) ? "Hide all in it" : "Show all in it", () => show(own, !own.some(l => l.on))], ["Lock all in it", () => lock(own, !own.every(l => l.locked))], null, ["Take the folder away", () => unfold(f.id), { bad: true }]]);
  async function start() { try { const r = await api("/api/start/obs", {}); if (r.error) say(r.error, true); } catch (e) { fail(e); } }
</script>

<section>
  <header><h2>Layers</h2>
    <button class="tool" bind:this={plus} title="Add something to this scene" aria-label="Add something" onclick={e => onadd(e, plus)}><Icon name="plus" size={18} /></button>
    <button class="tool" title="New folder{picked().length ? ' with the chosen ones' : ''}" aria-label="New folder" onclick={() => (naming = newFolder(picked()))}><Icon name="folderplus" size={17} /></button>
    <button class="tool" class:held={O.view.shownOnly} aria-pressed={!!O.view.shownOnly} title="Leave out what is hidden" aria-label="Leave out what is hidden" onclick={() => see({ shownOnly: !O.view.shownOnly })}><Icon name="eyeoff" size={17} /></button>
    <button class="tool" class:held={O.view.sift?.length} bind:this={sift} title="Which kinds are listed" aria-label="Which kinds are listed" onclick={sifting}><Icon name="filter" size={17} /></button></header>
  <button class="scene" bind:this={scene} aria-haspopup="menu" onclick={e => menu(e, [...scenes.map(s => [s, () => open(s), { on: s === O.scene }]), scenes.length ? null : undefined, ["All overlays", () => open(ALL), { on: O.scene === ALL }]].filter(x => x !== undefined), { under: scene })}>
    <span><small>Scene</small><b>{O.scene || "All overlays"}</b></span><Icon name="down" size={17} /></button>
  <div class="list" role="listbox" aria-label="Layers" aria-multiselectable="true">
    {#each rows as r (r.f ? "f:" + r.f.id : r.l.key)}
      {#if r.f}
        <div class="row folder" class:over={over === r.f.id} role="presentation" oncontextmenu={e => folderMenu(e, r.f, r.own)} ondragover={e => { if (dragged) { e.preventDefault(); over = r.f.id; } }} ondragleave={() => (over = null)} ondrop={e => { e.preventDefault(); dropped(r); }}>
          <button class="who" aria-expanded={r.f.open} onclick={() => { folders().list.find(x => x.id === r.f.id).open = !r.f.open; keepFolders(); }} ondblclick={() => (naming = r.f.id)}><span class="turn" class:shut={!r.f.open}><Icon name="down" size={14} /></span><Icon name="folder" size={17} />
            {#if naming === r.f.id}<Rename value={r.f.name} done={n => { naming = null; if (n) { folders().list.find(x => x.id === r.f.id).name = n; keepFolders(); } }} />{:else}<b>{r.f.name}</b>{/if}</button></div>
      {:else}{@const l = r.l}
        <div class="row" class:on={O.picks.includes(l.key)} class:off={!l.on} class:deep={r.deep} class:over={over === l.key} role="option" tabindex="-1" aria-selected={O.picks.includes(l.key)} draggable={naming !== l.key}
          oncontextmenu={e => { if (!O.picks.includes(l.key)) pick(l.key); onmenu(e, l); }} ondragstart={e => { dragged = l; e.dataTransfer.effectAllowed = "move"; }} ondragend={() => { dragged = null; over = null; }}
          ondragover={e => { if (dragged) { e.preventDefault(); over = l.key; } }} ondragleave={() => (over = null)} ondrop={e => { e.preventDefault(); dropped(r); }}>
          <button class="who" title={l.name} onclick={e => choose(e, l)} ondblclick={() => l.overlay || (naming = l.key)}><Icon name={l.icon} size={17} />{#if naming === l.key}<Rename value={l.name} done={n => { naming = null; if (n) rename(l, n); }} />{:else}<span>{l.name}</span>{/if}{#if docked(l)}<small title="It shows in the status bar">In the bar</small>{/if}</button>
          {#if l.item}<button class="do" class:kept={l.locked} title={l.locked ? "Unlock it" : "Lock it, so it cannot be moved"} aria-label={l.locked ? "Unlock it" : "Lock it"} onclick={() => lock([l], !l.locked)}><Icon name={l.locked ? "lock" : "unlock"} size={15} /></button>{/if}
          <button class="do" class:kept={!l.on} title={l.on ? "Hide it" : "Show it"} aria-label={l.on ? "Hide it" : "Show it"} onclick={() => show([l], !l.on)}><Icon name={l.on ? "eye" : "eyeoff"} size={16} /></button>
        </div>
      {/if}
    {/each}
    {#if !rows.length}<p>{all.length ? "All of it is left out by the filter." : "Nothing is in this scene yet."}</p>{/if}
  </div>
  {#if !linked()}<footer class="closed"><span>OBS is closed</span><button class="btn small" onclick={start}>Open it</button></footer>
  {:else if L.v.begun && L.v.live_since && !L.v.state.ended}<footer><i></i>Viewers see each change</footer>{/if}
</section>

<style>
  section { background: var(--panel); border-radius: 20px; padding: 12px; display: flex; flex-direction: column; min-height: 0; overflow: hidden; }
  header { display: flex; align-items: center; padding: 0 0 8px 6px; } h2 { flex: 1; font-size: 19px; } .tool { width: 32px; height: 32px; min-height: 0; border-radius: 10px; } .held { background: var(--hover); color: var(--text); }
  .scene { display: flex; align-items: center; text-align: left; height: 48px; padding: 0 14px; border-radius: 14px; background: var(--raised); flex: none; margin-bottom: 8px; } .scene:hover { background: var(--hover); } .scene span { flex: 1; min-width: 0; } .scene b { display: block; font-size: 15px; line-height: 1.2; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; } .scene small { color: var(--dim); font-size: 12px; line-height: 1.2; display: block; }
  .list { flex: 1; overflow: auto; min-height: 0; scrollbar-width: none; } .list p { color: var(--dim); padding: 8px 10px; }
  .row { display: flex; align-items: center; height: 34px; border-radius: 11px; position: relative; } .row.deep { padding-left: 20px; } .row:hover { background: var(--raised); } .row.on { background: var(--hover); } .row.over::before { content: ""; position: absolute; left: 6px; right: 6px; top: -1px; height: 2px; border-radius: 1px; background: var(--marigold); } .folder.over { box-shadow: inset 0 0 0 2px var(--marigold); } .folder.over::before { display: none; }
  .who { flex: 1; min-width: 0; min-height: 0; height: 100%; display: flex; align-items: center; gap: 10px; padding: 0 4px 0 10px; text-align: left; } .who > :global(svg) { color: var(--dim); flex: none; } .who span:not(.turn), .who b { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-weight: 500; } .who b { font-weight: 600; } .who small { color: var(--faint); font-size: 12px; white-space: nowrap; margin-left: auto; }
  .off .who { color: var(--faint); } .off .who > :global(svg) { color: var(--faint); }
  .folder .who { padding-left: 4px; gap: 8px; } .turn { color: var(--dim); display: grid; transition: rotate .12s; } .turn.shut { rotate: -90deg; }
  .do { width: 27px; min-height: 0; height: 28px; display: grid; place-items: center; border-radius: 8px; color: var(--dim); opacity: 0; flex: none; } .row:not(:hover, .on, :focus-within) .do:not(.kept) { width: 0; margin: 0; overflow: hidden; } .do:hover { color: var(--text); } .do:last-child { margin-right: 5px; } .do.kept, .row:hover .do, .row.on .do, .do:focus-visible { opacity: 1; } .do.kept { color: var(--faint); }
  footer { display: flex; align-items: center; gap: 9px; padding: 10px 6px 2px; color: var(--dim); font-size: 13.5px; flex: none; } footer i { width: 8px; height: 8px; border-radius: 50%; background: var(--red); } .closed { justify-content: space-between; }
</style>
