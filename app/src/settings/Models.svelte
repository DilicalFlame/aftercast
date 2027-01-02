<script>
  // The models on this computer: what each is for, how big it is, fetched and removed.
  import { api } from "../lib/api.js";
  import { size } from "../lib/projects.js";
  import { fail } from "../shell/shell.svelte.js";
  import Icon from "../ui/Icon.svelte";
  let got = $state.raw(null), sure = $state(""); // the one that is asked about once more
  const look = () => api("/api/models").then(g => (got = g), fail);
  look();
  let coming = $derived(got?.models.some(m => m.coming != null));
  $effect(() => { if (!coming) return; const t = setInterval(look, 600); return () => clearInterval(t); });
  async function change(id, remove) { sure = ""; try { got = await api("/api/models", { id, remove }); } catch (e) { fail(e); } }
</script>

{#if got}
  {#if got.error}<p class="red">{got.error}</p>{/if}
  {#each got.models as m (m.id)}
    <div class="pref" title="{m.name}. Licence: {m.licence}"><span class="name">{m.use}<small>{m.name}</small></span><span class="size">{size(m.size)}</span>
      {#if m.coming != null}<b class="way">{Math.round(m.coming * 100)}%</b>
      {:else if sure === m.id}<button class="way red" onclick={() => change(m.id, true)} onblur={() => (sure = "")}>Remove it</button>
      {:else if m.here}<button class="way here" title="Here. Click to remove it" disabled={got.busy} onclick={() => (sure = m.id)}><Icon name="check" size={16} />Here</button>
      {:else}<button class="way get" title="Fetch it now. It is fetched by itself when something needs it and you say yes" disabled={got.busy} onclick={() => change(m.id)}>Fetch</button>{/if}
    </div>
  {/each}
{/if}

<style>
  .pref { min-height: 54px; display: flex; align-items: center; gap: 10px; border-top: 1px solid var(--line); padding: 4px 0; } .pref:first-child { border-top-color: transparent; }
  .name { flex: 1; min-width: 0; font-weight: 500; } small { display: block; color: var(--dim); font-size: 13.5px; font-weight: 400; margin-top: 1px; }
  .size { color: var(--dim); font-variant-numeric: tabular-nums; }
  .way { width: 84px; display: flex; justify-content: flex-end; align-items: center; gap: 5px; font-weight: 600; white-space: nowrap; } .get { color: var(--marigold-text); } .here { color: var(--dim); } .way:disabled { opacity: .5; }
</style>
