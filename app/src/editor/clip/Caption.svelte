<script>
  // A caption in hand: what it says, how quick it is to read, and which of its words are larger.
  import { app, doSeq, filmOf, keepVideo, ui } from "../core.svelte.js";
  import { caps, changed, saysOf, SPEED, wordTracks, write } from "../captions.svelte.js";
  import { isStrong, strongWith } from "../captions/rules.js";
  import { clipsOn } from "../seq.svelte.js";
  import Icon from "../../ui/Icon.svelte";
  let { clip: c } = $props();
  let says = $derived(saysOf(c)), read = $derived(caps.all.find(x => x.id === c.id)), it = $derived(filmOf(ui.film)?.item);
  let first = $derived(wordTracks()[0]?.id === c.track), next = $derived(clipsOn(c.track).some(o => o.start > c.start));
  const ids = $derived([c.id]);
</script>

{#key c.id + says}<textarea class="txt say" rows="3" aria-label="What it says" value={says} onchange={e => write(c, e.target.value)}></textarea>{/key}
{#if read}<div class="set"><span>{SPEED[read.level] || "Easy to read"}</span><b class="l{read.level}" title="Letters a second. From {caps.limits[0]} on it is quick, from {caps.limits[1]} on too quick">{Math.round(read.pace)} letters a second</b></div>{/if}
<div class="two">
  <button class="btn small raised bare" disabled={!next} onclick={() => doSeq({ do: "join", ids })}>Join with the next</button>
  <button class="btn small raised bare" disabled={!read?.hold} title={read?.level && !read.hold ? "The next one comes right after it" : "As long as it takes to read"} onclick={() => doSeq({ do: "hold", ids, len: read.hold })}>Hold longer</button>
  <button class="btn small raised bare" disabled={!c.line || !changed(c)} title="It says what is said again, when it is said" onclick={() => doSeq({ do: "to-line", ids })}>Back to the line</button>
</div>
{#if first && it}<h3>Larger words</h3>
  <div class="chips" title="A word pressed is larger wherever it is said in this video">{#each says.split(" ").filter(Boolean) as w}<button class="say" aria-pressed={isStrong(it.caption_strong, w)} onclick={() => { const list = strongWith(it.caption_strong, w); keepVideo({ ...it, caption_strong: list.length ? list : undefined }); }}>{w}</button>{/each}</div>
{:else if !first}<p class="dim"><Icon name="text" size={15} /> Captions of the first row that is on are burned in.</p>{/if}

<style>
  textarea { width: 100%; resize: vertical; min-height: 84px; line-height: 1.4; padding: 10px 12px; }
  .two { display: grid; grid-template-columns: 1fr 1fr; gap: 6px; margin: 8px 0; } .two button { justify-content: center; }
  h3 { font: 600 15.5px var(--ui); margin: 10px 0 6px; } .l1 { color: var(--marigold-text); } .l2 { color: var(--red); }
  .chips { display: flex; flex-wrap: wrap; gap: 5px; } .chips button { padding: 4px 10px; border-radius: 10px; background: var(--raised); } .chips [aria-pressed="true"] { background: var(--marigold); color: var(--on-marigold); }
  .dim { color: var(--dim); font-size: 14px; } .dim :global(svg) { display: inline; vertical-align: -2px; }
</style>
