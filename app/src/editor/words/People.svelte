<script>
  // Who speaks: found by their voices, given a name, and remembered by the series when asked to.
  import { app, change, clock, playSpan, start, toEdit } from "../core.svelte.js";
  import { menu } from "../pop.js";
  import Choose from "../../ui/Choose.svelte";
  import Dialog from "../../ui/Dialog.svelte";
  import Icon from "../../ui/Icon.svelte";
  import Rename from "../../ui/Rename.svelte";
  let people = $derived(app.P.people ?? []), all = $derived(people.reduce((s, p) => s + p.seconds, 0) || 1);
  let busy = $derived(app.job?.running && app.job.kind === "who"), count = $state(0);
  let naming = $state(0), asking = $state.raw(null); // whose name is written, whose voice would be remembered
  const name = (p, to) => { naming = 0; if (to) change("api/who/name", { n: p.n, name: to }); };
  const label = p => p.name || "Person " + p.n;
  const find = () => start("api/who", { people: count });
  const gone = $derived((app.P.voices ?? []).filter(v => !people.some(p => p.name === v)));
  const more = (e, p) => menu(e, [
    ["Name", () => (naming = p.n)],
    p.known ? ["Forget this voice", () => change("api/who/forget", { name: p.name })] : ["Remember this voice", () => (asking = p), null, false],
    ...(people.length > 1 ? ["-", ...people.filter(o => o !== p).map(o => ["The same as " + label(o), () => change("api/who/lines", { lines: app.P.chunks.filter(c => c.who === p.n).map(c => c.n), n: o.n })])] : []),
  ], { under: e.currentTarget });
</script>

<div class="people">
  {#each people as p (p.n)}
    <div class="one" style:--who="var(--who-{((p.n - 1) % 6) + 1})">
      <i></i>
      {#if naming === p.n}<span class="name"><Rename value={p.name} done={to => name(p, to)} /></span>
      {:else}<button class="name say" class:dim={!p.name} title="Write the name" onclick={() => (naming = p.n)}>{label(p)}</button>{/if}
      {#if p.known}<span class="known" title="This series knows this voice"><Icon name="vol" size={14} /></span>{/if}
      <span class="hear">{#each p.samples as s, k}<button class="go" aria-label="Hear {label(p)}, {k + 1}" title="Hear it, at {clock(toEdit(s[0]), 0)}" onclick={() => playSpan(s[0], s[1])}><Icon name="play" size={13} /></button>{/each}</span>
      <small>{Math.round((100 * p.seconds) / all)}%</small>
      <button class="tool" aria-label="More about {label(p)}" title="More" onclick={e => more(e, p)}><Icon name="more" size={17} /></button>
    </div>
  {/each}
  <div class="foot">
    <button class="quiet strong" disabled={app.job?.running} title="By their voices, on this computer" onclick={find}><Icon name="user" size={16} />{busy ? "Listening" : people.length ? "Find again" : "Find who speaks"}</button>
    <Choose label="How many people" value={count} options={[[0, "However many"], ...[1, 2, 3, 4, 5, 6, 7, 8].map(n => [n, n === 1 ? "1 person" : n + " people"])]} pick={n => (count = n)} />
    {#if gone.length}<button class="quiet" title="Voices this series knows" onclick={e => menu(e, gone.map(v => ["Forget " + v, () => change("api/who/forget", { name: v })]), { under: e.currentTarget })}>{gone.length} more known</button>{/if}
  </div>
</div>

{#if asking}<Dialog label="Remember this voice" width={460} close={() => (asking = null)}><div class="ask">
  <h2>Remember this voice?</h2>
  {#if asking.name}<p>The next recordings of this series then know that it is {asking.name}. What the voice is like is kept as numbers on this computer, and goes nowhere. Ask {asking.name} first. You can have it forgotten here.</p>
    <div class="end"><button class="btn bare" onclick={() => (asking = null)}>No</button><button class="btn next bare" onclick={() => { change("api/who/remember", { n: asking.n }); asking = null; }}>Yes, remember</button></div>
  {:else}<p>Write the name first.</p><div class="end"><button class="btn next bare" onclick={() => { naming = asking.n; asking = null; }}>Write it</button></div>{/if}
</div></Dialog>{/if}

<style>
  .people { padding: 2px 14px 8px; border-bottom: 1px solid var(--line); }
  .one { display: flex; align-items: center; gap: 8px; height: 38px; } i { width: 10px; height: 10px; border-radius: 50%; background: var(--who); flex: none; }
  .name { min-width: 0; flex: 0 1 auto; font-weight: 600; font-size: 16px; text-align: left; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; } button.name:hover { text-decoration: underline 2px var(--who); text-underline-offset: 4px; } span.name { overflow: visible; flex: 1; }
  .known { color: var(--faint); display: grid; } .hear { margin-left: auto; display: flex; gap: 2px; } .go { width: 28px; height: 28px; border-radius: 9px; display: grid; place-items: center; color: var(--dim); } .go:hover { background: var(--hover); color: var(--text); }
  small { color: var(--dim); font-size: 14px; min-width: 38px; text-align: right; font-variant-numeric: tabular-nums; }
  .foot { display: flex; align-items: center; flex-wrap: wrap; gap: 4px; margin-left: -8px; } .foot :global(.choose) { font-weight: 500; }
  .ask { padding: 28px; display: grid; gap: 14px; } .ask p { color: var(--dim); } .end { display: flex; justify-content: flex-end; gap: 8px; }
</style>
