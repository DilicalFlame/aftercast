<script>
  // How a file is read, in place of what it says about itself. Every clip of it follows.
  import Dialog from "../../ui/Dialog.svelte";
  import Choose from "../../ui/Choose.svelte";
  import { ui } from "../core.svelte.js";
  import { readAs, shelf } from "../files.svelte.js";
  let f = $derived(shelf.files.find(f => f.key === ui.reading)), read = $derived(f?.read ?? {});
  const close = () => (ui.reading = "");
  const set = (k, v) => { const now = { ...read, [k]: v }; if (v == null || v === 0 && k === "turn") delete now[k]; readAs(f.key, now); };
  const own = (v, all) => (v == null || all.some(o => o[0] === v) ? all : [...all, [v, String(v)]]);
  const round = v => +v.toFixed(3);
</script>

{#if f}
<Dialog width={460} label="Read it as" {close}>
  <div class="box">
    <h2>Read it as</h2><p title={f.name}>{f.name}</p>
    {#if f.kind === "video"}<div><span>Pictures a second</span><Choose label="Pictures a second" value={read.fps ?? null} options={own(read.fps, [[null, `As it says (${round(f.fps ?? 0)})`], ...[24, 25, 30, 50, 60].map(v => [v, String(v)])])} pick={v => set("fps", v)} /></div>{/if}
    {#if f.kind !== "audio"}
      <div><span>Shape of a pixel</span><Choose label="Shape of a pixel" value={read.pixel ?? null} options={own(read.pixel, [[null, `As it says (${round(f.pixel ?? 1)})`], [1, "Square"], [0.9091, "NTSC, 0.91"], [1.0667, "PAL, 1.07"], [1.3333, "HD wide, 1.33"], [2, "Squeezed, 2"]])} pick={v => set("pixel", v)} /></div>
      <div><span>Turned</span><Choose label="Turned" value={read.turn ?? 0} options={[[0, "Not at all"], [90, "To the right"], [180, "Upside down"], [270, "To the left"]]} pick={v => set("turn", v)} /></div>
      <div><span>Colours</span><Choose label="Colours" value={read.colours ?? null} options={[[null, "As it says"], ["hd", "As HD video"], ["sd", "As old video"], ["full", "From black to white"]]} pick={v => set("colours", v)} /></div>
    {/if}
    {#if f.sounds > 1}<div><span>Its sound</span><Choose label="Its sound" value={read.sound ?? null} options={[[null, "The first"], ...Array.from({ length: f.sounds }, (_, i) => [i, `Track ${i + 1}`])]} pick={v => set("sound", v)} /></div>{/if}
    <footer><button class="btn raised" disabled={!Object.keys(read).length} onclick={() => readAs(f.key, {})}>As the file says</button><button class="btn next" onclick={close}>Done</button></footer>
  </div>
</Dialog>
{/if}

<style>
  .box { padding: 24px; display: grid; gap: 8px; } h2 { margin: 0; font: 700 22px var(--head); } p { margin: -4px 0 8px; color: var(--dim); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .box div { display: flex; align-items: center; justify-content: space-between; } footer { display: flex; justify-content: flex-end; gap: 8px; margin-top: 12px; }
</style>
