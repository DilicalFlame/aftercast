<script>
  // Files of the timeline that are not where they were: looked for, listed, and put right with
  // one answer.
  import { onMount } from "svelte";
  import Dialog from "../../ui/Dialog.svelte";
  import Icon from "../../ui/Icon.svelte";
  import { api, app, fail, tab, toast, ui } from "../core.svelte.js";
  import { shelf } from "../files.svelte.js";

  let found = $state([]), looking = $state(false), picker, bad = $state("");
  let all = $derived(shelf.files.filter(f => f.lost)), at = $derived(new Map(found.map(f => [f.key, f.path])));
  const close = () => (ui.missing = false);
  async function find(near) { looking = true; bad = ""; try { const got = (await api("api/media/find", { near })).found; found = [...found.filter(f => !got.some(g => g.key === f.key)), ...got]; } catch (e) { bad = e.message; } looking = false; }
  onMount(() => find(null));
  async function choose(files) { if (files.length) try { await find((await tab.paths(files))[0]); } catch (e) { bad = e.message; } picker.value = ""; }
  async function use() {
    try { Object.assign(shelf, await api("api/media/moved", { files: found })); app.Q = await api("api/seq"); toast(found.length === 1 ? "One file is back." : `${found.length} files are back.`); if (all.length) found = []; else close(); } catch (e) { bad = e.message; }
  }
</script>

<Dialog label="Some files have moved" {close}>
  <div class="lost">
    <h1>{all.length === 1 ? "A file has moved" : `${all.length} files have moved`}</h1>
    <p>Your timeline is safe. Show one of them, and the rest is looked for beside it.</p>
    <ul>{#each all as f (f.key)}<li class:ok={at.has(f.key)}><Icon name={at.has(f.key) ? "check" : looking ? "search" : "warn"} size={20} /><b title={f.name}>{f.name}</b><small title={at.get(f.key) ?? f.was}>{at.get(f.key) ?? `Was in ${f.was}`}</small></li>{/each}</ul>
    {#if bad}<p class="bad" role="alert">{bad}</p>{/if}
    <footer>
      <button class="quiet strong" disabled={looking} onclick={() => picker.click()}><Icon name="folder" size={18} />Show me one</button>
      <button class="btn raised bare" onclick={close}>Edit without them</button>
      <button class="btn next bare" disabled={!found.length || looking} onclick={use}>{looking ? "Looking" : found.length && found.length < all.length ? `Use these ${found.length}` : "Use these"}</button>
    </footer>
    <input type="file" hidden bind:this={picker} onchange={e => choose(e.target.files)}>
  </div>
</Dialog>

<style>
  .lost { padding: 32px; } h1 { font: 800 30px var(--head); } p { color: var(--dim); font-size: 17px; margin: 14px 0 18px; } .bad { color: var(--red); margin: 4px 0 14px; }
  ul { list-style: none; margin: 0; padding: 0; max-height: 320px; overflow-y: auto; border-radius: 18px; background: var(--raised); } li { display: grid; grid-template-columns: 20px minmax(0, 1fr) minmax(0, 1.4fr); gap: 14px; align-items: center; height: 46px; padding: 0 18px; } li :global(svg) { color: var(--dim); } .ok :global(svg) { color: var(--moss-text); }
  li b, li small { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; } li b { font-weight: 600; } small { color: var(--dim); font-size: 14px; text-align: right; }
  footer { display: flex; align-items: center; gap: 10px; margin-top: 24px; } footer .quiet { margin-right: auto; }
</style>
