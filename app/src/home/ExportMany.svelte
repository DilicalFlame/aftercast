<script>
  // Several projects exported one after the other, each as the kinds of file chosen here.
  import { SvelteSet } from "svelte/reactivity";
  import { api } from "../lib/api.js";
  import { seriesOf, stands, title } from "../lib/projects.js";
  import { clock } from "../lib/time.js";
  import { fail, say } from "../shell/shell.svelte.js";
  import Dialog from "../ui/Dialog.svelte";
  import Icon from "../ui/Icon.svelte";

  let { close } = $props();
  let H = $state.raw(null), kinds = $state.raw([]), asks = new SvelteSet(["youtube"]), some = new SvelteSet(), busy = $state(false);
  let series = $derived(seriesOf(H)), all = $derived((H?.projects ?? []).filter(p => p.lines && !p.live && !p.rehearsal).toSorted((a, b) => b.touched - a.touched));
  api("/api/projects").then(g => (H = g), fail);
  api("/api/jobs/presets").then(g => (kinds = g.presets), fail);
  const turn = (set, v) => (set.has(v) ? set.delete(v) : set.add(v));
  async function go() {
    busy = true;
    try { await api("/api/jobs/add", { projects: [...some], asks: [...asks].map(preset => ({ preset })) }); say(some.size > 1 ? `${some.size} projects are being exported` : "It is being exported"); close(); }
    catch (e) { fail(e); busy = false; }
  }
</script>

<Dialog label="Export several projects" width={640} {close}>
  <div class="all">
    <h2>Export several projects</h2>
    <div class="chips">{#each kinds.filter(k => !k.more) as k (k.id)}<button aria-pressed={asks.has(k.id)} title={k.for} onclick={() => turn(asks, k.id)}>{k.name}</button>{/each}</div>
    <div class="list">
      {#each all as p (p.name)}
        <button role="checkbox" aria-checked={some.has(p.name)} onclick={() => turn(some, p.name)}><i>{#if some.has(p.name)}<Icon name="check" size={15} />{/if}</i><b>{title(p, series)}</b><small>{series.get(p.series)?.name ?? ""}{p.seconds ? ", " + clock(p.seconds) : ""}</small><em>{stands(p).say}</em></button>
      {:else}<p>{H ? "No project is ready to export" : "Looking"}</p>{/each}
    </div>
    <div class="foot"><button class="btn raised bare" onclick={() => { if (some.size === all.length) some.clear(); else all.forEach(p => some.add(p.name)); }}>{some.size && some.size === all.length ? "None" : "All of them"}</button>
      <button class="btn next" disabled={busy || !some.size || !asks.size} onclick={go}><Icon name="up" />Export{some.size > 1 ? ` ${some.size} projects` : ""}</button></div>
  </div>
</Dialog>

<style>
  .all { padding: 27px 32px 26px; } h2 { font-size: 28px; padding-right: 50px; margin-bottom: 16px; } .chips { margin: 0 -6px 12px; }
  .list { height: min(380px, 50vh); overflow: auto; margin: 0 -12px; } .list p { padding: 12px; color: var(--dim); }
  .list button { display: flex; align-items: center; gap: 12px; width: 100%; height: 46px; padding: 0 12px; border-radius: 12px; text-align: left; } .list button:hover { background: var(--raised); }
  i { width: 22px; height: 22px; border-radius: 7px; border: 2px solid var(--faint); display: grid; place-items: center; flex: none; } [aria-checked="true"] i { background: var(--text); border-color: var(--text); color: var(--page); }
  b { font-weight: 600; min-width: 0; } b, small { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; } small { flex: 1; color: var(--dim); font-size: 14px; } em { font-style: normal; color: var(--dim); font-size: 14px; white-space: nowrap; }
  .foot { display: flex; justify-content: space-between; margin-top: 18px; }
</style>
