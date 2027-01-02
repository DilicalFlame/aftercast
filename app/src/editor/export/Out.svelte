<script>
  // After an export: put it on YouTube, as private and only after a yes, or take the file and its
  // words to another place by hand.
  import { api, app, start, toast, ui, fail } from "../core.svelte.js";
  import Icon from "../../ui/Icon.svelte";
  import { have, loadPlaces } from "./want.svelte.js";
  let asked = $state.raw(null), ready = $derived(have.places.filter(p => p.ready)), sends = $derived(!!app.job?.running && app.job.kind === "post");
  $effect(() => { if (!sends) loadPlaces(); });
  const ask = p => api("api/exports/places", { id: ui.film, place: p.id }).then(got => (asked = { ...got, place: p }), fail);
  const yes = () => { const place = asked.place.id; asked = null; start("api/exports/places", { id: ui.film, place, yes: true }); };
  const copy = p => navigator.clipboard.writeText(p.words).then(() => toast("The words are copied"), fail);
</script>

{#if ready.length}
  <h3>Put it out</h3>
  {#each ready as p (p.id)}
    <div class="row"><b>{p.name}</b>
      {#if p.up}<a class="quiet strong" href="https://studio.youtube.com/video/{p.up}/edit" target="_blank" title="It is there as private. Make it public in YouTube Studio">It is there<Icon name="out" size={15} /></a>
      {:else if p.login}<button class="quiet strong" disabled={sends} onclick={() => ask(p)}>{sends ? `Sending ${Math.round((app.job.fraction ?? 0) * 100)}%` : "Put it there"}</button>
      {:else}<button class="quiet strong" disabled={!p.words} title={p.words} onclick={() => copy(p)}>Copy the words</button><a class="quiet strong" href={p.site} target="_blank" title="Open {p.name} and drop the file there">Open<Icon name="out" size={15} /></a>{/if}</div>
    {#each p.wrong as w}<p class="wrong">{w}</p>{/each}
    {#if asked?.place.id === p.id}
      <div class="ask"><b title={asked.title}>{asked.title}</b>{#if asked.words}<p class="say">{asked.words}</p>{/if}
        {#if asked.cost > asked.left}<p>YouTube takes no more from this app today. It can go up tomorrow.</p><button class="btn small" onclick={() => (asked = null)}>All right</button>
        {:else}<p>It goes up as private: only you can see it. You make it public in YouTube Studio.</p><div><button class="btn small next" onclick={yes}>Yes, put it there</button><button class="btn small" onclick={() => (asked = null)}>No</button></div>{/if}</div>
    {/if}
  {/each}
{/if}

<style>
  h3 { font: 700 16px var(--head); margin: 12px 2px 4px; } .row { display: flex; align-items: center; min-height: 36px; margin-left: 2px; } .row b { flex: 1; font-weight: 600; } .wrong { margin: 0 2px 6px; color: var(--marigold-text); font-size: 14px; } a { text-decoration: none; }
  .ask { background: var(--raised); border-radius: 14px; padding: 12px 14px; margin: 4px 0 10px; } .ask b { display: block; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; } .ask p { margin: 6px 0 10px; color: var(--dim); font-size: 14.5px; } .ask .say { max-height: 88px; overflow: auto; white-space: pre-wrap; } .ask div { display: flex; gap: 6px; }
</style>
