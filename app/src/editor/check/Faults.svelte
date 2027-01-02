<script>
  // In Check: what may be wrong with the picture, the sound and the files. A click goes there.
  import { app, clock, ui } from "../core.svelte.js";
  import Icon from "../../ui/Icon.svelte";
  import { faults, goTo, lookFaults, mean, putRight, shown, watch } from "./faults.svelte.js";
  const ICON = { black: "film", still: "pause", silent: "mute", loud: "vol", flash: "sun", missing: "folder", empty: "cc", edge: "text", secret: "key" };
  let all = $derived(shown()), at = $state(""), runs = $derived(!!app.job?.running && app.job.kind === "check");
  // Looked at again when the edit or the timeline changed, and when it was looked through.
  $effect(() => { app.P; app.Q?.seq; if (!runs) { const t = setTimeout(lookFaults, 300); return () => clearTimeout(t); } });
  const open = f => { at = at === f.key ? "" : f.key; goTo(f); };
</script>

<div class="ghead">Before you export<small>{all.length || ""}</small>
  {#if runs}<span class="far">{Math.round((app.job.fraction ?? 0) * 100)}%</span>{:else}<button class="quiet strong" disabled={!!app.job?.running} title="Makes it small and looks through it once: black, still, silent, loud, flashing" onclick={watch}>{faults.watched ? "Look again" : "Look through it"}</button>{/if}</div>
{#each all as f (f.key)}
  <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
  <div class={["one", { open: at === f.key }]}>
    <div class="prow" title={f.words} onclick={() => open(f)}><time>{clock(f.at, 0)}</time><i class={{ serious: f.serious }}><Icon name={ICON[f.kind] ?? "warn"} size={17} /></i><span class="grow">{f.words}</span></div>
    {#if at === f.key}<div class="do">{#if f.fix}<button class="quiet strong" onclick={() => putRight(f)}>{f.fix.label}</button>{/if}<button class="quiet strong" title="Not said again" onclick={() => mean(f)}>It is meant</button></div>{/if}
  </div>
{:else}<p>{runs ? "Looking through it" : faults.watched ? "Nothing looks wrong" : "The files and titles are fine. The picture and the sound were not looked through yet"}</p>{/each}

<style>
  .ghead { display: flex; align-items: center; } .ghead .quiet, .far { margin-left: auto; } .far { color: var(--dim); font-size: 14px; font-variant-numeric: tabular-nums; padding: 0 10px; }
  .one { border-radius: 14px; } .one.open { background: var(--raised); } .open .prow { background: none; } .prow span { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-size: 16px; } .open .prow span { white-space: normal; }
  i { color: var(--dim); display: grid; } i.serious { color: var(--red); } .do { display: flex; padding: 0 12px 10px 52px; } p { margin: 0 12px 10px; color: var(--dim); font-size: 15px; }
</style>
