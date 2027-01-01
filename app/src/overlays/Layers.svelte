<script>
  // Everything in the scene, the front one on top: chosen, hidden, locked, dragged into another
  // order, and put in folders that are only here. What stands in the status bar is under it, and
  // what is only heard comes last: neither is in front of anything.
  import Icon from "../ui/Icon.svelte";
  import { menu } from "../ui/Menu.svelte";
  import Rename from "../ui/Rename.svelte";
  import Collections from "./Collections.svelte";
  import { O, docked, file, folderKey, folders, inFolder, keepFolders, lock, pick, picked, rename, see, show, stack, unfold } from "./store.svelte.js";
  let { all, onmenu, onempty, ontwice, onadd, naming = $bindable(null) } = $props();
  let plus = $state(), more = $state(), over = $state.raw(null);
  const SORTS = { overlays: "Overlays", pictures: "Cameras and screens", sound: "Sound" };
  const sort = l => (l.overlay ? "overlays" : /mic|vol/.test(l.icon) ? "sound" : "pictures");
  let listed = $derived(all.filter(l => !O.view.sift?.includes(sort(l)) && !(O.view.shownOnly && !l.on)));
  let bar = $derived(listed.find(l => l.overlay === "status")), inBar = $derived(bar ? listed.filter(l => docked(l) && !inFolder(l)) : []);
  let barOpen = $derived(O.view.barOpen || inBar.some(l => O.picks.includes(l.key)));
  // A folder stands where its front layer is, with all of its own under it.
  let rows = $derived.by(() => {
    const out = [], seen = new Set();
    const seenOnes = listed.filter(l => !inBar.includes(l)), quiet = l => sort(l) !== "sound" || !!inFolder(l), heard = seenOnes.filter(l => !quiet(l));
    for (const l of [...seenOnes.filter(quiet), ...heard]) {
      const f = inFolder(l);
      if (!f) { out.push({ l, line: l === heard[0] && out.length > 0 }); if (l === bar && barOpen) out.push(...inBar.map(l => ({ l, deep: true }))); continue; }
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
  const ICON = { overlays: "layers", pictures: "cam", sound: "vol" };
  const sift = e => menu(e, () => ["In the list", ...Object.entries(SORTS).map(([k, name]) => [name, () => see({ sift: O.view.sift?.includes(k) ? O.view.sift.filter(x => x !== k) : [...(O.view.sift ?? []), k] }), { icon: ICON[k], check: !O.view.sift?.includes(k), key: all.filter(l => sort(l) === k).length }]),
    null, ["Hidden ones too", () => see({ shownOnly: !O.view.shownOnly }), { icon: "eyeoff", check: !O.view.shownOnly, key: all.filter(l => !l.on).length }]], { under: more });
  let sifted = $derived(!!(O.view.shownOnly || O.view.sift?.length));
  const folderMenu = (e, f, own) => menu(e, [["Rename", () => (naming = f.id)], [own.some(l => l.on) ? "Hide all in it" : "Show all in it", () => show(own, !own.some(l => l.on))], ["Lock all in it", () => lock(own, !own.every(l => l.locked))], null, ["Take the folder away", () => unfold(f.id), { bad: true }]]);
</script>

<section>
  <header>
    <h2 title={O.scene || "Every overlay, in no scene"}>{O.scene || "All overlays"}</h2>
    <button class="tool sift" class:sifted bind:this={more} title={sifted ? "Some are left out of the list" : "What is listed"} aria-label="What is listed" aria-haspopup="menu" onclick={sift}><Icon name="filter" size={17} /></button>
    <button class="tool" bind:this={plus} title="Add something to this scene" aria-label="Add something" onclick={e => onadd(e, plus)}><Icon name="plus" size={18} /></button></header>
  <div class="list" role="listbox" aria-label="Layers" aria-multiselectable="true" tabindex="-1" oncontextmenu={onempty} onpointerdown={e => { if (e.target === e.currentTarget && !e.button) pick(null); }}>
    {#each rows as r (r.f ? "f:" + r.f.id : r.l.key)}
      {#if r.f}
        <div class="row folder" class:over={over === r.f.id} role="presentation" oncontextmenu={e => folderMenu(e, r.f, r.own)} ondragover={e => { if (dragged) { e.preventDefault(); over = r.f.id; } }} ondragleave={() => (over = null)} ondrop={e => { e.preventDefault(); dropped(r); }}>
          <button class="who" aria-expanded={r.f.open} onclick={() => { folders().list.find(x => x.id === r.f.id).open = !r.f.open; keepFolders(); }} ondblclick={() => (naming = r.f.id)}><span class="turn" class:shut={!r.f.open}><Icon name="down" size={14} /></span><Icon name="folder" size={17} />
            {#if naming === r.f.id}<Rename value={r.f.name} done={n => { naming = null; if (n) { folders().list.find(x => x.id === r.f.id).name = n; keepFolders(); } }} />{:else}<b>{r.f.name}</b>{/if}</button></div>
      {:else}{@const l = r.l}
        <div class="row" class:on={O.picks.includes(l.key)} class:off={!l.on} class:deep={r.deep} class:line={r.line} class:over={over === l.key} role="option" tabindex="-1" aria-selected={O.picks.includes(l.key)} draggable={naming !== l.key}
          oncontextmenu={e => { if (!O.picks.includes(l.key)) pick(l.key); onmenu(e, l); }} ondragstart={e => { dragged = l; e.dataTransfer.effectAllowed = "move"; }} ondragend={() => { dragged = null; over = null; }}
          ondragover={e => { if (dragged) { e.preventDefault(); over = l.key; } }} ondragleave={() => (over = null)} ondrop={e => { e.preventDefault(); dropped(r); }}>
          <button class="who" title="{l.name}{l === bar && inBar.length ? ". Double click shows what is in it" : ""}" onclick={e => choose(e, l)} ondblclick={() => (l.overlay ? ontwice(l) : (naming = l.key))}><Icon name={l.icon} size={17} />{#if naming === l.key}<Rename value={l.name} done={n => { naming = null; if (n) rename(l, n); }} />{:else}<span>{l.name}</span>{/if}</button>
          {#if l.item}<button class="do" class:kept={l.locked} title={l.locked ? "Unlock it" : "Lock it, so it cannot be moved"} aria-label={l.locked ? "Unlock it" : "Lock it"} onclick={() => lock([l], !l.locked)}><Icon name={l.locked ? "lock" : "unlock"} size={15} /></button>{/if}
          <button class="do" class:kept={!l.on} title={l.on ? "Hide it" : "Show it"} aria-label={l.on ? "Hide it" : "Show it"} onclick={() => show([l], !l.on)}><Icon name={l.on ? "eye" : "eyeoff"} size={16} /></button>
          {#if l === bar && inBar.length}<button class="kids" aria-expanded={barOpen} title="{barOpen ? 'Fold' : 'Show'} what is in the bar" onclick={() => { if (barOpen && !O.view.barOpen) pick(null); see({ barOpen: !barOpen }); }}>{inBar.length}<span class="turn" class:shut={!barOpen}><Icon name="down" size={14} /></span></button>{/if}
        </div>
      {/if}
    {/each}
    {#if !rows.length}<p>{all.length ? "All of it is left out of the list." : "Nothing is in this scene yet. Right click to add something."}</p>{/if}
  </div>
  <Collections />
</section>

<style>
  section { flex: 1; background: var(--panel); border-radius: 20px; padding: 12px; display: flex; flex-direction: column; min-height: 0; overflow: hidden; }
  header { display: flex; align-items: center; gap: 2px; padding-bottom: 8px; } h2 { flex: 1; min-width: 0; font-size: 19px; line-height: 36px; padding-left: 10px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; } .tool { flex: none; width: 34px; height: 34px; min-height: 0; border-radius: 10px; } .sift { position: relative; } .sifted { color: var(--text); } .sifted::after { content: ""; position: absolute; right: 6px; top: 6px; width: 7px; height: 7px; border-radius: 50%; background: var(--marigold); box-shadow: 0 0 0 2px var(--panel); }
  .list { flex: 1; overflow: auto; min-height: 0; scrollbar-width: none; } .list p { color: var(--dim); padding: 8px 10px; }
  .row { display: flex; align-items: center; height: 34px; border-radius: 11px; position: relative; } .row.deep { padding-left: 20px; } .row:hover { background: var(--raised); } .row.on { background: var(--hover); } .row.over::before { content: ""; position: absolute; left: 6px; right: 6px; top: -1px; height: 2px; border-radius: 1px; background: var(--marigold); } .folder.over { box-shadow: inset 0 0 0 2px var(--marigold); } .folder.over::before { display: none; }
  .who { flex: 1; min-width: 0; min-height: 0; height: 100%; display: flex; align-items: center; gap: 10px; padding: 0 4px 0 10px; text-align: left; } .who > :global(svg) { color: var(--dim); flex: none; } .who span:not(.turn), .who b { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-weight: 500; } .who b { font-weight: 600; }
  .off .who { color: var(--faint); } .off .who > :global(svg) { color: var(--faint); }
  .folder .who { padding-left: 4px; gap: 8px; } .turn { color: var(--dim); display: grid; transition: rotate .12s; } .turn.shut { rotate: -90deg; }
  .do { width: 27px; min-height: 0; height: 28px; display: grid; place-items: center; border-radius: 8px; color: var(--dim); opacity: 0; flex: none; } .row:not(:hover, .on, :focus-within) .do:not(.kept) { width: 0; margin: 0; overflow: hidden; } .do:hover { color: var(--text); } .do:last-child { margin-right: 5px; } .do.kept, .row:hover .do, .row.on .do, .do:focus-visible { opacity: 1; } .do.kept { color: var(--faint); }
  .line { margin-top: 13px; } .line::after { content: ""; position: absolute; left: 10px; right: 10px; top: -7px; height: 1px; background: var(--line); }
  .kids { flex: none; display: flex; align-items: center; gap: 4px; height: 26px; min-height: 0; padding: 0 5px 0 9px; margin-right: 5px; border-radius: 8px; color: var(--dim); font-size: 13px; font-weight: 600; } .kids:hover { background: var(--hover); color: var(--text); }
</style>
