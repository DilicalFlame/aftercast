<script>
  // Every setting, by page. "settings/obs/privacy_cut" opens the page a setting is on and shows it.
  import { untrack } from "svelte";
  import { go } from "../shell/shell.svelte.js";
  import { read } from "../shell/places.js";
  import Icon from "../ui/Icon.svelte";
  import Addons from "./Addons.svelte";
  import AllSeries from "./AllSeries.svelte";
  import Banner from "./Banner.svelte";
  import Broken from "./Broken.svelte";
  import Newer from "./Newer.svelte";
  import Part from "./Part.svelte";
  import Pref from "./Pref.svelte";
  import Themes from "./Themes.svelte";
  import { PAGES, find, finer, rows } from "./pages.js";
  import { P, load, lookObs } from "./prefs.svelte.js";
  import { api } from "../lib/api.js";

  let { place, on } = $props();
  let q = $state(""), box = $state(), side = $state();
  let to = $derived.by(() => { const { kind, rest } = read(place); return kind === "addons" ? ["addons"] : kind === "update" ? ["computer"] : rest; });
  let found = $derived(find(to[0], to[1], P.set)), page = $derived(found[0]), lit = $derived(found[1]);
  let more = $derived(P.set ? finer(page, P.set) : []), opened = $state(false);
  // Read again whenever it is looked at: the terminal and the file itself change it too.
  $effect(() => { if (on) load(); });
  $effect(() => { page; q = untrack(() => ""); box?.scrollTo(0, 0); opened = untrack(() => more.some(r => r[0] === lit)); });
  $effect(() => { if (on && ["obs", "sound", "streaming"].includes(page.id)) lookObs(); if (on && page.id === "captions") api("/api/prefs/mics").then(m => (P.mics = m), () => {}); });

  let words = $derived(q.toLowerCase().split(/\s+/).filter(Boolean));
  let hits = $derived(!words.length || !P.set ? [] : PAGES.map(p => {
    const all = [...rows(p), ...finer(p, P.set)];
    const fits = r => { const t = `${p.name} ${r[1]} ${r[2].line ?? ""} ${P.set[r[0]].label} ${P.set[r[0]].help} ${r[0]}`.toLowerCase(); return words.every(w => t.includes(w)); };
    return [p, all.map(r => [r[0], r[1], r[2] ?? {}]).filter(fits)];
  }).filter(([p, r]) => r.length || words.every(w => p.name.toLowerCase().includes(w))));
  const open = id => { q = ""; go("settings/" + id); };
  function keys(e) { if (on && e.ctrlKey && e.key.toLowerCase() === "f") { e.preventDefault(); side.querySelector("input").select(); } }
</script>

<svelte:window onkeydown={keys} />

