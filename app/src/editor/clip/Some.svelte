<script>
  // Some of what the copied clip has, pasted on the clips in hand: what was chosen last time
  // is chosen again.
  import { onMount } from "svelte";
  import Dialog from "../../ui/Dialog.svelte";
  import Switch from "../../ui/Switch.svelte";
  import { doSeq, ui } from "../core.svelte.js";
  import { board, nameOf, picked, rest, SOME } from "../seq.svelte.js";

  const like = board()?.clips?.[0], close = () => (ui.some = false);
  const has = Object.entries(SOME).filter(([, [, fields]]) => fields.some(f => like?.[f] != null));
  let want = $state(JSON.parse(localStorage.getItem("paste-some") ?? "{}"));
  let chosen = $derived(has.filter(([k]) => want[k] ?? true).map(([k]) => k));
  onMount(() => { if (!like) close(); });
  function paste() { localStorage.setItem("paste-some", JSON.stringify(want)); doSeq({ do: "paste-some", ids: picked(), like: rest(like), what: chosen }); close(); }
</script>

{#if like}
<Dialog width={400} label="Paste some of it" {close}>
  <form class="box" onsubmit={e => { e.preventDefault(); if (chosen.length) paste(); }}>
    <h2>Paste some of it</h2><p title={nameOf(like)}>From {nameOf(like)}</p>
    {#each has as [k, [name]] (k)}<Switch label={name} on={want[k] ?? true} set={v => (want[k] = v)} />{:else}<p class="none">The clip you copied is as it was at first: there is nothing to give.</p>{/each}
    <div class="end"><button type="button" class="btn bare" onclick={close}>Cancel</button><button class="btn next" disabled={!chosen.length}>Paste</button></div>
  </form>
</Dialog>
{/if}

<style>
  .box { padding: 24px; display: grid; gap: 14px; } h2 { margin: 0; font: 700 22px var(--head); }
  p { margin: -10px 0 0; color: var(--dim); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; } .none { margin: 0; white-space: normal; }
  .end { display: flex; gap: 8px; justify-content: end; }
</style>
