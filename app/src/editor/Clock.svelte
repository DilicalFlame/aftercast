<script>
  // The time under the picture: where the playhead is, and with a click a place to type where
  // it should go.
  import { tick } from "svelte";
  import { hint } from "../ui/actions.svelte.js";
  import { readTime } from "../lib/time.js";
  import { api, app, audio, ax, clock, fail, fps, load, seekTo, timeOf, toast, total, ui, un } from "./core.svelte.js";
  import { menu } from "./pop.js";

  let P = $derived(app.P), frames = $derived(!!app.S?.timecode), box = $state();
  $effect(() => { if (ui.going) tick().then(() => box?.select()); });
  function go(e) {
    if (!ui.going) return; ui.going = false;
    const t = readTime(e.target.value, fps(), ax(audio.currentTime));
    if (t == null) return toast("Type a time as 1:02, 62 or +12 for twelve frames on.");
    seekTo(un(Math.min(t, total())));
  }
  const count = on => api("/api/prefs", { key: "app.timecode", value: on }).then(load, fail);
  const more = e => { e.preventDefault(); e.stopPropagation(); menu(e, [["Seconds", () => count(false), null, !frames], ["Hours, minutes, seconds and frames", () => count(true), null, frames]]); };
</script>

<div class="clock" class:frames role="group" aria-label="Where it is" oncontextmenu={more}>
  {#if ui.going}<input bind:this={box} aria-label="Where to go" value={timeOf(ax(audio.currentTime), 1)} onblur={() => (ui.going = false)} onkeydown={e => { if (e.key === "Enter") go(e); else if (e.key === "Escape") ui.going = false; else return; e.stopPropagation(); }}>
  {:else}<button title="Type where to go: 1:02, 62, or +12 for twelve frames on{hint("type-time")}" onclick={() => (ui.going = true)}><b id="now">{timeOf(ax(audio.currentTime), 0)}</b></button>{/if}
  {#if !frames}<span>of {clock(ui.original ? P.duration : P.length, 0)}{#if !ui.original && P.duration - P.length > 1}<span class="was">, was {clock(P.duration, 0)}</span>{/if}</span>{/if}
</div>

<style>
  .clock { white-space: nowrap; overflow: hidden; padding-left: 2px; display: flex; align-items: baseline; gap: 5px; } .clock span { color: var(--dim); }
  button, input { font: 800 30px/40px var(--head); font-variant-numeric: tabular-nums; border-radius: 9px; } .frames button, .frames input { font-size: 24px; }
  button:hover { color: var(--marigold-text); }
  input { border: 0; outline: 0; padding: 0; width: 120px; background: none; box-shadow: inset 0 -2px var(--marigold); border-radius: 0; } .frames input { width: 150px; }
  @container (max-width: 740px) { .was { display: none; } } @container (max-width: 510px) { .clock > span { display: none; } } @container (max-width: 430px) { button, input { font-size: 22px; } }
</style>
