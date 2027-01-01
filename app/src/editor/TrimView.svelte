<script>
  // A cut, opened: the last frame before it and the first after, as the export will have them,
  // and the cut moved by frames. Both sides together, or the one that was pressed alone.
  import { onMount } from "svelte";
  import { can, hint } from "../ui/actions.svelte.js";
  import Icon from "../ui/Icon.svelte";
  import { app, audio, ax, clock, doSeq, playSpan, un, ui } from "./core.svelte.js";
  import { sourceAt, beside, clipById, media, nameOf, seq } from "./seq.svelte.js";

  let right = $derived(clipById(ui.cut)), left = $derived(right && beside(right, "start"));
  let side = $state("both"), looping = $state(false);
  $effect(() => { if (!right || !left) ui.cut = ""; }); // one of them is gone
  let fps = $derived(seq()?.fps || 30), at = $derived(right ? ax(right.start) : 0);
  const src = (c, t) => `media/frame?clip=${encodeURIComponent(c.id)}&at=${t.toFixed(4)}&v=${encodeURIComponent(c.file ?? c.asset)}`;
  let frames = $derived(!left || !right ? [] : [
    { side: "left", c: left, src: src(left, sourceAt(left, ax(left.end) - ax(left.start) - 1 / fps)), name: "Before" },
    { side: "right", c: right, src: src(right, right.from || 0), name: "After" },
  ]);
  // Pressed again before the last one is done, it goes on from there.
  let want = null, asked = 0;
  async function move(n) {
    const me = ++asked, to = (side === "right" ? at : want ?? at) + n / fps;
    want = to; await put(to); if (me === asked) want = null;
  }
  const put = to => {
    if (side === "both") return doSeq({ do: "edge", id: left.id, side: "end", to, how: "roll" });
    if (side === "left") return doSeq({ do: "edge", id: left.id, side: "end", to, how: "ripple" });
    return doSeq({ do: "edge", id: right.id, side: "start", to, how: "ripple" });
  };
  // Two seconds round the cut, again and again, until it is stopped.
  function loop() {
    looping = !looping;
    if (!looping) return audio.pause();
    playSpan(un(Math.max(0, at - 1)), un(at + 1), { loop: true });
  }
  let on = false; // it was heard to play
  $effect(() => { if (on && !ui.playing) looping = false; on = ui.playing; });
  const close = () => { if (looping) audio.pause(); ui.cut = ""; };
  onMount(() => can("cut", { "cut-frame-back": () => move(-1), "cut-frame-on": () => move(1), "cut-five-back": () => move(-5), "cut-five-on": () => move(5), "cut-loop": loop, "cut-close": close }));
</script>

{#if left && right}
<div class="trim" class:looping>
  <div class="two">
    {#each frames as f (f.side)}
      <button class:on={side === f.side || side === "both"} aria-pressed={side === f.side} title={side === f.side ? "Move both sides again" : "Move this side alone"} onclick={() => (side = side === f.side ? "both" : f.side)}>
        {#if media(f.c)?.kind === "audio" || f.c.text}<Icon name={f.c.text ? "text" : "music"} size={40} />{:else}<img src={f.src} alt="{f.name} the cut">{/if}
        <span title={nameOf(f.c)}>{nameOf(f.c)}</span></button>
    {/each}
  </div>
  <div class="bar" role="group" aria-label="Move the cut">
    <b>{clock(at, 2)}</b><span class="grow"></span>
    <button class="btn small raised bare" title="Five frames back{hint("cut-five-back")}" onclick={() => move(-5)}>-5</button>
    <button class="btn small raised bare" title="One frame back{hint("cut-frame-back")}" onclick={() => move(-1)}>-1</button>
    <button class="go" title="Play round the cut{hint("cut-loop")}" aria-label={looping ? "Stop" : "Play round the cut"} onclick={loop}><Icon name={looping ? "pause" : "loop"} size={18} /></button>
    <button class="btn small raised bare" title="One frame on{hint("cut-frame-on")}" onclick={() => move(1)}>+1</button>
    <button class="btn small raised bare" title="Five frames on{hint("cut-five-on")}" onclick={() => move(5)}>+5</button>
    <span class="grow end"><em>{{ both: "Both sides", left: "Before alone", right: "After alone" }[side]}</em></span>
    <button class="tool" title="Close{hint("cut-close")}" aria-label="Close" onclick={close}><Icon name="close" size={18} /></button>
  </div>
</div>
{/if}

<style>
  .trim { position: absolute; inset: 0; z-index: 7; display: grid; grid-template-rows: minmax(0, 1fr) 46px; gap: 6px; background: var(--page); } .looping { background: none; } .looping .two { visibility: hidden; } .looping .bar { background: var(--page); }
  .two { min-height: 0; display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 8px; }
  .two button { position: relative; min-height: 0; border-radius: 16px; overflow: hidden; background: #000; color: #f6f5f2; display: grid; place-items: center; box-shadow: inset 0 0 0 2px transparent; } .two button::after { content: ""; position: absolute; inset: 0; border-radius: inherit; border: 3px solid transparent; } .two .on::after { border-color: var(--marigold); }
  img { position: absolute; inset: 0; width: 100%; height: 100%; object-fit: contain; }
  .two span { position: absolute; left: 10px; bottom: 10px; max-width: calc(100% - 20px); padding: 2px 9px; border-radius: 9px; background: #101011; font-size: 13px; font-weight: 500; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .bar { display: flex; align-items: center; gap: 6px; } .bar b { font: 700 20px var(--head); font-variant-numeric: tabular-nums; width: 110px; } .grow { flex: 1; } .end { text-align: right; } em { font-style: normal; color: var(--dim); font-size: 14px; margin-right: 6px; }
  .go { width: 40px; height: 40px; border-radius: 50%; background: var(--text); color: var(--page); display: grid; place-items: center; }
</style>
