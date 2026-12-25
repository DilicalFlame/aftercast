<script>
  // What is running, over the foot of the page: how far it is, and a way to stop it. What an
  // export or Prepare does is shown in its own place, and Claude's work in its panel.
  import { app, ui, stop, doing, panelShown } from "./core.svelte.js";
  let job = $derived(app.job?.running ? app.job : null);
  let own = $derived(job && (["export", "videos", "video"].includes(job.kind) || (job.kind === "prepare" && ui.view === "prepare") || (job.kind === "assistant" && (ui.view !== "edit" || panelShown("assistant")))));
</script>

{#if job && !own}
  <div class="job" role="status">
    <span>{doing(job)}</span>{#if job.fraction > 0}<b>{Math.round(job.fraction * 100)}%</b>{/if}
    <button onclick={stop}>Stop</button>
    <i style:width="{job.fraction * 100}%"></i>
  </div>
{/if}

<style>
  .job { position: fixed; right: 16px; bottom: 16px; z-index: 30; display: flex; align-items: center; gap: 12px; height: 48px; padding: 0 8px 0 18px; border-radius: 16px; background: var(--raised); box-shadow: 0 14px 44px #0008; font-weight: 500; overflow: hidden; }
  b { font-weight: 600; font-variant-numeric: tabular-nums; }
  button { height: 34px; padding: 0 14px; border-radius: 11px; font-weight: 600; } button:hover { background: var(--hover); }
  i { position: absolute; left: 0; bottom: 0; height: 3px; background: var(--marigold); transition: width .3s; }
</style>
