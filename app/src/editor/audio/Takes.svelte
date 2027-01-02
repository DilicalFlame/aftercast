<script>
  // How much of each take of the voice is heard: the voice alone, without echo, as from a
  // studio. One that is not made yet is made from here.
  import { app } from "../core.svelte.js";
  import { live, tlx } from "../seq/clips.svelte.js";
  import { size } from "../../lib/projects.js";
  import Dialog from "../../ui/Dialog.svelte";
  import Icon from "../../ui/Icon.svelte";
  import Slide from "../../ui/Slide.svelte";
  import { TAKES, made, make, muchOf, setMuch } from "./takes.svelte.js";
  let need = $state(null); // the model that is asked about
  let busy = $derived(!!app.job?.running), any = $derived(app.P?.sound?.made.length || app.Q?.seq.voice_chain?.length);
  const go = async (name, fetch) => { need = null; const n = await make(name, fetch); if (n) need = { ...n, take: name }; };
  const hold = on => (tlx.raw = on);
</script>

<svelte:window onpointerup={() => hold(false)} onblur={() => hold(false)} />
<div class="top"><h3>Your voice</h3><button class="tool" class:on={tlx.raw} disabled={!any} title="Hold to hear it as it was recorded" aria-label="Hold to hear it as it was recorded" onpointerdown={() => hold(true)}><Icon name="eye" size={18} /></button></div>
{#each TAKES as [name, label, title]}
  {#if made(name)}<Slide {label} {title} value={Math.round(muchOf(name) * 100)} say={v => (v ? v + "%" : "Off")} {...live((v, how) => setMuch(name, v / 100, how))} />
  {:else}<div class="set" {title}><span>{label}</span><button class="make" disabled={busy} onclick={() => go(name)}>Make it</button></div>{/if}
{/each}

{#if need}
  <Dialog width={460} label="Something to fetch" close={() => (need = null)}>
    <div class="ask"><h2>{need.name}</h2><p>This needs it once, {size(need.size)}. It works on this computer: your voice goes nowhere.</p><p class="by">Licence: {need.licence}</p>
      <div class="row"><button class="btn raised" onclick={() => (need = null)}>Not now</button><button class="btn next" onclick={() => go(need.take, true)}>Fetch and go on</button></div></div>
  </Dialog>
{/if}

<style>
  .top { display: flex; align-items: center; justify-content: space-between; margin: 10px 0 0; } h3 { font: 600 15.5px var(--ui); margin: 0; }
  .tool.on { background: var(--hover); color: var(--text); } .make { font-weight: 600; color: var(--marigold-text); } .make:disabled { opacity: .45; }
  .ask { padding: 30px; } h2 { font: 700 24px var(--head); padding-right: 40px; } p { margin-top: 10px; line-height: 1.4; } .by { color: var(--dim); font-size: 14px; }
  .row { display: flex; justify-content: flex-end; gap: 10px; margin-top: 24px; }
</style>
