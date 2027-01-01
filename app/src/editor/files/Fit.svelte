<script>
  // Four marks are set and do not agree: asked once what gives way.
  import Dialog from "../../ui/Dialog.svelte";
  import { ax, ui } from "../core.svelte.js";
  import { put } from "../files.svelte.js";
  const { push, part } = ui.fitting, has = ui.viewer.to - ui.viewer.from, hole = ax(ui.pick[1]) - ax(ui.pick[0]), pace = has / hole;
  const close = () => (ui.fitting = null), go = speed => { close(); put(push, { part, speed }); };
  const s = v => `${v.toFixed(2)} s`;
</script>

<Dialog width={440} label="They are not as long" {close}>
  <div class="box">
    <h2>They are not as long</h2>
    <p>The part of the file is {s(has)}, the place for it {s(hole)}.</p>
    <button class="btn next" disabled={pace < 0.1 || pace > 10} onclick={() => go(true)}>Change its speed to {Math.round(pace * 100)}%</button>
    <button class="btn raised" onclick={() => go(false)}>{has > hole ? "Leave out its end" : "Keep its speed, end earlier"}</button>
  </div>
</Dialog>

<style>.box { padding: 24px; display: grid; gap: 12px; } h2 { margin: 0; font: 700 22px var(--head); } p { margin: 0 0 6px; color: var(--dim); }</style>
