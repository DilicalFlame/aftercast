<script>
  // What can be done with the stretch chosen: a bar over it.
  import { hint, keyOf } from "../ui/actions.svelte.js";
  import Icon from "../ui/Icon.svelte";
  import { app, ui, ax, pickOn, pickDo, overlap, askAbout, videoFrom, start } from "./core.svelte.js";
  import { copyPart } from "./seq.svelte.js";
  import { menu } from "./pop.js";
  import { hearItems } from "./menus.js";
  let { X, W, top } = $props();
  let me = $state(), wide = $state(0);
  let on = $derived(pickOn());
  let left = $derived(on ? Math.max(8, Math.min(W - wide - 8, (X(ui.pick[0]) + X(ui.pick[1])) / 2 - wide / 2)) : 0);
  let len = $derived(on ? (ui.original ? ui.pick[1] - ui.pick[0] : ax(ui.pick[1]) - ax(ui.pick[0])) : 0);
  function more(e) {
    const [a, b] = ui.pick, at = { clientX: e.clientX, clientY: e.clientY };
    menu(e, [["Hear it again, write the words anew", () => start("api/hear", { range: [a, b] })], ["Hear it again with another ear", () => menu(at, hearItems([a, b]))], app.A?.claude && ["Ask Claude about it", () => askAbout(a, b)],
      ["Make a short of it", () => videoFrom(a, b)], ui.video && ui.video !== "full" && ["Add it to the short that is open", () => videoFrom(a, b, true)],
      overlap(a, b, app.P.removed) >= 0.05 && ["Put back what was cut here", () => pickDo("restore")], "-", ["Zoom to it", () => pickDo("zoom"), keyOf("pick-zoom")]], { under: e.currentTarget });
  }
</script>

{#if on}
  <div class="pick" bind:this={me} bind:clientWidth={wide} role="toolbar" tabindex="-1" aria-label="The stretch chosen" style:left="{left}px" style:top="{Math.max(34, top - 54)}px" onpointerdown={e => e.stopPropagation()}>
    <b>{len.toFixed(1)} s</b>
    <button title="Play it{hint("play")}" onclick={() => pickDo("play")}><Icon name="play" size={17} />Play</button>
    <button aria-pressed={ui.loop} title="Again and again{hint("pick-loop")}" onclick={() => pickDo("loop")}><Icon name="loop" size={17} />Loop</button>
    <button title="How it sounds with this gone{hint("pick-preview")}" onclick={() => pickDo("preview")}><Icon name="trans" size={17} />Hear the join</button>
    <button class="cut" title="Cut it{hint("pick-cut")}" onclick={() => pickDo("cut")}><Icon name="cut" size={17} />Cut</button>
    <button title="Lift it out: its pictures go, its sound is silent, the time stays{hint("lift")}" onclick={() => pickDo("lift")}><Icon name="out" size={17} />Lift</button>
    <button title="Take it out, with its pictures, and close the hole{hint("extract")}" onclick={() => pickDo("extract")}><Icon name="trash" size={17} />Take out</button>
    <button title="No sound, the same time{hint("pick-mute")}" onclick={() => pickDo("mute")}><Icon name="mute" size={17} />Silence</button>
    <button title="Its picture and sound, to paste anywhere{hint("copy")}" onclick={copyPart}><Icon name="copy" size={17} />Copy</button>
    <button aria-label="More" title="More" onclick={more}><Icon name="more" size={18} /></button>
    <button aria-label="Let it go" title="Let it go{hint("let-go")}" onclick={() => pickDo("clear")}><Icon name="close" size={16} /></button>
  </div>
{/if}

<style>
  .pick { position: absolute; z-index: 8; display: flex; align-items: center; gap: 2px; padding: 5px; border-radius: 16px; background: var(--raised); box-shadow: 0 10px 34px #0009; width: max-content; cursor: default; }
  b { padding: 0 10px; font-weight: 600; font-variant-numeric: tabular-nums; }
  button { display: flex; align-items: center; gap: 7px; height: 36px; padding: 0 11px; border-radius: 11px; font-weight: 500; color: var(--dim); white-space: nowrap; }
  button:hover, [aria-pressed="true"] { background: var(--hover); color: var(--text); }
  .cut, .cut:hover { background: var(--marigold); color: var(--on-marigold); font-weight: 600; }
</style>
