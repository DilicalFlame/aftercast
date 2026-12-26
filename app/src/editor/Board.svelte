<script>
  // The storyboard: a card a scene, what it shows and what is heard, the picture found for
  // it. A click goes there and takes its picture in hand.
  import { app, askBusy, clock, toEdit, seekTo } from "./core.svelte.js";
  import { tlx, choose, planBoard, fill, media, clipUrl, wayOf, MOVED } from "./seq.svelte.js";
  import Icon from "../ui/Icon.svelte";

  let Q = $derived(app.Q), b = $derived(Q?.board ?? { scenes: [] }), busy = $derived(!!app.job?.running || !!app.claude?.running);
  let clipOf = $derived(new Map((Q?.seq.clips ?? []).filter(c => c.scene && c.track !== "a2" && c.track !== "a3").map(c => [c.scene, c])));
  let soundsOf = $derived(Q?.seq.clips.filter(c => c.scene && c.track === "a2") ?? []);
  let missing = $derived(b.scenes.some((_, i) => !clipOf.has(i + 1)));
  const start = (s, i) => (i === 0 ? 0 : app.P.chunks[s.line - 1]?.s ?? 0);
  const face = c => (c?.asset && media(c)?.thumb ? `asset/thumb/${c.asset}` : c && media(c)?.kind === "image" ? clipUrl(c) : "");
</script>

<div class="phead"><h2>Storyboard</h2>
  {#if b.scenes.length}
    <button class="quiet" disabled={askBusy()} title="Claude plans it from the recording again" onclick={planBoard}><Icon name="spark" size={16} />Plan again</button>
    <button class="quiet strong" disabled={busy} title={missing ? "Find a picture and sounds for every scene that has none" : "Find every scene's picture again. What you added stays"} onclick={() => fill(!missing)}><Icon name="search" size={16} />{missing ? "Find pictures" : "Find others"}</button>
  {/if}</div>
<div class="pbox">
  {#if b.style || b.music}<p class="style">{b.style}{b.music ? (b.style ? ". " : "") + "Music: " + b.music : ""}</p>{/if}
  {#each b.scenes as s, i}
    {@const c = clipOf.get(i + 1)}
    {@const at = start(s, i)}
    {@const src = face(c)}
    <button class="scene" class:at={c && tlx.clip === c.id} onclick={() => { seekTo(at); if (c) choose(c.id); }}>
      <span class="shot" style:background-image={src ? `url(${JSON.stringify(src)})` : null}>{#if !src}{i + 1}{/if}</span>
      <span class="grow">
        <span class="top"><time>{clock(toEdit(at), 0)}</time>{#if s.into}{wayOf(s.into)}{/if}{#if s.move && s.move !== "none"}{s.into ? ", " : ""}{(MOVED[s.move] ?? s.move).toLowerCase()}{/if}</span>
        <b class="say">{s.look || s.find}</b>
        {#each soundsOf.filter(x => x.scene === i + 1) as x}<small><Icon name="vol" size={14} />{x.label}</small>{/each}
        {#each (s.sounds ?? []).filter(x => !soundsOf.some(y => y.scene === i + 1 && y.label === x.find)) as x}<small class="miss" title="Not found yet"><Icon name="vol" size={14} />{x.find}</small>{/each}
      </span>
    </button>
  {:else}
    <div class="none">A picture for every thought, the ways between them, a few sounds and music, planned from what you say.<br>
      <button class="btn small next bare" disabled={askBusy() || !app.A?.claude} title={app.A?.claude ? null : "Claude Code plans it, and it is not on this computer"} onclick={planBoard}>Plan it with Claude</button></div>
  {/each}
</div>

<style>
  .style { color: var(--dim); margin: 2px 10px 10px; line-height: 1.4; }
  .scene { display: flex; gap: 14px; width: 100%; padding: 8px; border-radius: 16px; text-align: left; } .scene:hover { background: color-mix(in srgb, var(--raised) 50%, transparent); } .scene.at { background: var(--raised); }
  .shot { width: 116px; aspect-ratio: 16/9; border-radius: 10px; background: var(--page) center / cover; flex: none; display: grid; place-items: center; color: var(--faint); font: 700 20px var(--head); }
  .top { font-size: 14px; color: var(--dim); display: block; } time { margin-right: 8px; font-variant-numeric: tabular-nums; } b { font-weight: 500; font-size: 15.5px; display: block; line-height: 1.35; margin: 1px 0; }
  small { display: inline-flex; gap: 5px; align-items: center; color: var(--dim); font-size: 13.5px; margin-right: 10px; } .miss { opacity: .55; }
</style>
