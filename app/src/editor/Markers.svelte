<script>
  // The markers: every note on the video and on its clips, in order, to search and go to.
  import { hint } from "../ui/actions.svelte.js";
  import Icon from "../ui/Icon.svelte";
  import { audio, ax, clock, mark, seekTo, ui } from "./core.svelte.js";
  import { byTime, clipById, dropMarker, nameOf, PAINT, recAt, setMarker, toMarker } from "./seq.svelte.js";
  import { menu } from "./pop.js";

  let looked = $state(""), at = $state("");
  let all = $derived(byTime()), shown = $derived(all.filter(x => !looked || (x.m.words ?? "").toLowerCase().includes(looked.toLowerCase())));
  const go = x => { at = x.m.id; seekTo(recAt(x.at)); };
  const more = (e, x) => { e.preventDefault(); e.stopPropagation(); menu(e, [["Move it to the playhead", () => setMarker(x.m.id, { at: ax(audio.currentTime) })], "-", ...Object.keys(PAINT).map(c => [c[0].toUpperCase() + c.slice(1), () => setMarker(x.m.id, { colour: c }), null, (x.m.colour || "yellow") === c]), "-", ["Remove", () => dropMarker(x.m.id)]]); };
</script>

<div class="phead"><h2>Markers</h2>
  <button class="tool" title="The last one{hint("marker-back")}" aria-label="The last one" disabled={!all.length} onclick={() => toMarker(-1)}><Icon name="left" size={18} /></button><button class="tool" title="The next one{hint("marker-on")}" aria-label="The next one" disabled={!all.length} onclick={() => toMarker(1)}><Icon name="right" size={18} /></button>
  <button class="tool" title="One at the playhead{hint("mark")}" aria-label="One at the playhead" onclick={() => mark()}><Icon name="plus" size={18} /></button></div>
{#if all.length > 6}<input class="txt find" type="search" placeholder="Search the notes" aria-label="Search the notes" bind:value={looked}>{/if}
<div class="pbox">
  {#each shown as x (x.m.id)}
    <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
    <div class="prow" class:at={at === x.m.id} onclick={() => go(x)} oncontextmenu={e => more(e, x)}>
      <time>{clock(x.at, 0)}</time><i style:background={PAINT[x.m.colour || "yellow"]}></i>
      <span class="what"><input class="say" aria-label="What is here" placeholder="What is here" maxlength="400" value={x.m.words ?? ""} title={x.m.words} onchange={e => setMarker(x.m.id, { words: e.target.value })} onkeydown={e => { if (e.key === "Enter") e.target.blur(); }}>{#if x.m.clip}<small title={nameOf(clipById(x.m.clip))}>On {nameOf(clipById(x.m.clip))}</small>{/if}</span>
      <button class="tool" title="More" aria-label="More" onclick={e => more(e, x)}><Icon name="more" size={18} /></button>
    </div>
  {:else}<p class="none">{looked ? "No note says that." : "Leave a note at a moment: it stays there while you edit."}</p>{/each}
</div>

<style>
  .find { margin: 4px 14px 2px; width: auto; } i { flex: none; width: 10px; height: 10px; border-radius: 3px; }
  .what { flex: 1; min-width: 0; display: grid; } small { color: var(--faint); font-size: 13px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .say { border: 0; background: none; outline: none; min-width: 0; font-size: 16px; font-weight: 500; text-overflow: ellipsis; } .say:focus { box-shadow: 0 2px 0 var(--marigold); }
  .prow .tool { color: var(--dim); opacity: 0; } .prow:hover .tool, .prow .tool:focus-visible { opacity: 1; }
</style>
