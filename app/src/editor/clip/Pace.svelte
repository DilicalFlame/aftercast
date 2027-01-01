<script>
  // How fast the clip in hand plays, in a small box: in per cent or by how long it is to last.
  import Dialog from "../../ui/Dialog.svelte";
  import Choose from "../../ui/Choose.svelte";
  import Switch from "../../ui/Switch.svelte";
  import { app, ax, doSeq, ui } from "../core.svelte.js";
  import { clipById, nameOf, picked, rate, reverseClip, runs, tlx } from "../seq.svelte.js";
  import Num from "../Num.svelte";

  let c = $derived(clipById(tlx.clip)), ids = $derived(picked().filter(id => runs(clipById(id))));
  let keep = $state(localStorage.getItem("pace") === "keep");
  $effect(() => { if (!c || !ids.length) ui.pace = false; });
  const play = (speed, more = {}) => doSeq({ do: "speed", ids, speed: Math.min(10, Math.max(0.1, speed)), keep, ...more });
  let len = $derived(app.Q && c ? ax(c.end) - ax(c.start) : 0);
  const close = () => (ui.pace = false);
</script>

{#if c}
<Dialog width={400} label="Speed" {close}>
  <div class="box">
    <h2>Speed</h2><p title={nameOf(c)}>{ids.length > 2 ? `${ids.length} clips` : nameOf(c)}</p>
    <div class="nums"><Num label="Speed" value={+(rate(c) * 100).toFixed(1)} min={10} max={1000} step={5} unit="%" base={100} onchange={v => play(v / 100)} />
      <Num label="Lasts" value={+len.toFixed(2)} min={0.1} max={3600} step={0.1} unit=" s" title="How long it is to last" onchange={v => doSeq({ do: "speed", ids, speed: Math.min(10, Math.max(0.1, (rate(c) * len) / v)), keep: false })} /></div>
    <div class="chips strip">{#each [25, 50, 100, 200, 400] as v}<button aria-pressed={Math.abs(rate(c) * 100 - v) < 0.5} onclick={() => play(v / 100)}>{v}%</button>{/each}</div>
    <Choose label="What follows" value={keep ? "keep" : "move"} options={[["move", "What follows moves along"], ["keep", "It stays as long as it is"]]} pick={v => { keep = v === "keep"; localStorage.setItem("pace", v); }} />
    <Switch label="Keep the voice as it is" on={!c.tape} set={v => play(rate(c), { tape: !v, keep: true })} />
    <Switch label="Backwards" on={!!c.unreversed} set={() => reverseClip(c.id)} />
    <button class="btn raised" onclick={close}>Done</button>
  </div>
</Dialog>
{/if}

<style>
  .box { padding: 24px; display: grid; gap: 14px; } h2 { margin: 0; font: 700 22px var(--head); }
  p { margin: -10px 0 0; color: var(--dim); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .nums { display: grid; grid-template-columns: 1fr 1fr; gap: 8px; } .btn { justify-self: end; }
</style>
