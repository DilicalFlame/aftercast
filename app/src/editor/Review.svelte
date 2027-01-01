<script>
  // Check: what was found that may want cutting, and the marks. The one in hand is shown
  // large in the picture's place (Compare.svelte).
  import { hint } from "../ui/actions.svelte.js";
  import { app, ui, skipped, KIND, clock, toEdit, kept, change, load, reviewDo } from "./core.svelte.js";
  import Icon from "../ui/Icon.svelte";

  let P = $derived(app.P);
  let groups = $derived(Object.keys(KIND).map(kind => [kind, P.items.map((it, i) => [it, i]).filter(([it]) => it.kind === kind)]).filter(g => g[1].length).sort((a, b) => a[1][0][1] - b[1][0][1]));
  let all = $derived(P.items.length + skipped.size);
  const act = (e, i, what) => { e.stopPropagation(); ui.review = i; ui.compare = true; reviewDo(what, P.items[i]); };
  const cutAll = kind => change("api/cut", { chunks: P.items.filter(it => it.kind === kind).map(it => [it.first, it.last]), why: KIND[kind][2] });
  function unskip() { skipped.clear(); localStorage.removeItem("skipped:" + P.folder); load(); }
</script>

<div class="phead"><h2>Check</h2><small>{P.items.length ? P.items.length + " left" : ""}</small></div>
{#if P.items.length && all <= 40}<div class="bar" aria-hidden="true">{#each { length: all } as _, i}<i class:done={i < skipped.size} class:at={i === skipped.size + ui.review}></i>{/each}</div>{/if}
<div class="pbox">
  {#each groups as [kind, list] (kind)}
    <div class="ghead">{KIND[kind][0]}<small>{list.length}</small>
      {#if ["false_start", "cue"].includes(kind) && list.length > 1}<button class="quiet strong" onclick={() => cutAll(kind)}>Cut {list.length === 2 ? "both" : "all"}</button>{/if}</div>
    {#each list as [it, i] (it.key ?? it.at)}
      <!-- svelte-ignore a11y_no_static_element_interactions, a11y_click_events_have_key_events -->
      <div class="prow" class:at={i === ui.review && ui.compare} data-i={i} onclick={e => act(e, i, "show")}>
        <time>{clock(toEdit(it.at), 0)}</time>
        <span class="grow say">{kind === "mark" ? it.note || "Marked" : kept(it.first, it.last).map(c => c.t).join(" ")}</span>
        <button class="go" aria-label="Play it" title="Play it{hint("check-play")}" onclick={e => act(e, i, "play")}><Icon name="play" size={16} /></button>
      </div>
    {/each}
  {:else}
    <div class="none"><b>Nothing left to check.</b></div>
  {/each}
  {#if skipped.size}<button class="quiet" onclick={unskip}><Icon name="eye" size={16} />Show {skipped.size} you kept</button>{/if}
</div>

<style>
  .bar { display: flex; gap: 4px; padding: 6px 18px 2px; } .bar i { flex: 1; height: 5px; border-radius: 3px; background: var(--hover); } .bar .done { background: var(--moss); } .bar .at { background: var(--marigold); }
  .prow span { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-size: 16px; } .prow.at span { font-weight: 600; }
  .go { color: var(--dim); display: grid; place-items: center; width: 28px; height: 28px; border-radius: 9px; } .go:hover { background: var(--hover); color: var(--text); }
</style>
