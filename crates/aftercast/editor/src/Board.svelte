<script>
  // The storyboard beside the soundboard: a row a scene, what it shows and what is heard,
  // the picture found for it. A click goes there, a double click opens its clip.
  import { app, clock, toEdit, seekTo } from "./core.svelte.js";
  import { tlx, planBoard, fill, preview, exportVideo, showClip } from "./seq.svelte.js";

  let Q = $derived(app.Q), b = $derived(Q?.board ?? { scenes: [] });
  let job = $derived(app.job);
  let clipOf = $derived(new Map((Q?.seq.clips ?? []).filter(c => c.scene && c.track !== "a2" && c.track !== "a3").map(c => [c.scene, c])));
  let soundsOf = $derived(Q?.seq.clips.filter(c => c.scene && (c.track === "a2")) ?? []);
  const lineAt = n => app.P.chunks[n - 1];
</script>

<div class="board">
  <div class="cprow">
    <button class="btn small" class:primary={!b.scenes.length} disabled={job?.running} onclick={planBoard}>{b.scenes.length ? "Plan again" : "Plan with Claude"}</button>
    {#if b.scenes.length}
      <button class="btn small" disabled={job?.running} title="Find a picture and sounds for every scene that has none" onclick={() => fill()}>Find</button>
      <button class="btn small" disabled={job?.running} title="Find every scene's picture again (clips you added stay)" onclick={() => fill(true)}>Find all again</button>
    {/if}
    <span class="grow"></span>
    {#if Q?.seq.clips.length}
      <button class="btn small" disabled={job?.running} onclick={preview}>Preview</button>
      <button class="btn small primary" disabled={job?.running} title="Render it at full size into out/" onclick={exportVideo}>Export video</button>
    {/if}
  </div>
  {#if b.style || b.music}<p class="bstyle">{b.style}{b.music ? " · music: " + b.music : ""}</p>{/if}
  {#if !b.scenes.length}
    <p class="empty">No storyboard yet. Claude plans one from the recording: a picture for every thought, transitions that move, a few sounds and music.</p>
  {/if}
  {#each b.scenes as s, i}
    {@const c = clipOf.get(i + 1)}
    {@const at = i === 0 ? 0 : lineAt(s.line)?.s ?? 0}
    <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
    <div class="scene" class:on={c && tlx.clip === c.id} onclick={() => { seekTo(at); if (c) tlx.clip = c.id; }} ondblclick={() => c && showClip(c.id)}>
      <div class="shot" style:background-image={c?.asset && Q.media[c.id]?.thumb ? `url(/asset/thumb/${c.asset})` : null}>{#if !c}<span>{i + 1}</span>{/if}</div>
      <div class="grow">
        <div class="srow"><b>{i + 1}</b><span class="mono">{clock(toEdit(at))}</span>{#if s.into}<span class="chip">{s.into}</span>{/if}{#if s.move && s.move !== "none"}<span class="chip">{s.move}</span>{/if}</div>
        <div class="slook">{s.look || s.find}</div>
        {#each soundsOf.filter(x => x.scene === i + 1) as x}<span class="chip snd" title="A sound">♪ {x.label}</span>{/each}
        {#each (s.sounds ?? []).filter(x => !soundsOf.some(y => y.scene === i + 1 && y.label === x.find)) as x}<span class="chip snd miss" title="Not found yet">♪ {x.find}</span>{/each}
      </div>
    </div>
  {/each}
</div>
