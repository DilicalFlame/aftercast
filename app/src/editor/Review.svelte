<script>
  // Check: what was found that may want cutting, and the marks. The one in hand is shown
  // large in the picture's place (Compare.svelte).
  import { hint } from "../ui/actions.svelte.js";
  import { cutFillers, app, ui, skipped, KIND, clock, toEdit, kept, change, load, reviewDo } from "./core.svelte.js";
  import Icon from "../ui/Icon.svelte";
  import Fast from "./captions/Fast.svelte";
  import Sounds from "./captions/Sounds.svelte";
  import Faults from "./check/Faults.svelte";
  import { caps } from "./captions.svelte.js";
  import { filmOf } from "./core.svelte.js";

  let P = $derived(app.P);
  let groups = $derived(Object.keys(KIND).map(kind => [kind, P.items.map((it, i) => [it, i]).filter(([it]) => it.kind === kind)]).filter(g => g[1].length).sort((a, b) => a[1][0][1] - b[1][0][1]));
  let all = $derived(P.items.length + skipped.size);
  let quick = $derived(filmOf(ui.film)?.item.captions !== false && (caps.limits[0] !== 15 || caps.all.some(c => c.level)));
  const act = (e, i, what) => { e.stopPropagation(); ui.review = i; ui.compare = true; reviewDo(what, P.items[i]); };
  const cutAll = kind => change("api/cut", { chunks: P.items.filter(it => it.kind === kind).map(it => [it.first, it.last]), why: KIND[kind][2] });
  function unskip() { skipped.clear(); localStorage.removeItem("skipped:" + P.folder); load(); }
</script>

<div class="phead"><h2>Check</h2><small>{P.items.length ? P.items.length + " left" : ""}</small></div>
{#if P.items.length && all <= 40}<div class="bar" aria-hidden="true">{#each { length: all } as _, i}<i class:done={i < skipped.size} class:at={i === skipped.size + ui.review}></i>{/each}</div>{/if}
<div class="pbox">
  <Faults />
  {#each groups as [kind, list] (kind)}
    <div class="ghead">{KIND[kind][0]}<small>{list.length}</small>
      {#if ["false_start", "cue"].includes(kind) && list.length > 1}<button class="quiet strong" onclick={() => cutAll(kind)}>Cut {list.length === 2 ? "both" : "all"}</button>{/if}
      {#if kind === "filler"}{@const sure = list.filter(([it]) => it.sure).map(x => x[0])}{#if sure.length && sure.length < list.length}<button class="quiet strong" title="Those that mean nothing there" onclick={() => cutFillers(sure)}>Cut {sure.length} sure</button>{/if}{#if list.length > 1}<button class="quiet strong" onclick={() => cutFillers(list.map(x => x[0]))}>Cut all</button>{/if}{/if}</div>
    {#each list as [it, i] (it.key ?? it.at)}
      <!-- svelte-ignore a11y_no_static_element_interactions, a11y_click_events_have_key_events -->
      <div class="prow" class:at={i === ui.review && ui.compare} data-i={i} onclick={e => act(e, i, "show")}>
        <time>{clock(toEdit(it.at), 0)}</time>
        <span class="grow say">{#if kind === "filler"}{@const c = P.chunks[it.first - 1]}{#each c.w as w}{@const in_ = w[1] >= it.range[0] && w[2] <= it.range[1] + 0.02}{#if in_ || Math.abs(w[1] - it.range[0]) < 3}{#if in_}<b class:sure={it.sure}>{w[0]}</b>{:else}{w[0]}{/if}{" "}{/if}{/each}{:else}{kind === "mark" ? it.note || "Marked" : kept(it.first, it.last).map(c => c.t).join(" ")}{/if}</span>
        <button class="go" aria-label="Play it" title="Play it{hint("check-play")}" onclick={e => act(e, i, "play")}><Icon name="play" size={16} /></button>
      </div>
    {/each}
  {:else}
    {#if !quick}<div class="ghead">What was said</div><p class="fine">Nothing left to check</p>{/if}
  {/each}
  {#if quick}<Fast />{/if}
  <Sounds />
  {#if skipped.size}<button class="quiet" onclick={unskip}><Icon name="eye" size={16} />Show {skipped.size} you kept</button>{/if}
</div>

<style>
  .bar { display: flex; gap: 4px; padding: 6px 18px 2px; } .bar i { flex: 1; height: 5px; border-radius: 3px; background: var(--hover); } .bar .done { background: var(--moss); } .bar .at { background: var(--marigold); }
  .prow span { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-size: 16px; } .prow.at span { font-weight: 600; }
  .prow b { font-weight: 600; color: var(--dim); } .prow .sure { color: var(--marigold-text); }
  .fine { margin: 0 12px 10px; color: var(--dim); font-size: 15px; }
  .go { color: var(--dim); display: grid; place-items: center; width: 28px; height: 28px; border-radius: 9px; } .go:hover { background: var(--hover); color: var(--text); }
</style>
