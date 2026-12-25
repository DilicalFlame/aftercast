<script>
  // The series, each to its own page.
  import { api } from "../lib/api.js";
  import { seriesOf, tint } from "../lib/projects.js";
  import { count } from "../lib/time.js";
  import { shell, go, fail } from "../shell/shell.svelte.js";
  import Icon from "../ui/Icon.svelte";
  import Ring from "../ui/Ring.svelte";
  let { on } = $props();
  let H = $state.raw(null);
  $effect(() => { shell.changes; if (on) api("/api/projects").then(g => (H = g), fail); });
  const much = slug => { const eps = H.projects.filter(p => p.series === slug && !p.rehearsal), h = eps.reduce((a, p) => a + (p.seconds || 0), 0) / 3600; return count(eps.length, "episode") + (h >= 1 ? `, ${Math.round(h)} ${h < 1.5 ? "hour" : "hours"}` : ""); };
</script>

{#if H}
  {#each [...seriesOf(H).values()].filter(s => s.slug !== "rehearse") as s (s.slug)}
    <button class="one" style={tint(s.colour)} onclick={() => go("series/" + s.slug)}><Ring size={300} /><span><b>{s.name}</b>{much(s.slug)}</span><em>Next is #{s.next}</em></button>
  {/each}
  <button class="new" onclick={() => (shell.over = { kind: "series" })}><Icon name="plus" />Make a new series</button>
{/if}

<style>
  .one { position: relative; overflow: hidden; width: 100%; min-height: 130px; border-radius: 26px; background: var(--c); color: var(--on); display: flex; align-items: center; text-align: left; padding: 22px 30px; margin-bottom: 14px; font-weight: 500; }
  .one > :global(svg) { position: absolute; right: 30px; top: -44px; color: var(--ring); transition: transform .3s; } .one:hover > :global(svg) { transform: scale(1.08); }
  span { flex: 1; position: relative; } b { display: block; font: 800 36px/1.15 var(--head); margin-bottom: 6px; } em { position: relative; font: 700 21px var(--head); }
  .new { width: 100%; height: 84px; border-radius: 26px; border: 1.5px dashed var(--faint); display: flex; align-items: center; justify-content: center; gap: 10px; font-weight: 600; font-size: 17px; } .new :global(svg) { color: var(--marigold-text); } .new:hover { background: var(--panel); }
</style>
