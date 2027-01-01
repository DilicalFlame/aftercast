<script>
  // What shows at the playhead, the front one first: picked by a click, put over or under
  // by dragging a row onto another.
  import { hint } from "../ui/actions.svelte.js";
  import { everyFrame } from "./frames.js";
  import Icon from "../ui/Icon.svelte";
  import { app, audio, ax, clock, saveSeq, keepVideo } from "./core.svelte.js";
  import { tlx, copy, choose, media, lanes, removeClip, picked, group, setTrack, scenesTrack, clipUrl, nameOf } from "./seq.svelte.js";

  let now = $state(0), held = $state(null), over = $state(null);
  $effect(() => everyFrame(() => { if (Math.abs(audio.currentTime - now) > 0.03) now = audio.currentTime; }));
  let layers = $derived.by(() => (app.Q?.seq.tracks ?? []).filter(t => t.kind === "video").flatMap(t =>
    lanes(t.id).filter(x => now >= x.c.start && now < x.c.end).sort((a, b) => b.lane - a.lane).map(x => ({ c: x.c, track: t }))));
  let full = $derived(app.V?.items.find(x => x.item.kind === "full"));
  const kind = c => (c.style?.kind === "overlay" ? ["sun", "Over the picture"] : c.text ? ["text", "Title"] : c.style ? ["shape", "Shape"] : media(c)?.kind === "video" ? ["film", "Video"] : ["pic", "Picture"]);
  const face = c => (c.text || c.style ? "" : c.asset && media(c)?.thumb ? `asset/thumb/${c.asset}` : media(c)?.kind === "image" ? clipUrl(c) : "");

  // Two neighbours change places: their places in the list when they share a track, else
  // their tracks.
  function swap(s, a, b) {
    const i = s.clips.findIndex(c => c.id === a), j = s.clips.findIndex(c => c.id === b);
    if (s.clips[i].track === s.clips[j].track) [s.clips[i], s.clips[j]] = [s.clips[j], s.clips[i]];
    else [s.clips[i].track, s.clips[j].track] = [s.clips[j].track, s.clips[i].track];
  }
  function move(from, to) {
    if (to < 0 || to >= layers.length || from === to || from < 0) return;
    const s = copy(), order = layers.map(l => l.c.id);
    for (let i = from; i !== to; i += Math.sign(to - from)) {
      const next = i + Math.sign(to - from);
      swap(s, order[i], order[next]); [order[i], order[next]] = [order[next], order[i]];
    }
    saveSeq(s, "Changed the order of the layers");
  }
  let at = $derived(layers.findIndex(l => l.c.id === tlx.clip)), many = $derived(picked().length);
</script>

<div class="phead"><h2>Layers</h2>
  <button class="tool" disabled={many < 2 && !layers[at]?.c.group} title={layers[at]?.c.group ? "Take the group apart" + hint("ungroup") : "Make those chosen one group" + hint("group")} aria-label="Group" onclick={() => group(!layers[at]?.c.group)}><Icon name="folderplus" size={18} /></button>
  <button class="tool" disabled={!many} title="Remove{hint("clip-remove")}" aria-label="Remove" onclick={() => removeClip()}><Icon name="trash" size={18} /></button></div>
<p class="what">What shows at {clock(ax(now), 0)}, the front one first</p>
<div class="pbox" role="listbox" aria-label="Layers at the playhead" aria-multiselectable="true">
  {#each layers as { c, track }, i (c.id)}
    {@const [icon, what] = kind(c)}
    {@const src = face(c)}
    <div class="row" class:over={over === i && held !== i} role="option" tabindex="0" aria-selected={picked().includes(c.id)} draggable="true"
      ondragstart={() => (held = i)} ondragend={() => (held = over = null)} ondragover={e => { e.preventDefault(); over = i; }} ondrop={e => { e.preventDefault(); if (held != null) move(held, i); held = over = null; }}
      onclick={e => choose(c.id, e.ctrlKey || e.shiftKey)} onkeydown={e => { if (e.key === "Enter") choose(c.id); }}>
      <i class="grip"></i>
      <span class="face" style:background-image={src ? `url(${JSON.stringify(src)})` : null}>{#if !src}<Icon name={icon} size={18} />{/if}</span>
      <span class="grow name say"><b>{nameOf(c)}</b><small>{what}</small></span>
      <button class="tool" title="{track.off ? "Show" : "Hide"} everything on its row" aria-label={track.off ? "Show" : "Hide"} onclick={e => { e.stopPropagation(); setTrack(track.id, { off: !track.off }); }}><Icon name={track.off ? "eyeoff" : "eye"} size={18} /></button>
      <button class="tool" class:shut={track.lock} title="{track.lock ? "Unlock" : "Lock"} its row" aria-label={track.lock ? "Unlock" : "Lock"} onclick={e => { e.stopPropagation(); setTrack(track.id, { lock: !track.lock }); }}><Icon name={track.lock ? "lock" : "unlock"} size={18} /></button>
    </div>
  {:else}<p class="none">Nothing over the recording here.</p>{/each}
  {#if full}
    <div class="row still"><i class="grip"></i><span class="face"><Icon name="cc" size={18} /></span><span class="grow name"><b>Captions</b><small>For the whole video</small></span>
      <button class="tool" title={full.item.captions ? "Hide them" : "Show them"} aria-label="Captions" onclick={() => keepVideo({ ...full.item, captions: !full.item.captions })}><Icon name={full.item.captions ? "eye" : "eyeoff"} size={18} /></button></div>
  {/if}
</div>
{#if layers.length > 1}<div class="foot"><button class="btn small raised bare" disabled={at < 1} onclick={() => move(at, 0)}>To the front</button><button class="btn small raised bare" disabled={at < 0 || at === layers.length - 1} onclick={() => move(at, layers.length - 1)}>To the back</button></div>{/if}

<style>
  .what { color: var(--dim); font-size: 14.5px; margin: 2px 20px 4px; }
  .row { display: flex; align-items: center; gap: 12px; padding: 10px 8px 10px 10px; border-radius: 16px; cursor: grab; position: relative; } .row:hover { background: color-mix(in srgb, var(--raised) 50%, transparent); }
  .row[aria-selected="true"] { background: var(--raised); } .row.over::before { content: ""; position: absolute; left: 10px; right: 10px; top: 0; height: 2px; background: var(--marigold); }
  .still { cursor: default; } .still .grip { visibility: hidden; } .still .tool { margin-right: 48px; }
  .grip { width: 6px; height: 12px; background: radial-gradient(circle, var(--faint) 1px, transparent 1.3px) 0 0 / 4px 4px; flex: none; }
  .face { width: 64px; height: 40px; border-radius: 9px; background: var(--page) center / cover; display: grid; place-items: center; flex: none; }
  .name { display: grid; } b { font-weight: 500; font-size: 16px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; } small { color: var(--dim); font-size: 14px; }
  .tool { color: var(--dim); } .shut { color: var(--text); }
  .foot { display: flex; gap: 6px; padding: 8px 14px 14px; }
</style>
