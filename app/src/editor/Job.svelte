<script>
  // What is running, over the foot of the page: how far it is, and a way to stop it. What an
  // export or Prepare does is shown in its own place, and Claude's work in its panel.
  import { app, ui, stop, stopClaude, doing, panelShown } from "./core.svelte.js";
  let { own } = $props(); // the kind of work the open part shows by itself
  let job = $derived(app.job?.running && app.job.kind !== own && !["export", "videos", "video"].includes(app.job.kind) && !(app.job.kind === "prepare" && ui.view === "prepare") ? app.job : null);
  let claude = $derived(app.claude?.running && ui.view === "edit" && !panelShown("assistant") ? app.claude : null);
</script>

{#if job || claude}
  <div class="jobs">
    {#each [[claude, stopClaude], [job, stop]].filter(([j]) => j) as [j, end] (j.kind)}
      <div class="job" role="status">
        <span>{doing(j)}</span>{#if j.fraction > 0}<b>{Math.round(j.fraction * 100)}%</b>{/if}
        <button onclick={end}>Stop</button>
        <i style:width="{j.fraction * 100}%"></i>
      </div>
    {/each}
  </div>
{/if}

<style>
  .jobs { position: fixed; right: 16px; bottom: 16px; z-index: 30; display: grid; justify-items: end; gap: 8px; }
  .job { position: relative; display: flex; align-items: center; gap: 12px; height: 48px; padding: 0 8px 0 18px; border-radius: 16px; background: var(--raised); box-shadow: 0 14px 44px #0008; font-weight: 500; overflow: hidden; }
  b { font-weight: 600; font-variant-numeric: tabular-nums; }
  button { height: 34px; padding: 0 14px; border-radius: 11px; font-weight: 600; } button:hover { background: var(--hover); }
  i { position: absolute; left: 0; bottom: 0; height: 3px; background: var(--marigold); transition: width .3s; }
</style>
