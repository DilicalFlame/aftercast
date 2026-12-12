<script>
  // The player's buttons, as a video editor has them.
  import Icon from "./Icon.svelte";
  import { ui, toggle, shuttle, stepFrame, toEdge } from "./core.svelte.js";
  let playing = $derived(ui.playing || ui.shuttle < 0);
</script>

<div class="trbar" role="group" aria-label="Playback">
  <button title="To the start (Home)" aria-label="To the start" onclick={() => toEdge(-Infinity)}><Icon name="start" size={15} /></button>
  <button title="Back to the cut before (Up)" aria-label="Cut before" onclick={() => toEdge(-1)}><Icon name="back" size={15} /></button>
  <button title="Play backwards; again for faster (J)" aria-label="Play backwards" aria-pressed={ui.shuttle < 0} onclick={() => shuttle(-1)}><Icon name="reverse" size={15} /></button>
  <button title="One frame back (,)" aria-label="One frame back" class="fr" onclick={() => stepFrame(-1)}>‹</button>
  <button class="go" title="Play or pause (Space, K)" aria-label={playing ? "Pause" : "Play"} onclick={toggle}><Icon name={playing ? "pause" : "play"} size={16} fill={!playing} /></button>
  <button title="One frame on (.)" aria-label="One frame on" class="fr" onclick={() => stepFrame(1)}>›</button>
  <button title="Play faster; again for faster still (L)" aria-label="Play faster" aria-pressed={ui.playing && ui.rate > 1} onclick={() => shuttle(1)}><Icon name="reverse" size={15} /></button>
  <button title="On to the next cut (Down)" aria-label="Next cut" onclick={() => toEdge(1)}><Icon name="forward" size={15} /></button>
  <button title="To the end (End)" aria-label="To the end" onclick={() => toEdge(Infinity)}><Icon name="end" size={15} /></button>
  <select aria-label="Speed" title="Speed" value={ui.shuttle < 0 ? -ui.shuttle : ui.rate} onchange={e => (ui.rate = +e.target.value)}>{#each [0.25, 0.5, 1, 1.25, 1.5, 2, 4] as r}<option value={r}>{ui.shuttle < 0 ? "-" : ""}{r}x</option>{/each}</select>
</div>
