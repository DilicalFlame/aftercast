<script>
  // Spelling: the words the reading model finds written wrong.
  import { app, ui, clock, toEdit } from "./core.svelte.js";
  import { spellDo } from "./menus.js";
  import Icon from "../ui/Icon.svelte";

  const KINDS = { spelling: "Written wrong", script: "In another script", fixed: "Fixed" };
  let P = $derived(app.P), sp = $derived(P.spelling);
  let reader = $derived(P.reader ? "Read by " + P.reader.split("/").pop() + " on Groq" : "Read by the model on this computer");
  const of = kind => P.spells.filter(f => (f.to ? "fixed" : f.kind) === kind);
  const act = (e, what, f, to) => { e.stopPropagation(); spellDo(what, f, to); };
</script>

<div class="phead"><h2>Spelling</h2>
  {#if sp.checked && !ui.checking}<button class="quiet" class:strong={sp.stale} title={sp.stale ? "The lines changed since. " + reader : reader} onclick={() => spellDo("check")}><Icon name="redo" size={16} />Check again</button>{/if}</div>
<div class="pbox">
  {#if ui.checking}<p class="none">Reading the lines</p>
  {:else if !sp.checked}
    <div class="none"><button class="btn small raised bare" title={reader} onclick={() => spellDo("check")}>Check the spelling</button></div>
  {:else}
    {#if P.spells.every(f => f.to)}<p class="none">No word looks wrong.</p>{/if}
    {#each Object.keys(KINDS) as kind}
      {@const list = of(kind)}
      {#if list.length}
        {#if kind === "fixed"}<button class="ghead" aria-expanded={ui.fixed} onclick={() => (ui.fixed = !ui.fixed)}>{KINDS[kind]}<small>{list.length}</small><Icon name={ui.fixed ? "down" : "right"} size={16} /></button>
        {:else}<div class="ghead">{KINDS[kind]}<small>{list.length}</small></div>{/if}
        {#each kind === "fixed" && !ui.fixed ? [] : list as f (f.id)}
          {@const at = f.id === ui.spell}
          <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
          <div class="word" class:at data-f={f.id} onclick={e => act(e, "show", f)}>
            <div class="prow">
              <time>{clock(toEdit(f.s), 0)}</time>
              <span class="grow say"><s>{f.word}</s> <Icon name="right" size={14} /> <b>{f.to || f.fixes[0]}</b></span>
              {#if f.to}<button class="quiet" onclick={e => act(e, "back", f)}>Put back</button>{:else if !at}<button class="quiet strong" onclick={e => act(e, "fix", f, f.fixes[0])}>Fix</button>{/if}
            </div>
            {#if at && !f.to}
              <div class="open">
                <div class="chips">{#each f.fixes as x, i}<button class="say" class:first={!i} title={x === f.full ? "As heard on the whole recording" : null} onclick={e => act(e, "fix", f, x)}>{x}</button>{/each}</div>
                <div class="foot">
                  <input class="txt say" placeholder="Write it" aria-label="Another correction" onclick={e => e.stopPropagation()} onkeydown={e => { if (e.key === "Enter" && e.target.value.trim()) act(e, "fix", f, e.target.value.trim()); }}>
                  <button class="quiet" onclick={e => act(e, "play", f)}><Icon name="play" size={15} />Hear it</button>
                  <button class="quiet" onclick={e => act(e, "skip", f)}>It is right</button>
                </div>
              </div>
            {/if}
          </div>
        {/each}
      {/if}
    {/each}
    {#if sp.skipped}<button class="quiet" onclick={() => spellDo("unskip")}><Icon name="eye" size={16} />Show {sp.skipped} you left as they are</button>{/if}
  {/if}
</div>

<style>
  button.ghead { width: 100%; min-height: 40px; padding: 6px 10px; margin-top: 6px; border-radius: 13px; text-align: left; } button.ghead:hover { background: color-mix(in srgb, var(--raised) 55%, transparent); color: var(--text); }
  .word { border-radius: 14px; } .word.at { background: var(--raised); } .word.at .prow { background: none; }
  .prow span { font-size: 16px; } s { color: var(--dim); text-decoration-color: var(--red); } .prow :global(svg) { display: inline; vertical-align: -2px; color: var(--faint); } b { font-weight: 600; }
  .open { padding: 2px 12px 12px 62px; } .open .chips { gap: 6px; } .open .chips button { background: var(--hover); font-size: 16px; } .open .first { background: var(--marigold) !important; color: var(--on-marigold); }
  .foot { display: flex; align-items: center; gap: 2px; margin-top: 8px; } .foot .txt { height: 34px; background: var(--page); flex: 1; }
</style>
