<script>
  // Go to: every series, project and command, found by typing.
  import { tick } from "svelte";
  import { app, ui, q, esc, PANELS, openPanel, clock, show, start, goSeries, openProject, projState, seriesByUse } from "./core.svelte.js";
  import { closePop } from "./pop.js";
  import { lookBox, newProject, helpPop } from "./menus.js";

  let { pick = false } = $props(); // pick: only to choose the series the list shows
  let typed = $state(""), scope = $state(null), i = $state(0);
  const H = app.H, P = app.P;

  function nameFit(q, text) { // how well the typed letters fit a name: its start, a word's start, inside it, its words in any order, or its words' first letters
    if (!q) return 1;
    const t = text.toLowerCase(), at = t.indexOf(q);
    if (at === 0) return 4;
    if (at > 0) return /[\s_\/-]/.test(t[at - 1]) ? 3 : 2;
    if (q.includes(" ")) return q.split(/\s+/).every(w => t.includes(w)) ? 2 : 0;
    return t.split(/[\s_\/-]+/).map(w => w[0]).join("").startsWith(q) ? 1 : 0;
  }
  function items() {
    const name = new Map(H.series.map(x => [x.slug, x.name])), n = slug => H.projects.filter(p => p.series === slug).length;
    const proj = p => ({ kind: "Projects", label: p.title || p.name, find: p.name, note: [scope ? "" : name.get(p.series), p.seconds ? clock(p.seconds, 0) : "", projState(p)[1]].filter(Boolean).join(" · "), run: () => openProject(p.name) });
    const cmd = (label, run, note) => ({ kind: "Commands", label, note, run });
    const count = x => n(x) + (n(x) === 1 ? " project" : " projects");
    const tab = name => () => { show("edit"); openPanel(name); if (name === "assistant") tick().then(() => q("#askbox")?.focus()); };
    if (pick) return [{ kind: "Series", label: "All series", note: H.projects.length + " projects", run: () => goSeries(null) },
      ...seriesByUse().map(x => ({ kind: "Series", label: x.name, find: x.slug, note: count(x.slug), run: () => goSeries(x.slug) }))];
    if (scope) return [...H.projects.filter(p => p.series === scope).map(proj),
      cmd("New project in this series", () => newProject(scope)), cmd("Show its projects", () => goSeries(scope))];
    return [
      ...seriesByUse().map(x => ({ kind: "Series", label: x.name, find: x.slug, note: count(x.slug), into: x.slug })),
      ...H.projects.map(proj),
      cmd("New project", () => newProject()), cmd("Appearance", lookBox),
      ...(P?.open !== false ? [cmd("All projects", () => goSeries(null)), cmd("Prepare", () => show("prepare"))] : []),
      ...(P?.ready ? [cmd("Audio", () => show("edit")), cmd("Export", () => start("/api/export")),
        cmd("Videos", () => show("videos")), ...Object.entries(PANELS).filter(([id]) => id !== "assistant").map(([id, name]) => cmd(name, tab(id))), cmd("Ask Claude", tab("assistant")), cmd("Keyboard shortcuts", helpPop, "?")] : []),
    ];
  }
  let find = $derived(typed.trim().toLowerCase());
  let list = $derived.by(() => {
    const found = items().map(it => ({ ...it, score: Math.max(nameFit(find, it.label), it.find ? Math.min(2, nameFit(find, it.find)) : 0) })).filter(it => it.score);
    const best = k => Math.max(...found.filter(it => it.kind === k).map(it => it.score));
    let kinds = [...new Set(found.map(it => it.kind))];
    if (find) kinds = kinds.map((k, n) => [k, n]).sort((a, b) => best(b[0]) - best(a[0]) || a[1] - b[1]).map(x => x[0]); // the kind with the closest name first
    return kinds.flatMap(k => found.filter(it => it.kind === k).sort((a, b) => b.score - a.score));
  });
  let at = $derived(Math.max(0, Math.min(i, list.length - 1)));
  // The rest of the name the typed letters begin, shown ahead of the caret: Tab takes it.
  let ghost = $derived.by(() => { const it = list[at]; return typed && it && it.label.toLowerCase().startsWith(typed.toLowerCase()) && it.label.length > typed.length ? it.label.slice(typed.length) : ""; });
  const lit = text => { const n = find ? text.toLowerCase().indexOf(find) : -1; return n < 0 ? esc(text) : esc(text.slice(0, n)) + "<mark>" + esc(text.slice(n, n + find.length)) + "</mark>" + esc(text.slice(n + find.length)); };
  const into = slug => { scope = slug; typed = ""; i = 0; };
  function run(it) {
    if (!it) return;
    if (it.into) return into(it.into); // a series: on to its projects
    closePop(); it.run();
  }
  function key(e) {
    const it = list[at];
    if (e.key === "ArrowDown") i = at + 1;
    else if (e.key === "ArrowUp") i = at - 1;
    else if (e.key === "Enter") run(it);
    else if (e.key === "Tab") { if (it?.into) into(it.into); else if (it) { typed = it.label; i = 0; } }
    else if (e.key === "Backspace" && !typed && scope) into(null);
    else if (e.key === "Escape") closePop();
    else return;
    e.preventDefault(); e.stopPropagation();
  }
  $effect(() => { at; list; q(".plist [aria-selected=true]")?.scrollIntoView({ block: "nearest" }); });
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div onkeydown={key}>
  <div class="pq">
    {#if scope}<span class="scope">{H.series.find(x => x.slug === scope)?.name || ""}</span>{/if}
    <div class="in"><span class="ghost">{#if ghost}<i>{typed}</i>{ghost}{/if}</span>
      <input type="text" id="palq" autocomplete="off" spellcheck="false" aria-label="Go to" placeholder={pick ? "A series" : scope ? "A project of this series" : "A series, a project, a command"} bind:value={typed} oninput={() => (i = 0)}></div>
    <kbd>Esc</kbd>
  </div>
  <div class="plist" role="listbox">
    {#each list as it, n}
      {#if n === 0 || list[n - 1].kind !== it.kind}<div class="h">{it.kind}</div>{/if}
      <button role="option" aria-selected={n === at} onmousemove={() => { if (i !== n) i = n; }} onclick={() => run(it)}><span>{@html lit(it.label)}</span>{#if it.note}<small>{it.note}</small>{/if}</button>
    {:else}
      <div class="empty">Nothing by that name.</div>
    {/each}
  </div>
  <div class="pfoot"><span><kbd>Enter</kbd> go</span><span><kbd>Tab</kbd> complete</span><span><kbd>↑</kbd> <kbd>↓</kbd> move</span></div>
</div>