{#if P.broken}<Broken />
{:else}
<div class="settings">
  <nav bind:this={side} aria-label="Settings">
    <h1>Settings</h1>
    <label class="find"><Icon name="search" size={18} /><input bind:value={q} placeholder="Find a setting" aria-label="Find a setting" spellcheck="false" onkeydown={e => { if (e.key === "Escape") q = ""; }}></label>
    {#each PAGES as p (p.id)}<button aria-current={p === page && !words.length ? "page" : undefined} onclick={() => open(p.id)}><Icon name={p.icon} size={18} />{p.name}</button>{/each}
  </nav>
  <div class="body" bind:this={box}>
    {#if !P.set}<!-- a moment -->
    {:else if words.length}
      {#each hits as [p, all] (p.id)}
        <button class="to" onclick={() => open(p.id)}><Icon name={p.icon} size={20} />{p.name}</button>
        {#if all.length}<section class="panel card">{#each all as r (r[0])}<Pref {r} />{/each}</section>{/if}
      {:else}<div class="nothing"><h2>Nothing is called that</h2><p>Try another word, or open the <button onclick={() => api("/api/prefs/open", { what: "file" })}>settings file</button>.</p></div>{/each}
    {:else}
      {#key page}
        {#if page.id === "addons"}<Addons {on} />
        {:else}
          <div class="head"><div><h2>{page.name}</h2>{#if page.line}<p>{page.line}</p>{/if}</div>{#if page.act}<button class="btn raised" onclick={() => go(page.act[2])}><Icon name={page.act[1]} size={18} />{page.act[0]}</button>{/if}</div>
          {#if page.top === "Themes"}<Themes />{:else if page.top === "Newer"}<Newer />{:else if page.top}<Banner what={page.top} />{/if}
          {#if page.whole === "AllSeries"}<AllSeries {on} />{/if}
          <div class="cols">
            {#each page.cards ?? [] as col}
              <div>{#each col as [title, all]}
                <section class="panel card"><h3>{title}</h3>
                  {#each all as r}
                    {#if typeof r === "string"}<Part what={r} setting={to[1]} />
                    {:else if Array.isArray(r)}<Pref {r} lit={r[0] === lit} />
                    {:else}<div class="key"><span>{r.label}</span>{#each r.keys.split(" ") as k}<kbd>{k}</kbd>{/each}</div>{/if}
                  {/each}
                </section>
              {/each}</div>
            {/each}
          </div>
          {#if more.length}
            <button class="finer" aria-expanded={opened} onclick={() => (opened = !opened)}><Icon name={opened ? "down" : "right"} size={17} />Finer things</button>
            {#if opened}<section class="panel card two">{#each more as r (r[0])}<Pref {r} lit={r[0] === lit} />{/each}</section>{/if}
          {/if}
        {/if}
      {/key}
    {/if}
  </div>
</div>
{/if}

<style>
  .settings { height: 100%; display: grid; grid-template-columns: 330px minmax(0, 1fr); padding-left: 44px; }
  nav { padding: 28px 16px 16px; overflow: auto; } h1 { font-size: 46px; font-weight: 800; margin-bottom: 20px; }
  .find { display: flex; align-items: center; gap: 11px; height: 44px; padding: 0 15px; border-radius: 15px; background: var(--panel); color: var(--dim); margin-bottom: 10px; } .find:focus-within { box-shadow: 0 0 0 2px var(--marigold); } .find input { flex: 1; min-width: 0; border: 0; background: none; outline: 0; color: var(--text); font: 500 15.5px var(--ui); }
  nav button { width: 100%; height: clamp(33px, calc((100vh - 238px) / 15), 44px); min-height: 0; padding: 0 15px; border-radius: 14px; display: flex; align-items: center; gap: 13px; font-size: 15.5px; font-weight: 500; color: var(--dim); } nav button:hover { background: var(--panel); color: var(--text); } nav [aria-current] { background: var(--raised) !important; color: var(--text); font-weight: 600; }
  .body { overflow: auto; scrollbar-gutter: stable; padding: 32px 44px 60px 28px; } .body > :global(*) { max-width: 1128px; }
  .head { display: flex; align-items: flex-start; justify-content: space-between; margin-bottom: 20px; } h2 { font-size: 32px; } .head p { color: var(--dim); margin-top: 6px; }
  .cols { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 16px; align-items: start; } .cols > div { display: grid; grid-template-columns: minmax(0, 1fr); gap: 16px; }
  .card { padding: 20px 24px 10px; } h3 { font-size: 20px; margin-bottom: 6px; }
  .card > h3 + :global(*) { border-top-color: transparent; }
  .key { min-height: 42px; display: flex; align-items: center; gap: 4px; } .key span { flex: 1; font-weight: 500; } kbd { min-width: 28px; height: 27px; padding: 0 8px; border-radius: 8px; background: var(--raised); font: 600 13px var(--ui); display: grid; place-items: center; }
  .finer { display: flex; align-items: center; gap: 8px; height: 44px; margin: 16px 0 6px 6px; font-weight: 600; color: var(--dim); } .finer:hover { color: var(--text); }
  .two { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); column-gap: 48px; } .two > :global(:nth-child(2)) { border-top-color: transparent; }
  .to { display: flex; align-items: center; gap: 11px; height: 40px; font: 700 20px var(--head); margin: 0 0 8px 4px; } .to:hover { color: var(--marigold-text); } .to + .card { padding-top: 6px; margin-bottom: 26px; }
  .nothing { padding: 80px 0; text-align: center; } .nothing p { color: var(--dim); margin-top: 8px; } .nothing button { color: var(--text); font-weight: 600; text-decoration: underline; }
  @media (max-width: 1180px) { .settings { grid-template-columns: 250px minmax(0, 1fr); padding-left: 12px; } .cols, .two { grid-template-columns: minmax(0, 1fr); } h1 { font-size: 38px; } }
</style>
