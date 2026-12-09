<script>
  // Review: the marks, and what was found that may want cutting.
  import { app, ui, skipped, C, KIND, clock, secs, toEdit, kept, change, load, reviewDo } from "./core.svelte.js";

  let P = $derived(app.P);
  const act = (e, i, what) => { e.stopPropagation(); ui.review = i; reviewDo(what, P.items[i]); };
  const count = kind => P.items.filter(x => x.kind === kind).length;
  const cutAll = kind => change("/api/cut", { chunks: P.items.filter(it => it.kind === kind).map(it => [it.first, it.last]), why: KIND[kind][2] });
  function unskip() { skipped.clear(); localStorage.removeItem("skipped:" + P.folder); load(); }
</script>

{#each P.items as it, i}
  {#if i === 0 || P.items[i - 1].kind !== it.kind}
    {@const n = count(it.kind)}
    <div class="group"><i style:background={C[KIND[it.kind][1]]}></i><span>{KIND[it.kind][0]}</span><span class="n grow">{n}</span>
      {#if (it.kind === "false_start" || it.kind === "cue") && n > 1}<button class="tx" onclick={() => cutAll(it.kind)}>Cut all</button>{/if}</div>
  {/if}
  <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
  <div class="card" class:at={i === ui.review} data-i={i} onclick={e => act(e, i, "show")}>
    {#if it.kind === "mark"}
      <div class="head"><span class="mono">{clock(toEdit(it.at))}</span><span>source {clock(it.at)}</span></div>
      <input type="text" value={it.note} placeholder="Note" aria-label="Note" onclick={e => act(e, i, "at")}
        onchange={e => change("/api/mark", { at: it.at, note: e.target.value })} onkeydown={e => { if (e.key === "Enter") e.target.blur(); }}>
      <div class="foot"><button class="tx" onclick={e => act(e, i, "play")}>Play</button><button class="tx" onclick={e => act(e, i, "remove")}>Remove</button></div>
    {:else}
      {@const run = kept(it.first, it.last)}
      <div class="head"><span class="mono">{clock(toEdit(it.at))}</span><span>{run.length} {run.length > 1 ? "lines" : "line"} · {secs(P.chunks[it.last - 1].e - it.at)}</span></div>
      <p class:old={it.keep}>{run.map(c => c.t).join(" ")}</p>{#if it.keep}<p>{P.chunks[it.keep - 1].t}</p>{/if}
      <div class="foot"><button class="tx" onclick={e => act(e, i, "play")}>Play</button><button class="tx" onclick={e => act(e, i, "skip")}>Skip</button>
        <button class="tx go" onclick={e => act(e, i, it.kind === "slow" ? "split" : "cut")}>{it.kind === "slow" ? "Split" : "Cut"}</button></div>
    {/if}
  </div>
{:else}
  <div class="empty">Nothing to review.</div>
{/each}
{#if skipped.size}<div class="empty"><button class="btn small" onclick={unskip}>Show {skipped.size} skipped</button></div>{/if}
