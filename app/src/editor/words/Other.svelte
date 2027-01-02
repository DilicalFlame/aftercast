<script>
  // A line in the language shown beside: what it says there, to write anew with a click.
  import { tick } from "svelte";
  import { langs, write } from "../languages.svelte.js";
  import { SPEED } from "../captions.svelte.js";
  let { lang, n } = $props();
  let line = $derived(lang.lines[n]), writing = $state(false), box = $state();
  function open(e) { e.stopPropagation(); writing = true; tick().then(() => { box?.focus(); box?.select(); }); }
  function keep(e) { if (!writing) return; writing = false; const text = e.target.value.replace(/\s+/g, " ").trim(); if (text !== (line?.text ?? "")) write(langs.beside, n, text); }
  function keys(e) { e.stopPropagation(); if (e.key === "Enter" && !e.shiftKey) { e.preventDefault(); keep(e); } else if (e.key === "Escape") { e.preventDefault(); writing = false; } }
</script>

<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
{#if writing}<textarea bind:this={box} rows="1" aria-label="The line in {lang.name}" value={line?.text ?? ""} onkeydown={keys} onblur={keep} onclick={e => e.stopPropagation()}></textarea>
{:else}<p class:old={line?.old} class:none={!line} title={line?.old ? "The line was changed since" : line?.level ? `${SPEED[line.level]}: ${line.pace} letters a second` : "Write it anew"} onclick={open}>{line?.text ?? "Not yet"}{#if line?.level}<i class="l{line.level}"></i>{/if}</p>{/if}

<style>
  p, textarea { margin: 1px 0 0; font-size: calc(var(--script-size) - 1px); line-height: var(--script-gap); color: var(--dim); } p { cursor: text; } p:hover { color: var(--text); }
  textarea { width: 100%; resize: none; border: 0; border-radius: 8px; background: var(--page); color: var(--text); outline: 2px solid var(--marigold); padding: 2px 8px; margin: 1px -8px 0; field-sizing: content; }
  .old { text-decoration: underline dotted var(--marigold-text); text-underline-offset: 5px; } .none { color: var(--faint); }
  i { display: inline-block; width: 7px; height: 7px; border-radius: 50%; margin-left: 8px; background: var(--marigold); vertical-align: 2px; } .l2 { background: var(--red); }
</style>
