<script>
  // What a new project needs: a title, its series (one there is, or a new one), the language spoken.
  import { app, ui, api, fail, load } from "./core.svelte.js";
  import { closePop } from "./pop.js";

  let { pick = null, boxed = false } = $props();
  // svelte-ignore state_referenced_locally
  let title = $state(""), series = $state(pick ?? app.H.series[0]?.slug ?? "+"), name = $state(""), language = $state("");
  async function create(e) {
    e.preventDefault();
    try {
      await api("/api/projects", { title, language, ...(series === "+" ? { new_series: name } : { series }) });
      closePop(); ui.adding = false; await load();
    } catch (err) { fail(err); }
  }
</script>

<form class="newproject" class:step={!boxed} id={boxed ? null : "newform"} onsubmit={create}>
  <input type="text" id="ntitle" placeholder="Title" aria-label="Title" required bind:value={title}>
  <select aria-label="Series" title="The series it is an episode of" bind:value={series}>
    {#each app.H.series as x}<option value={x.slug}>{x.name}</option>{/each}
    <option value="+">New series</option>
  </select>
  {#if series === "+"}<!-- svelte-ignore a11y_autofocus --><input type="text" placeholder="Name of the series" aria-label="Name of the series" required autofocus bind:value={name}>{/if}
  <input type="text" size="5" placeholder="hi, en" aria-label="Language code" title="Spoken language as a code, like hi or en. Empty: the series' own." bind:value={language}>
  {#if boxed}
    <div class="foot"><button class="btn primary">Create</button><button type="button" class="btn" onclick={closePop}>Cancel</button></div>
  {:else}
    <button class="btn primary small">Create</button><button type="button" class="tx" onclick={() => (ui.adding = false)}>Cancel</button>
  {/if}
</form>
