<script>
  // What can be done to the clip in hand, in words and large enough to be seen.
  import Icon from "./Icon.svelte";
  import { tlx, clipById, trackOf, scenesTrack, media, pick, replaceAsset, transMenu, split, duplicate, removeClip, picked, reverseClip } from "./seq.svelte.js";
  import { saveFavorite } from "./elements.svelte.js";
  let c = $derived(tlx.clip ? clipById(tlx.clip) : null), n = $derived(picked().length);
  let audio = $derived(c && trackOf(c)?.kind === "audio"), scene = $derived(c && trackOf(c)?.id === scenesTrack());
  let moving = $derived(c && (c.unreversed || ["video", "audio"].includes(media(c)?.kind)));
</script>

{#if c}
  <div class="clipbar" role="toolbar" aria-label="The clip in hand">
    <b title={c.label || c.id}>{n > 1 ? `${n} clips` : c.label || media(c)?.name || c.id}</b>
    {#if !c.text && !c.style}<button title="Put something else here" onclick={e => pick(e, audio, a => replaceAsset(c.id, a), c.label || "")}><Icon name="replace" size={15} />Replace</button>{/if}
    {#if scene}<button title="How it comes in: {c.into || "cut"}" onclick={e => transMenu(e, c)}><Icon name="transition" size={15} />Transition</button>{/if}
    <button title="Cut in two at the playhead (B)" onclick={() => split(c.id)}><Icon name="split" size={15} />Split</button>
    <button title="Ctrl D" onclick={() => duplicate(c.id)}><Icon name="duplicate" size={15} />Duplicate</button>
    {#if moving}<button aria-pressed={!!c.unreversed} title="Play it backwards, or forwards again" onclick={() => reverseClip(c.id)}><Icon name="reverse" size={15} />Reverse</button>{/if}
    <button title="Keep it in the library, for any project" onclick={saveFavorite}><Icon name="star" size={15} />Save</button>
    <button class="danger" title="Delete (Del); Shift Del closes the gap" onclick={e => removeClip(picked(), e.shiftKey)}><Icon name="trash" size={15} />Delete</button>
  </div>
{/if}
