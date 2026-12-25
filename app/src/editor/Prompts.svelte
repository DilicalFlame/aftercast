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
  <div class="one">
    <input class="txt" placeholder="Its name" maxlength="60" aria-label="Its name" bind:value={title}>
    <textarea class="txt" rows="6" placeholder="What Claude is asked" aria-label="What Claude is asked" bind:value={text}></textarea>
    <div class="foot"><button class="quiet" onclick={() => (open = "")}>Cancel</button><button class="btn small next bare" disabled={!title.trim() || !text.trim()} onclick={keep}>Keep</button></div>
  </div>
{/snippet}

<div class="ghead"><small>Kept prompts, for every project</small>{#if open !== "new"}<button class="quiet strong" onclick={() => edit(null)}>New one</button>{/if}</div>
{#if open === "new"}{@render form()}{/if}
{#each app.Prompts as p (p.id)}
  {#if open === p.id}{@render form()}
  {:else}
    <div class="one" data-prompt={p.id}>
      <b>{p.title}</b><p>{p.text}</p>
      <div class="foot">
        <button class="quiet" onclick={() => prompts({ remove: p.id })}>Delete</button><button class="quiet" onclick={() => edit(p)}>Change</button>
        <button class="quiet" title="Put it in the box, to add to it first" onclick={() => toBox(p)}>To the box</button>
        <button class="quiet strong" disabled={busy} onclick={() => { sendAsk(p.text, about?.()); onchat?.(); }}>Ask it</button>
      </div>
    </div>
  {/if}
{:else}<p class="none">No prompts kept.</p>{/each}
<button class="quiet" title="In place of all that is kept here" onclick={() => prompts({ reset: true })}>The first ones again</button>

<style>
  .one { padding: 12px 14px 8px; border-radius: 16px; background: var(--page); margin-bottom: 8px; display: grid; gap: 6px; } b { font-weight: 600; }
  p { margin: 0; color: var(--dim); display: -webkit-box; -webkit-line-clamp: 3; line-clamp: 3; -webkit-box-orient: vertical; overflow: hidden; line-height: 1.4; } .none { display: block; }
  .foot { display: flex; justify-content: flex-end; margin-right: -6px; }
</style>
