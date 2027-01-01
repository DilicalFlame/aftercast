<script>
  // The frames a slip or a slide changes, large over the picture while it goes on.
  import { ax } from "./core.svelte.js";
  import { sourceAt, beside, clipById, clipUrl, media, nameOf, seq } from "./seq.svelte.js";
  let { held } = $props();
  const frame = () => 1 / (seq()?.fps || 30);
  const first = c => ({ c, at: c.from || 0 }), last = c => ({ c, at: sourceAt(c, ax(c.end) - ax(c.start) - frame()) });
  let c = $derived(clipById(held.id));
  let before = $derived(c && beside(c, "start")), after = $derived(c && beside(c, "end"));
  let all = $derived(!c ? [] : held.how === "slip" ? [first(c), last(c)] : [before && last(before), first(c), last(c), after && first(after)].filter(Boolean));
  const seen = f => ["video", "image", "gif"].includes(media(f.c)?.kind);
  // A video goes to its second, the newest asked for when it has found the one before.
  const seek = at => el => { const t = at + (media_(el) || 0); const go = () => { if (Math.abs(el.currentTime - t) > 0.005) el.currentTime = t; }; if (el.seeking) el.onseeked = go; else go(); };
  const media_ = el => +el.dataset.from;
</script>

{#if all.some(seen)}
<div class="frames">
  {#each all as f, i (i)}{#if seen(f)}<figure>
    {#if media(f.c).kind === "video"}<video src={clipUrl(f.c)} data-from={media(f.c).from || 0} muted preload="auto" {@attach seek(f.at)}></video>{:else}<img src={clipUrl(f.c)} alt="">{/if}
    <figcaption title={nameOf(f.c)}>{nameOf(f.c)}</figcaption></figure>{/if}{/each}
</div>
{/if}

<style>
  .frames { position: absolute; inset: 0; z-index: 7; display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 8px; align-content: center; background: var(--page); }
  figure { margin: 0; position: relative; aspect-ratio: 16 / 9; max-height: calc(50cqh - 4px); border-radius: 14px; overflow: hidden; background: #000; width: 100%; } figure:first-child:nth-last-child(2), figure:first-child:nth-last-child(2) + figure { max-height: none; }
  video, img { width: 100%; height: 100%; object-fit: contain; display: block; }
  figcaption { position: absolute; left: 8px; bottom: 8px; max-width: calc(100% - 16px); padding: 2px 9px; border-radius: 9px; background: #101011; color: #f6f5f2; font-size: 13px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
</style>
