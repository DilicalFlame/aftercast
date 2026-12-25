<script>
  // The chapters so far, and what happened, newest first.
  import Icon from "../ui/Icon.svelte";
  import { menu } from "../ui/Menu.svelte";
  import { clock } from "../lib/time.js";
  import { L, at, tell } from "./live.svelte.js";
  import { said } from "./happened.js";
  let { name } = $props();
  let v = $derived(L.v), naming = $state(null);
  let own = $derived(new Map(v.state.checkpoints.map(c => [c.title, c])));
  let sent = $derived(v.kind === "rehearse" ? "Not sent" : v.state.last_push ? `${v.chapters.length} on YouTube` : "Not sent yet");
  let log = $derived(v.log.map(e => ({ e, w: said(e) })).filter(x => x.w).toReversed().slice(0, 60));
  const more = (e, c) => c && menu(e, [["Rename", () => (naming = c.cid)], ["Remove it", () => tell("delete_checkpoint", { cid: c.cid }), { bad: true }]]);
  function keep(c, e) { naming = null; const t = e.target.value.trim(); if (t && t !== c.title) tell("edit_checkpoint", { cid: c.cid, title: t }); }
  // One set by the key on the keyboard waits for its name.
  let fresh = $derived(v.state.checkpoints.at(-1));
  $effect(() => { if (fresh?.by === "hotkey" && /^Checkpoint \d+$/.test(fresh.title)) naming = fresh.cid; });
</script>

<section>
  <div class="head"><h2>Chapters</h2><small title={v.chapters.length < 3 ? "YouTube shows chapters from three on" : null}>{sent}</small></div>
  <div class="ch">
    {#each v.chapters as c, i (c.vod_t + c.title)}
      {@const mine = own.get(c.title)}
      <!-- svelte-ignore a11y_no_static_element_interactions -->
      <div class="c" class:now={i === v.chapters.length - 1} oncontextmenu={e => more(e, mine)} ondblclick={() => mine && (naming = mine.cid)}><i></i>
        {#if mine && naming === mine.cid}<!-- svelte-ignore a11y_autofocus --><input autofocus aria-label="Chapter" value={mine.title} maxlength="100" onfocus={e => e.target.select()} onblur={e => keep(mine, e)} onkeydown={e => { if (e.key === "Enter") e.target.blur(); else if (e.key === "Escape") naming = null; }}>
        {:else}<span>{c.title}</span>{/if}<small>{c.ts}</small></div>
    {:else}<button class="btn" onclick={name}><Icon name="flag" size={16} />Start the first one</button>{/each}
  </div>
  <h2 class="what">What happened</h2>
  <div class="log">
    {#each log as { e, w } (e.id)}{@const t = at(v, e.data?.pressed_at ?? e.t)}
      <div><time>{t == null ? "" : clock(t)}</time><Icon name={w[0]} size={15} /><span title={w[1]}>{w[1]}</span></div>
    {/each}
  </div>
</section>

<style>
  section { display: flex; flex-direction: column; min-height: 0; min-width: 0; padding-top: 4px; } .head { display: flex; justify-content: space-between; align-items: center; padding: 0 8px 8px 6px; } h2 { font-size: 20px; } small { color: var(--dim); font-size: 13.5px; }
  .ch { max-height: 45%; overflow: auto; scrollbar-width: none; flex: none; } .c { display: flex; align-items: center; gap: 13px; min-height: 40px; padding: 0 12px; border-radius: 13px; color: var(--dim); font-weight: 500; } .c:hover { background: var(--panel); } .c i { width: 8px; height: 8px; border-radius: 50%; background: var(--faint); flex: none; } .c span { flex: 1; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .now { background: var(--panel); color: var(--text); font-weight: 700; } .now i { width: 11px; height: 11px; margin: 0 -1.5px; background: var(--text); }
  input { flex: 1; min-width: 0; border: 0; border-radius: 8px; padding: 4px 6px; margin-left: -6px; background: var(--hover); outline: 2px solid var(--marigold); }
  .what { padding: 20px 6px 8px; } .log { flex: 1; min-height: 0; overflow: auto; scrollbar-width: none; } .log div { display: grid; grid-template-columns: 58px 16px 1fr; gap: 11px; align-items: center; min-height: 32px; font-size: 14.5px; font-weight: 500; } time { text-align: right; color: var(--dim); font-size: 13.5px; font-variant-numeric: tabular-nums; } .log span { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; } .log :global(svg) { color: var(--dim); }
</style>
