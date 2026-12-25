<script>
  // What is on the canvas at the playhead, the front one first: picked by a click, put
  // over or under by dragging a row onto another.
  import Icon from "./Icon.svelte";
  import { app, audio, saveSeq } from "./core.svelte.js";
  import { tlx, copy, choose, media, lanes, removeClip } from "./seq.svelte.js";

  let now = $state(0), held = null;
  $effect(() => { let id; const tick = () => { now = audio.currentTime; id = requestAnimationFrame(tick); }; tick(); return () => cancelAnimationFrame(id); });
  let layers = $derived.by(() => (app.Q?.seq.tracks ?? []).filter(t => t.kind === "video").flatMap(t =>
    lanes(t.id).filter(x => now >= x.c.start && now < x.c.end).sort((a, b) => b.lane - a.lane).map(x => ({ c: x.c, track: t }))));
  const name = c => (c.text ? c.text.split("\n")[0] : c.label || media(c)?.name || c.id);
  const kind = c => (c.style?.kind === "overlay" ? "overlays" : c.style?.kind === "text" || c.text ? "text" : c.style ? "shapes" : media(c)?.kind === "video" ? "video" : "media");

  // Two neighbours change places: their places in the list when they share a track, else
  // their tracks.
  function swap(s, a, b) {
    const i = s.clips.findIndex(c => c.id === a), j = s.clips.findIndex(c => c.id === b);
    if (s.clips[i].track === s.clips[j].track) [s.clips[i], s.clips[j]] = [s.clips[j], s.clips[i]];
    else [s.clips[i].track, s.clips[j].track] = [s.clips[j].track, s.clips[i].track];
  }
  function move(from, to) {
    if (to < 0 || to >= layers.length || from === to) return;
    const s = copy(), order = layers.map(l => l.c.id);
    for (let i = from; i !== to; i += Math.sign(to - from)) {
      const next = i + Math.sign(to - from);
      swap(s, order[i], order[next]); [order[i], order[next]] = [order[next], order[i]];
    }
    saveSeq(s);
  }
</script>

<div class="layers" role="listbox" aria-label="Layers at the playhead" aria-multiselectable="true">
  {#each layers as { c, track }, i (c.id)}
    <div class="layerrow" role="option" tabindex="0" aria-selected={tlx.sel.includes(c.id) || tlx.clip === c.id} draggable="true"
      ondragstart={() => (held = i)} ondragover={e => e.preventDefault()} ondrop={e => { e.preventDefault(); if (held != null) move(held, i); held = null; }}
      onclick={() => choose(c.id)} onkeydown={e => { if (e.key === "Enter") choose(c.id); }}>
      <Icon name={kind(c)} size={15} />
      <span>{name(c)}</span><small>{track.name}</small>
      <button title="Forward" aria-label="Forward" disabled={!i} onclick={e => { e.stopPropagation(); move(i, i - 1); }}>↑</button>
      <button title="Back" aria-label="Back" disabled={i === layers.length - 1} onclick={e => { e.stopPropagation(); move(i, i + 1); }}>↓</button>
      <button title="Delete" aria-label="Delete" onclick={e => { e.stopPropagation(); removeClip([c.id]); }}><Icon name="trash" size={14} /></button>
    </div>
  {:else}<p class="empty">Nothing on the canvas here.</p>{/each}
</div>
