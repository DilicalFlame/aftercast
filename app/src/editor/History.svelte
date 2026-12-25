<script>
  // History: every change of the lines and cuts, the newest first; each can be taken back
  // by itself, and any line of it is a place to go back to.
  import { app, secs, clock, toEdit, lineAt, change, seekTo, reveal, api, fail, toast, apply, loadSeq, stepBack } from "./core.svelte.js";
  import Icon from "../ui/Icon.svelte";

  let P = $derived(app.P), p = $derived(P.pauses);
  let rule = $derived(p.max_s == null ? "Pauses as recorded" : p.speed ? `Pauses beyond ${p.max_s} s play ${p.speed}x faster` : `Pauses at most ${p.max_s} s`);
  let tab = $state("all"), got = $state.raw([]);
  // Every version of the edit: a click goes back to it, and those after it stay in the list.
  $effect(() => { app.P; app.Q; api("api/versions").then(x => (got = x.versions), fail); });
  async function back(v) { try { apply(await api("api/versions", { at: v.at })); await loadSeq(); toast("Restored. Ctrl Z takes it back."); } catch (e) { fail(e); } }
  const day = t => { const d = new Date(t), n = Math.round((new Date().setHours(0, 0, 0, 0) - new Date(t).setHours(0, 0, 0, 0)) / 864e5); return n === 0 ? "Today" : n === 1 ? "Yesterday" : d.toLocaleDateString([], { day: "numeric", month: "long" }); };
  const hour = t => new Date(t).toLocaleTimeString([], { hour: "numeric", minute: "2-digit" });
  const go = o => { const s = o.ranges[0][0]; seekTo(s); reveal(lineAt(s) || 1, true); };
  const WHY = { cut: "Cut", retake: "Said twice", "said twice": "Said twice", "false start": "False start", cue: "Cue word", mumble: "Mumbled", silence: "Silenced", restore: "Put back" };
  const name = o => WHY[o.why] ?? o.why[0].toUpperCase() + o.why.slice(1);
</script>

<div class="phead"><h2>History</h2>
  <button class="tool" title="Undo (Ctrl Z)" aria-label="Undo" onclick={() => stepBack(false)}><Icon name="undo" size={18} /></button>
  <button class="tool" title="Redo (Ctrl Shift Z)" aria-label="Redo" onclick={() => stepBack(true)}><Icon name="redo" size={18} /></button></div>
<div class="chips"><button aria-pressed={tab === "all"} onclick={() => (tab = "all")}>Every change</button><button aria-pressed={tab === "cuts"} onclick={() => (tab = "cuts")}>Cuts <small>{P.ops.length}</small></button></div>
<div class="pbox">
  {#if tab === "cuts"}
    {#each [...P.ops].reverse() as o (o.id)}
      <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
      <div class="prow" data-op={o.id} data-seek={o.ranges[0][0]} onclick={() => go(o)}>
        <time>{clock(toEdit(o.ranges[0][0]), 0)}</time>
        <span class="grow"><b>{name(o)}</b><small>{o.ranges.length > 1 ? o.ranges.length + " places, " : ""}{secs(o.seconds)}</small></span>
        <button class="quiet" onclick={e => { e.stopPropagation(); change("api/undo", { id: o.id }); }}>Put back</button>
      </div>
    {:else}<p class="none">No cuts yet.</p>{/each}
    {#if P.lines_before}<div class="prow"><time></time><span class="grow"><b>Lines found again or split</b></span><button class="quiet" onclick={() => change("api/lines/undo", {})}>Put back</button></div>{/if}
    <div class="prow still"><time></time><span class="grow"><b>{rule}</b>{#if p.own.length}<small>{p.own.length} set by hand</small>{/if}</span></div>
  {:else}
    {#each got as v, i (v.at)}
      {#if !i || day(got[i - 1].at) !== day(v.at)}<div class="ghead">{day(v.at)}</div>{/if}
      <button class="prow" class:at={v.now} title={v.now ? null : "Back to this. Nothing after it is lost"} onclick={() => !v.now && back(v)}>
        <span class="grow"><b>{v.what}</b></span><small>{v.now ? "You are here" : hour(v.at)}</small></button>
    {:else}<p class="none">Nothing changed yet.</p>{/each}
  {/if}
</div>

<style>
  .chips { padding: 2px 12px 4px; }
  .prow span { display: grid; } b { font-weight: 500; } small { color: var(--dim); font-size: 13.5px; } .still { cursor: default; } .still:hover { background: none; }
  .prow .quiet { opacity: 0; } .prow:hover .quiet, .prow .quiet:focus-visible { opacity: 1; }
</style>
