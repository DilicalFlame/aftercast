<script>
  // Spelling: the words the reading model finds written wrong.
  import { app, ui, C, clock, toEdit } from "./core.svelte.js";
  import { spellDo } from "./menus.js";

  const KINDS = { spelling: ["Misspelt", "accent"], script: ["Other script", "blue"], fixed: ["Corrected", "green"] };
  let P = $derived(app.P), sp = $derived(P.spelling), job = $derived(app.job);
  let reader = $derived(P.reader ? P.reader.split("/").pop() + " on Groq" : "the model on this computer");
  const of = kind => P.spells.filter(f => (f.to ? "fixed" : f.kind) === kind);
  const act = (e, what, f, to) => { e.stopPropagation(); spellDo(what, f, to); };
</script>

{#if job?.running && job.kind === "spelling"}
  <div class="empty">Reading the lines</div>
{:else if !sp.checked}
  <div class="empty"><p>Read by {reader}</p><button class="btn" onclick={() => spellDo("check")}>Check spelling</button></div>
{:else}
  {#if sp.stale}<div class="group"><span class="grow">The lines changed since the check</span><button class="tx go" onclick={() => spellDo("check")}>Check again</button></div>{/if}
  {#each Object.keys(KINDS) as kind}
    {@const list = of(kind)}
    {#if list.length}
      <div class="group"><i style:background={C[KINDS[kind][1]]}></i><span>{KINDS[kind][0]}</span><span class="n grow">{list.length}</span></div>
      {#each list as f (f.id)}
        <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
        <div class="card" class:at={f.id === ui.spell} data-f={f.id} onclick={e => act(e, "show", f)}>
          <div class="head"><span class="mono">{clock(toEdit(f.s))}</span>
            <span><button class="tx" onclick={e => act(e, "play", f)}>Play</button>{#if f.to}<button class="tx" onclick={e => act(e, "back", f)}>Put back</button>{:else}<button class="tx" onclick={e => act(e, "skip", f)}>Skip</button>{/if}</span></div>
          <div class="fixes"><span class="was">{f.word}</span>
            {#if f.to}<span>{f.to}</span>{:else}{#each f.fixes as x, i}<button class="tx" class:go={!i} title={x === f.full ? "As heard on the whole recording" : null} onclick={e => act(e, "fix", f, x)}>{x}</button>{/each}{/if}</div>
        </div>
      {/each}
    {/if}
  {/each}
  {#if !P.spells.length}<div class="empty">No word looks wrong.</div>{/if}
  {#if sp.skipped || !sp.stale}
    <div class="empty">{#if sp.skipped}<button class="btn small" onclick={() => spellDo("unskip")}>Show {sp.skipped} skipped</button>{/if}
      {#if !sp.stale}<button class="btn small" onclick={() => spellDo("check")}>Check again</button>{/if}</div>
  {/if}
{/if}
