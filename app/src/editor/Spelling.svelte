<script>
  // Spelling: the words the reading model finds written wrong.
  import { app, change, ui, clock, seekTo, toEdit } from "./core.svelte.js";
  import { spellDo } from "./menus.js";
  import Icon from "../ui/Icon.svelte";

  const KINDS = { spelling: "Written wrong", script: "In another script", fixed: "Fixed" };
  let P = $derived(app.P), sp = $derived(P.spelling);
  let reader = $derived(P.reader ? "Read by " + P.reader.split("/").pop() + " on Groq" : "Read by the model on this computer");
  let titles = $derived(P.titles ?? []);
  const word = (t, to) => change("api/spell", { title: t.word, to });
  const PLACE = { caption: "Caption", title: "Title", name: "Name" };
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
    {#if P.spells.every(f => f.to) && titles.every(t => t.to)}<p class="none">No word looks wrong.</p>{/if}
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
    {#if titles.length}<div class="ghead">Titles<small>{titles.length}</small></div>
      {#each titles as t (t.word)}<div class="word">
        <div class="prow"><time>{t.at[0].t == null ? "" : clock(toEdit(t.at[0].t), 0)}</time><span class="grow say"><s>{t.word}</s> <Icon name="right" size={14} /> <b>{t.to || t.fixes[0]}</b></span>
          {#if t.to}<button class="quiet" onclick={() => word(t)}>Put back</button>{:else}<button class="quiet strong" title={t.at.length > 1 ? `In all ${t.at.length} places` : null} onclick={() => word(t, t.fixes[0])}>Fix{t.at.length > 1 ? " " + t.at.length : ""}</button>{/if}</div>
        <div class="where">{#each t.at as x (x.key)}<button class="say" disabled={x.t == null} title="{PLACE[x.at]}. Go there" onclick={() => seekTo(x.t)}>{x.before}<b>{x.found}</b>{x.after}</button>{/each}
          {#if !t.to}<div class="foot"><input class="txt say" placeholder="Write it" aria-label="Another correction" onkeydown={e => { if (e.key === "Enter" && e.target.value.trim()) word(t, e.target.value.trim()); }}><button class="quiet" onclick={() => change("api/spell", { skip: t.word })}>It is right</button></div>{/if}</div>
      </div>{/each}{/if}
    {#if sp.skipped}<button class="quiet" onclick={() => spellDo("unskip")}><Icon name="eye" size={16} />Show {sp.skipped} you left as they are</button>{/if}
  {/if}
</div>

<style>
  button.ghead { width: 100%; min-height: 40px; padding: 6px 10px; margin-top: 6px; border-radius: 13px; text-align: left; } button.ghead:hover { background: color-mix(in srgb, var(--raised) 55%, transparent); color: var(--text); }
  .word { border-radius: 14px; } .word.at { background: var(--raised); } .word.at .prow { background: none; }
  .prow span { font-size: 16px; } s { color: var(--dim); text-decoration-color: var(--red); } .prow :global(svg) { display: inline; vertical-align: -2px; color: var(--faint); } b { font-weight: 600; }
  .open { padding: 2px 12px 12px 62px; } .open .chips { gap: 6px; } .open .chips button { background: var(--hover); font-size: 16px; } .open .first { background: var(--marigold) !important; color: var(--on-marigold); }
  .where { padding: 0 12px 10px 62px; display: grid; gap: 2px; } .where > button { text-align: left; color: var(--dim); font-size: 14.5px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; } .where > button:hover:enabled { color: var(--text); }
  .foot { display: flex; align-items: center; gap: 2px; margin-top: 8px; } .foot .txt { height: 34px; background: var(--page); flex: 1; }
</style>
