<script>
  // What can be done to the clip in hand: a small bar that sits over it on the timeline.
  import Icon from "./Icon.svelte";
  import { tlx, clipById, trackOf, scenesTrack, media, pick, replaceAsset, transMenu, split, duplicate, removeClip, picked, reverseClip, hearClip, canHear } from "./seq.svelte.js";
  import { saveFavorite } from "./elements.svelte.js";
  let { x, y } = $props();
  let c = $derived(tlx.clip ? clipById(tlx.clip) : null);
  let audio = $derived(c && trackOf(c)?.kind === "audio"), scene = $derived(c && trackOf(c)?.id === scenesTrack());
  let moving = $derived(c && (c.unreversed || ["video", "audio"].includes(media(c)?.kind)));
</script>

{#if c}
  <!-- svelte-ignore a11y_interactive_supports_focus -->
  <div class="clipbar" role="toolbar" aria-label="The clip in hand" style:left="{x}px" style:top="{y}px" onpointerdown={e => e.stopPropagation()}>
    {#if !c.text && !c.style}<button title="Replace" aria-label="Replace" onclick={e => pick(e, audio, a => replaceAsset(c.id, a), c.label || "")}><Icon name="replace" size={15} /></button>{/if}
    {#if scene}<button title="Transition: {c.into || "cut"}" aria-label="Transition" onclick={e => transMenu(e, c)}><Icon name="transition" size={15} /></button>{/if}
    <button title="Split at the playhead (B)" aria-label="Split" onclick={() => split(c.id)}><Icon name="split" size={15} /></button>
    <button title="Duplicate (Ctrl D)" aria-label="Duplicate" onclick={() => duplicate(c.id)}><Icon name="duplicate" size={15} /></button>
    {#if moving}<button aria-pressed={!!c.unreversed} title="Reverse" aria-label="Reverse" onclick={() => reverseClip(c.id)}><Icon name="reverse" size={15} /></button>{/if}
    {#if canHear(c)}<button title="Add its words to the transcript" aria-label="Add its words to the transcript" onclick={() => hearClip(c.id)}><Icon name="captions" size={15} /></button>{/if}
    <button title="Save to the library" aria-label="Save to the library" onclick={saveFavorite}><Icon name="star" size={15} /></button>
    <button title="Delete (Del); Shift Del closes the gap" aria-label="Delete" onclick={e => removeClip(picked(), e.shiftKey)}><Icon name="trash" size={15} /></button>
  </div>
{/if}
