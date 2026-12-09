<script>
  // The projects: every episode of every series.
  import { app, ui, clock, seriesByUse, RECENT, projState, openProject } from "./core.svelte.js";
  import { palette, newProject } from "./menus.js";
  import NewProject from "./NewProject.svelte";

  let H = $derived(app.H);
  let names = $derived(new Map(H.series.map(x => [x.slug, x.name])));
  $effect(() => { if (ui.series && !names.has(ui.series)) ui.series = null; });
  const day = t => new Date(t).toLocaleDateString(undefined, { day: "numeric", month: "short", year: "numeric" });
  const inSeries = slug => H.projects.filter(p => !slug || p.series === slug);
  let shown = $derived.by(() => {
    const byUse = seriesByUse(), some = byUse.slice(0, RECENT), at = byUse.find(x => x.slug === ui.series);
    if (at && !some.includes(at)) some[some.length - 1] = at; // the one being looked at stays in sight
    return some;
  });
</script>

<section id="home"><div class="steps">
  <div class="top"><h1>Projects</h1><button class="btn primary" id="new" onclick={() => newProject()}>New project</button></div>
  {#if H.series.length > 1}
    <div class="series">
      {#each [[null, "All"], ...shown.map(x => [x.slug, x.name])] as [slug, name]}
        <button aria-pressed={ui.series === slug} title={name} onclick={() => (ui.series = slug)}><span>{name}</span><small>{inSeries(slug).length}</small></button>
      {/each}
      {#if H.series.length > shown.length}<button id="allseries" aria-haspopup="dialog" onclick={() => palette(true)}>More<small>{H.series.length - shown.length}</small></button>{/if}
    </div>
  {/if}
  {#if ui.adding || !H.projects.length}{#key ui.series}<NewProject pick={ui.series} />{/key}{/if}
  {#each inSeries(ui.series) as p (p.name)}
    {@const [cls, text] = projState(p)}
    <button class="proj" data-open={p.name} onclick={() => openProject(p.name)}>
      <span><b>{p.title || p.name}</b><small>{#if names.has(p.series)}<i>{names.get(p.series)}</i> · {/if}{p.name} · {day(p.created)}{p.stream ? " · stream" : ""}</small></span>
      <span class="mono">{p.seconds ? clock(p.seconds, 0) : ""}</span><span class="state {cls}">{text}</span>
    </button>
  {:else}
    <div class="empty">{ui.series ? "No projects in this series yet." : "No projects yet. Make the first one."}</div>
  {/each}
</div></section>
