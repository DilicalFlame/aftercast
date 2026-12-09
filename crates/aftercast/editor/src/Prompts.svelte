<script>
  // Prompts: what you ask Claude again and again, kept by name. They are the same for
  // every project.
  import { app, ui, prompts, sendAsk, openPanel, q, canAsk } from "./core.svelte.js";
  import { tick } from "svelte";

  let { about, onchat } = $props(); // in Videos: what is open there, and how to show the talk
  const chat = () => onchat?.();
  let open = $state(""), title = $state(""), text = $state(""); // the one being written: its id, or "new"
  const edit = p => { open = p ? p.id : "new"; title = p?.title ?? ""; text = p?.text ?? ""; };
  async function keep() { if (await prompts({ save: { id: open === "new" ? "" : open, title, text } })) open = ""; }
  const toBox = p => { ui.draft = p.text; chat(); tick().then(() => q("#askbox")?.focus()); };
  const busy = $derived(!!app.job?.running || !canAsk());
</script>

{#snippet form()}
  <div class="card" style="cursor:default">
    <input type="text" placeholder="Name" maxlength="60" bind:value={title}>
    <textarea rows="7" style="width:100%;margin-top:6px" placeholder="What Claude is asked" bind:value={text}></textarea>
    <div class="foot"><button class="tx" onclick={() => (open = "")}>Cancel</button><button class="tx go" disabled={!title.trim() || !text.trim()} onclick={keep}>Keep</button></div>
  </div>
{/snippet}

{#if open === "new"}{@render form()}{:else}<p class="note"><button class="btn small" onclick={() => edit(null)}>New prompt</button></p>{/if}
{#each app.Prompts as p (p.id)}
  {#if open === p.id}{@render form()}
  {:else}
    <div class="card prompt" style="cursor:default" data-prompt={p.id}>
      <div class="head"><b>{p.title}</b></div>
      <p>{p.text}</p>
      <div class="foot">
        <button class="tx" onclick={() => prompts({ remove: p.id })}>Delete</button>
        <button class="tx" onclick={() => edit(p)}>Change</button>
        <button class="tx" title="Put it in the box to add to it first" onclick={() => toBox(p)}>To the box</button>
        <button class="tx go" disabled={busy} title="Ask Claude this now" onclick={() => { sendAsk(p.text, about?.()); onchat?.(); }}>Ask</button>
      </div>
    </div>
  {/if}
{:else}
  <div class="empty">No prompts kept.</div>
{/each}
<p class="note" style="margin-top:12px"><button class="tx" title="In place of all that is kept here" onclick={() => prompts({ reset: true })}>The first ones again</button></p>
