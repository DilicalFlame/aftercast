<script>
  // The player's buttons. The keys do more: J and L backwards and faster, the comma and the
  // full stop by one frame, the arrows up and down from cut to cut.
  import { hint, keyOf } from "../ui/actions.svelte.js";
  import Icon from "../ui/Icon.svelte";
  import { menu } from "./pop.js";
  import { ui, audio, toggle, stepFrame, toEdge, seekTo, un, ax, total } from "./core.svelte.js";
  let playing = $derived(ui.playing || ui.shuttle < 0);
  const go = d => seekTo(un(Math.max(0, Math.min(total(), ax(audio.currentTime) + d))));
  let speed = $derived(ui.shuttle < 0 ? ui.shuttle : ui.rate);
</script>

<div role="group" aria-label="Playback">
  <button class="tool far" title="To the start{hint("to-start")}" aria-label="To the start" onclick={() => toEdge(-Infinity)}><Icon name="first" /></button>
  <button class="tool five" title="Back five seconds{hint("five-back")}" aria-label="Back five seconds" onclick={() => go(-5)}><Icon name="b10" /></button>
  <button class="tool" title="One frame back{hint("frame-back")}" aria-label="One frame back" onclick={() => stepFrame(-1)}><Icon name="stepb" /></button>
  <button class="go" title="Play or pause{hint("play")}" aria-label={playing ? "Pause" : "Play"} onclick={toggle}><Icon name={playing ? "pause" : "play"} size={22} /></button>
  <button class="tool" title="One frame on{hint("frame-on")}" aria-label="One frame on" onclick={() => stepFrame(1)}><Icon name="stepf" /></button>
  <button class="tool five" title="On five seconds{hint("five-on")}" aria-label="On five seconds" onclick={() => go(5)}><Icon name="f10" /></button>
  <button class="tool far" title="To the end{hint("to-end")}" aria-label="To the end" onclick={() => toEdge(Infinity)}><Icon name="last" /></button>
  <button class="speed" title="How fast it plays. {keyOf("faster")} for faster, {keyOf("backwards")} backwards" aria-label="Speed" onclick={e => menu(e, [0.5, 1, 1.25, 1.5, 2, 4].map(r => [r + "x", () => (ui.rate = r), null, r === ui.rate]), { under: e.currentTarget })}>{speed}x</button>
</div>

<style>
  div { display: flex; align-items: center; gap: 4px; }
  .go { width: 44px; height: 44px; border-radius: 50%; background: var(--text); color: var(--page); display: grid; place-items: center; margin: 0 2px; }
  .go:hover { background: var(--dim); }
  .speed { min-width: 48px; height: 36px; border-radius: 11px; font-weight: 500; color: var(--dim); } .speed:hover { background: var(--raised); color: var(--text); }
</style>
