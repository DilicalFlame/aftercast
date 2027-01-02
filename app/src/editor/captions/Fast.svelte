<script>
  // In Check: the captions that are hard to read in their time, and what would make each easier.
  import Choose from "../../ui/Choose.svelte";
  import { api, clock, doSeq, fail, seekTo, toEdit } from "../core.svelte.js";
  import { caps, halve, loadCaptions, shorter, SPEED, withClip, write } from "../captions.svelte.js";
  let all = $derived(caps.all.filter(c => c.level).sort((a, b) => b.level - a.level || a.at - b.at));
  let at = $state(null), ways = $state.raw(null), asking = $state(false); // the one that is open, by its second
  const limit = n => api("api/settings", { reading: n }).then(loadCaptions, fail);
  const open = c => { at = at === c.at ? null : c.at; ways = null; seekTo(c.at); };
  const say = (c, text) => { if (text.trim()) withClip(c, x => write(x, text)); ways = null; at = null; };
  async function ask(c) { asking = true; ways = []; const got = await shorter(c); asking = false; if (at === c.at) ways = got; }
</script>

{#if all.length || caps.limits[0] !== 15}
  <div class="ghead">Quick to read<small>{all.length}</small><span class="from" title="Letters a second from which on a caption counts as quick, in this series"><Choose label="Quick from" value={Math.round(caps.limits[0])} options={[12, 15, 17, 20, 24].map(n => [n, `From ${n} a second`])} pick={limit} /></span></div>
  {#each all as c (c.at)}
    <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
    <div class="one" class:open={at === c.at}>
      <div class="prow" title="{c.text}\n{SPEED[c.level]}" onclick={() => open(c)}><time>{clock(toEdit(c.at), 0)}</time><span class="grow say">{c.text}</span><b class="l{c.level}">{Math.round(c.pace)}</b></div>
      {#if at === c.at}<div class="do">
        <div class="row"><button class="quiet strong" disabled={!c.hold} title={c.hold ? "It stays until it can be read" : "The next one comes right after it"} onclick={() => withClip(c, x => doSeq({ do: "hold", ids: [x.id], len: c.hold }))}>Hold longer</button>
          <button class="quiet strong" title="Two captions, one after the other" onclick={() => withClip(c, halve)}>Split</button>
          <button class="quiet strong" disabled={asking} title="Claude says it in fewer letters, and you choose" onclick={() => ask(c)}>{asking ? "Asking Claude" : "Shorten"}</button></div>
        {#if ways}{#each ways as w}<button class="way say" title="{Math.round(w.pace)} letters a second" onclick={() => say(c, w.text)}><span>{w.text}</span><b class="l{w.level}">{Math.round(w.pace)}</b></button>{/each}
          <input class="txt say" aria-label="Shorter, in your words" placeholder="Shorter, in your words" onkeydown={e => { if (e.key === "Enter") say(c, e.target.value); }}>{/if}
      </div>{/if}
    </div>
  {/each}
{/if}

<style>
  .ghead { display: flex; align-items: center; } .from { margin-left: auto; font-size: 14px; } .from :global(.choose) { height: 30px; font-weight: 500; }
  .one { border-radius: 14px; } .one.open { background: var(--raised); } .open .prow { background: none; }
  .prow span { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-size: 16px; } .prow b { font-weight: 600; font-variant-numeric: tabular-nums; min-width: 22px; text-align: right; }
  .l1 { color: var(--marigold-text); } .l2 { color: var(--red); }
  .do { padding: 0 12px 12px 52px; display: grid; gap: 6px; } .row { display: flex; flex-wrap: wrap; margin-left: 0; } .way { display: flex; justify-content: space-between; gap: 8px; text-align: left; padding: 7px 12px; border-radius: 11px; background: var(--hover); } .way:hover { background: var(--marigold); color: var(--on-marigold); } .txt { height: 34px; background: var(--page); }
</style>
