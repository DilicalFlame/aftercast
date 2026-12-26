<script>
  // Under the plus of the tab bar: every project and page that can be a tab, the last opened first.
  import { api } from "../lib/api.js";
  import { seriesOf, title } from "../lib/projects.js";
  import Icon from "../ui/Icon.svelte";
  import { shell, go, fail } from "./shell.svelte.js";
  import { KINDS, latest } from "./places.js";

  const WIDE = 400;
  let box = $state(), field = $state(), list = $state(), open = $state(false), x = $state(0), q = $state(""), at = $state(0), H = $state.raw(null);
  const PAGES = ["live", "record", "rehearse", "sessions", "overlays", "library", "settings"].map(k => ({ place: k, label: KINDS[k][0], icon: KINDS[k][1] }));
  PAGES.push({ place: "addons", label: "Add-ons", icon: "plug" }, { place: "new", label: "New project", icon: "plus" });

  let every = $derived.by(() => {
    const series = seriesOf(H), all = (H?.projects ?? []).toSorted((a, b) => b.touched - a.touched);
    const named = p => ({ label: title(p, series), words: `${series.get(p.series)?.name} ${p.episode}` });
    return [
      ...all.filter(p => !p.rehearsal).map(p => ({ ...named(p), place: "editor/" + p.name, to: p.live && "live", icon: "film", hint: `${series.get(p.series)?.name ?? ""} #${p.episode}` })),
      ...PAGES,
      ...[...series.values()].map(s => ({ place: "series/" + s.slug, label: s.name, icon: "book", hint: "Series" })),
      ...all.map(p => ({ ...named(p), place: "session/" + p.name, icon: "folder", hint: "What happened" })),
    ];
  });
  let words = $derived(q.toLowerCase().split(/\s+/).filter(Boolean));
  // The tab one is on is only listed when it is looked for.
  let found = $derived(latest(every, shell.opened).filter(i => words.length
    ? words.every(w => `${i.label} ${i.hint ?? ""} ${i.words ?? ""}`.toLowerCase().includes(w)) : i.place !== shell.at));

  function before(e) {
    open = e.newState === "open";
    if (!open) return;
    q = ""; at = 0;
    x = Math.max(8, Math.min(document.querySelector("header .plus").getBoundingClientRect().left, innerWidth - WIDE - 8));
    api("/api/projects").then(g => (H = g), fail);
  }
  function run(item) {
    box.hidePopover();
    if (shell.tabs.some(t => t.id === item.place)) shell.at = item.place; // as it was left
    else go(item.to || item.place);
  }
  function keys(e) {
    const n = found.length;
    if (e.key === "ArrowDown" && n) at = (at + 1) % n;
    else if (e.key === "ArrowUp" && n) at = (at - 1 + n) % n;
    else if (e.key === "Enter" && found[at]) run(found[at]);
    else return;
    e.preventDefault();
    queueMicrotask(() => list?.querySelector(".on")?.scrollIntoView({ block: "nearest" }));
  }
</script>

<!-- A click in the editor is in a page of its own, and closes no popover here. -->
<svelte:window onblur={() => open && box.hidePopover()} />
<div id="opener" popover="auto" bind:this={box} style:left="{x}px" style:width="{WIDE}px" onbeforetoggle={before} ontoggle={() => open && field.focus()}>
  <label><Icon name="search" size={18} /><input bind:this={field} bind:value={q} oninput={() => { at = 0; list.scrollTop = 0; }} onkeydown={keys} placeholder="Open a project or a page" aria-label="Open a project or a page" role="combobox" aria-expanded="true" aria-controls="openable" aria-activedescendant={found[at] ? "openable-" + at : undefined} spellcheck="false" autocomplete="off"></label>
  <div class="list" id="openable" role="listbox" aria-label="Projects and pages" bind:this={list}>
    {#if open}
      {#each found as item, i (item.place)}
        <button id="openable-{i}" role="option" aria-selected={i === at} tabindex="-1" class:on={i === at} onpointermove={() => (at = i)} onclick={() => run(item)}><Icon name={item.icon} size={17} /><b>{item.label}</b>{#if item.hint}<small>{item.hint}</small>{/if}</button>
      {:else}<p>{H ? "Nothing is called that" : "Looking"}</p>{/each}
    {/if}
  </div>
</div>

<style>
  #opener { position: fixed; inset: 46px auto auto; margin: 0; border: 0; padding: 8px; height: min(440px, calc(100vh - 60px)); overflow: hidden; border-radius: 18px; background: var(--raised); color: var(--text); box-shadow: 0 14px 44px #0008; }
  #opener:popover-open { display: flex; flex-direction: column; }
  label { display: flex; align-items: center; gap: 12px; height: 44px; flex: none; padding: 0 12px 4px; margin-bottom: 6px; border-bottom: 1px solid var(--line); color: var(--dim); }
  input { flex: 1; min-width: 0; border: 0; background: none; outline: none; font-size: 16px; font-weight: 500; color: var(--text); user-select: text; } input::placeholder { color: var(--dim); }
  .list { flex: 1; overflow: auto; }
  button { width: 100%; height: 40px; padding: 0 12px; border-radius: 11px; display: flex; align-items: center; gap: 12px; text-align: left; } .on { background: var(--hover); }
  button :global(svg) { color: var(--dim); flex: none; }
  b { flex: 1; min-width: 0; font-weight: 600; font-size: 15px; } small { color: var(--dim); font-size: 13px; max-width: 45%; }
  b, small { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  p { padding: 14px 12px; color: var(--dim); font-size: 15px; }
</style>
