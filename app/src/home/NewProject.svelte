<script>
  import { api, project, pathsOf } from "../lib/api.js";
  import { LANGUAGES, seriesOf, tint } from "../lib/projects.js";
  import { shell, go, fail, changed } from "../shell/shell.svelte.js";
  import Dialog from "../ui/Dialog.svelte";
  import Icon from "../ui/Icon.svelte";
  import Ring from "../ui/Ring.svelte";

  let { files = [], series: first, close } = $props();
  let H = $state.raw(null), of = $state(), title = $state(""), typed = false, language = $state(null), busy = $state(false);
  // svelte-ignore state_referenced_locally
  let recs = $state.raw([...files]), over = $state(false), pickFile;
  let all = $derived(seriesOf(H));
  let mine = $derived(H?.series.filter(s => s.slug !== "rehearse") ?? []);

  api("/api/projects").then(got => { H = got; choose(first ?? got.series.find(s => s.slug !== "rehearse")?.slug); }, fail);
  async function choose(slug) {
    of = slug;
    const s = all.get(slug);
    if (!typed) title = recs[0] ? recs[0].name.replace(/\.[^.]+$/, "") : `${s.name} ${String(s.next).padStart(2, "0")}`;
    language = (await api("/api/series?slug=" + encodeURIComponent(slug))).language;
  }
  function add(list) { recs = [...recs, ...list]; if (!typed && recs[0]) title = recs[0].name.replace(/\.[^.]+$/, ""); }
  async function make(e) {
    e?.preventDefault();
    if (busy || !title.trim()) return;
    busy = true;
    try {
      const paths = await pathsOf(recs);
      const made = await api("/api/projects", { title, series: of, language });
      if (paths.length) await api(project(made.name) + "/api/clips/here", { paths });
      changed(); close(); go("editor/" + made.name);
    } catch (e) { fail(e); busy = false; }
  }
</script>

<Dialog label="New project" {close}>
  <form onsubmit={make}>
    <h2>New project</h2>
    <label class="label" for="np">Name</label>
    <!-- svelte-ignore a11y_autofocus -->
    <input id="np" class="field" autofocus bind:value={title} oninput={() => (typed = true)} maxlength="200" autocomplete="off">
    <span class="label sp">Series</span>
    <div class="tiles" role="radiogroup" aria-label="Series">
      {#each mine as s (s.slug)}
        <button type="button" role="radio" aria-checked={of === s.slug} style={tint(all.get(s.slug).colour)} onclick={() => choose(s.slug)}><Ring size={112} /><strong>{s.name}</strong><b>#{s.next}</b></button>
      {/each}
    </div>
    <span class="label sp">Spoken in</span>
    <div class="chips" role="radiogroup" aria-label="Spoken in">
      {#each LANGUAGES as [code, name]}<button type="button" role="radio" aria-checked={language === code} onclick={() => (language = code)}>{name}</button>{/each}
    </div>
    <button type="button" class="drop" class:over onclick={() => pickFile.click()} ondragover={() => (over = true)} ondragleave={() => (over = false)} ondrop={e => { e.preventDefault(); e.stopPropagation(); over = false; add(e.dataTransfer.files); }}>
      {#if recs.length}<Icon name="film" /><span class="names">{recs.map(f => f.name).join(", ")}</span>{:else}<Icon name="plus" /><span>Drop the recording, or add it later</span>{/if}
    </button>
    <input bind:this={pickFile} type="file" multiple accept="video/*,audio/*,.mkv" hidden onchange={() => add(pickFile.files)}>
    <div class="foot">
      <button type="button" class="btn" onclick={() => (shell.over = { kind: "series", back: true })}><Icon name="plus" />New series</button>
      <button class="btn big next" disabled={busy || !title.trim()}>Make it</button>
    </div>
  </form>
</Dialog>

<style>
  form { padding: 28px 34px 18px; }
  h2 { font-size: 34px; margin-bottom: 26px; }
  .sp { margin-top: 24px; }
  .tiles { display: grid; grid-template-columns: repeat(3, 1fr); gap: 13px; max-height: 250px; overflow: auto; }
  .tiles button { position: relative; overflow: hidden; height: 118px; border-radius: 20px; background: var(--c); color: var(--on); text-align: left; padding: 14px 16px; display: flex; flex-direction: column; justify-content: space-between; border: 3px solid transparent; background-clip: border-box; }
  .tiles button[aria-checked="true"] { border-color: var(--text); padding: 14px 16px; }
  .tiles :global(svg) { position: absolute; right: -18px; top: 0; color: var(--ring); }
  .tiles strong { position: relative; font: 600 17px/19px var(--head); } .tiles b { position: relative; font: 800 32px/1 var(--head); }
  .drop { width: 100%; height: 70px; margin-top: 18px; border: 1.5px dashed var(--faint); border-radius: 18px; display: flex; align-items: center; justify-content: center; gap: 12px; font-size: 16px; color: var(--dim); padding: 0 18px; }
  .drop:hover, .over { background: var(--raised); } .drop :global(svg) { color: var(--marigold-text); }
  .names { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; color: var(--text); }
  .foot { display: flex; justify-content: space-between; margin: 18px -2px 0 -10px; }
  .foot .big { font-size: 15px; }
</style>
