<script>
  // The recording is not where it was: found again, or shown where it is now.
  import { onMount } from "svelte";
  import { app, ui, api, tab, clock, fail } from "./core.svelte.js";
  import Dialog from "../ui/Dialog.svelte";
  import Icon from "../ui/Icon.svelte";

  const lost = app.P.lost;
  let found = $state(null), looking = $state(true), picker, bad = $state("");
  onMount(() => api("api/clips/find?index=" + lost.index).then(f => (found = f.path && f), fail).finally(() => (looking = false)));
  const close = () => (ui.without = true);
  async function use(path) {
    bad = "";
    try { await api("api/clips/moved", { index: lost.index, path }); location.reload(); } catch (e) { bad = e.message; } // everything it plays is asked for again
  }
  async function choose(files) { if (!files.length) return; try { await use((await tab.paths(files))[0]); } catch (e) { bad = e.message; } picker.value = ""; }
</script>

<Dialog label="The recording has moved" {close}>
  <div class="lost">
    <h1>The recording has moved</h1>
    <p>Your edit is safe. Only the file is not where it was.</p>
    <div class="file"><Icon name={app.P.picture ? "film" : "mic"} /><span><b>{lost.name}</b><small>Was in {lost.folder}, {clock(lost.seconds, 0)} long</small></span></div>
    <div class="file" class:ok={found}>{#if found}<Icon name="check" /><span><b>Found it in {found.folder}</b><small>Same name, same length</small></span>
      {:else}<Icon name="search" /><span><b>{looking ? "Looking for it" : "Not found on this computer"}</b><small>{looking ? "In your folders and on the other drives" : "Is a drive not plugged in?"}</small></span>{/if}</div>
    {#if bad}<p class="bad" role="alert">{bad}</p>{/if}
    <footer>
      <button class="quiet strong" onclick={() => picker.click()}><Icon name="folder" size={18} />Look somewhere else</button>
      <button class="btn raised bare" onclick={close}>Edit without it</button>
      <button class="btn next bare" disabled={!found} onclick={() => use(found.path)}>Use this one</button>
    </footer>
    <input type="file" accept="audio/*,video/*,.m4a,.flac,.opus,.mkv,.ogg,.aac" hidden bind:this={picker} onchange={e => choose(e.target.files)}>
  </div>
</Dialog>

<style>
  .lost { padding: 32px; } h1 { font: 800 30px var(--head); } p { color: var(--dim); font-size: 17px; margin: 14px 0 22px; } .bad { color: var(--red); margin: 4px 0 14px; }
  .file { display: flex; align-items: center; gap: 18px; min-height: 78px; padding: 12px 24px; border-radius: 18px; background: var(--raised); margin-bottom: 12px; } .file :global(svg) { color: var(--dim); } .file span { min-width: 0; }
  .file b { font-size: 17px; font-weight: 600; display: block; overflow: hidden; text-overflow: ellipsis; } .file small { color: var(--dim); font-size: 14.5px; overflow-wrap: anywhere; }
  .ok { box-shadow: inset 0 0 0 2px var(--moss); } .ok :global(svg) { color: var(--moss-text); }
  footer { display: flex; align-items: center; gap: 10px; margin-top: 24px; } footer .quiet { margin-right: auto; }
</style>
