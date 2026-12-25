<script>
  import { api } from "../lib/api.js";
  import { LANGUAGES, tint } from "../lib/projects.js";
  import { shell, go, fail, changed } from "../shell/shell.svelte.js";
  import Choose from "../ui/Choose.svelte";
  import Dialog from "../ui/Dialog.svelte";
  import Ring from "../ui/Ring.svelte";
  import Swatches from "../ui/Swatches.svelte";

  let { back, close } = $props();
  let name = $state(""), colour = $state("moss"), language = $state("en"), first = $state(1), like = $state(""), busy = $state(false);
  let others = $state.raw([]);
  api("/api/projects").then(H => (others = H.series.filter(s => s.slug !== "rehearse")), fail);

  async function make(e) {
    e.preventDefault();
    if (busy || !name.trim()) return;
    busy = true;
    try {
      const made = await api("/api/series/new", { name, colour, language, first: Number(first) || 1, like: like || null });
      changed();
      if (back) shell.over = { kind: "new", series: made.slug }; else { close(); go("series/" + made.slug); }
    } catch (e) { fail(e); busy = false; }
  }
</script>

<Dialog label="New series" width={880} {close}>
  <form onsubmit={make}>
    <div class="cover" style={tint(colour)}><Ring size={520} /><strong>{name.trim() || "Your series"}</strong><b>#{first || 1}</b></div>
    <div class="ask">
      <h2>New series</h2>
      <label class="label" for="ns">Name</label>
      <!-- svelte-ignore a11y_autofocus -->
      <input id="ns" class="field" autofocus bind:value={name} maxlength="80" autocomplete="off">
      <span class="label sp">Colour</span>
      <Swatches value={colour} pick={c => (colour = c)} />
      <span class="label sp">Spoken in</span>
      <div class="chips" role="radiogroup" aria-label="Spoken in">
        {#each LANGUAGES as [code, l]}<button type="button" role="radio" aria-checked={language === code} onclick={() => (language = code)}>{l}</button>{/each}
      </div>
      <div class="line"><label for="nf">First episode number</label><input id="nf" type="number" min="1" max="9999" bind:value={first}></div>
      <div class="line" title="The description every episode starts with, and its other templates"><span>Description</span><Choose label="Description" value={like} options={[["", "The usual one"], ...others.map(s => [s.slug, "Like " + s.name])]} pick={v => (like = v)} /></div>
      <div class="foot"><button type="button" class="btn" onclick={close}>Cancel</button><button class="btn big next" disabled={busy || !name.trim()}>Make the series</button></div>
    </div>
  </form>
</Dialog>

<style>
  form { display: grid; grid-template-columns: 340px 1fr; min-height: 600px; }
  .cover { position: relative; overflow: hidden; border-radius: 28px; background: var(--c); color: var(--on); padding: 28px 26px; display: flex; flex-direction: column; justify-content: space-between; transition: background .2s; }
  .cover :global(svg) { position: absolute; left: 60px; top: 170px; color: var(--ring); }
  .cover strong { position: relative; font: 800 42px/44px var(--head); overflow-wrap: anywhere; } .cover b { position: relative; font: 800 88px/1 var(--head); }
  .ask { padding: 28px 34px 26px 36px; display: flex; flex-direction: column; }
  h2 { font-size: 34px; margin-bottom: 30px; }
  .sp { margin-top: 26px; }
  .chips { margin: 0 -8px 22px; }
  .line { display: flex; align-items: center; justify-content: space-between; height: 40px; font-size: 16px; color: var(--dim); } .line :global(.choose) { color: var(--text); margin-right: -8px; font-size: 15px; }
  input[type="number"] { width: 80px; height: 34px; border: 0; border-radius: 10px; background: none; text-align: right; font-weight: 600; color: var(--text); appearance: textfield; }
  input[type="number"]:hover, input[type="number"]:focus { background: var(--raised); }
  input::-webkit-inner-spin-button { display: none; }
  .foot { margin-top: auto; padding-top: 20px; display: flex; justify-content: flex-end; gap: 8px; } .foot .big { font-size: 15px; }
</style>
