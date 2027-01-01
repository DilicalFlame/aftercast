<script>
  // A name edited in place: Enter keeps it, Escape does not.
  import { onMount } from "svelte";
  let { value, done } = $props();
  let me;
  onMount(() => me.focus()); // autofocus leaves the focus where it is when something has it
  // svelte-ignore state_referenced_locally
  let text = $state(value), over = false;
  const end = keep => { if (!over) { over = true; done(keep && text.trim() && text.trim() !== value ? text.trim() : null); } };
</script>

<input aria-label="Name" bind:this={me} bind:value={text} maxlength="200" onfocus={e => e.target.select()} onblur={() => end(true)} onclick={e => e.stopPropagation()}
  onkeydown={e => { e.stopPropagation(); if (e.key === "Enter") { e.preventDefault(); end(true); } else if (e.key === "Escape") end(false); }}>

<style>input { font: inherit; letter-spacing: inherit; width: 100%; border: 0; padding: 0 6px; margin: 0 -6px; border-radius: 8px; background: var(--hover); color: var(--text); outline: 2px solid var(--marigold); user-select: text; }</style>
