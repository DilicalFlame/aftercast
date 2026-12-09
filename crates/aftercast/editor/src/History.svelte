<script>
  // History: the pause rule and every edit, the newest first.
  import { app, secs, lineAt, change, seekTo, reveal } from "./core.svelte.js";

  let P = $derived(app.P), p = $derived(P.pauses);
  let rule = $derived(p.max_s == null ? "Pauses as recorded" : p.speed ? `Pauses beyond ${p.max_s} s play ${p.speed}x faster` : `Pauses at most ${p.max_s} s`);
  const go = s => { seekTo(s); reveal(lineAt(s) || 1, true); };
</script>

<div class="item"><div class="grow">{rule}{#if p.own.length} <small>· {p.own.length} with their own rule</small>{/if}</div></div>
{#if P.lines_before}<div class="item"><div class="grow">Lines found again or split</div><button class="tx" onclick={() => change("/api/lines/undo", {})}>Undo</button></div>{/if}
{#each [...P.ops].reverse() as o (o.id)}
  <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
  <div class="item"><div class="grow" data-seek={o.ranges[0][0]} onclick={() => go(o.ranges[0][0])}>{o.why} <small>· {o.ranges.length} {o.ranges.length > 1 ? "places" : "place"} · {secs(o.seconds)}</small></div>
    <button class="tx" data-undo={o.id} onclick={() => change("/api/undo", { id: o.id })}>Undo</button></div>
{:else}
  <div class="empty">No cuts yet.</div>
{/each}
