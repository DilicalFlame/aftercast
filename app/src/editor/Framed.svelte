<script>
  // The recording's picture in the upright frame of the video that is open, as it will be made,
  // and what an app on a phone lays over it.
  import { everyFrame } from "./frames.js";
  import { audio, ui } from "./core.svelte.js";
  import { paintUp, shownIn } from "./layers.js";
  // video: the one that is open. from: gives the element its picture is drawn from.
  let { video, from, style } = $props();
  let cv = $state();
  const W = 540, H = 960;
  $effect(() => everyFrame(() => {
    const pic = from(), t = audio.currentTime, { item, cuts } = video;
    if (!cv || !pic?.videoWidth || !item.vertical) return;
    const i = Math.max(0, cuts.findIndex(c => t >= c.start - 0.001 && t < c.end)), c = cuts[i], len = c ? c.end - c.start : 1;
    paintUp(cv.getContext("2d"), pic, W, H, item.vertical, shownIn(item, i), Math.max(0, Math.min(1, (t - (c?.start ?? 0)) / len)), len / (c?.speed ?? 1), item.vertical.x ?? 0.5);
  }));
</script>

<canvas bind:this={cv} width={W} height={H} {style}></canvas>
{#if ui.safe}<div class="safe" title="Words and faces inside this are not covered by the buttons of YouTube, Instagram or TikTok"></div>{/if}

<style>
  canvas { position: absolute; inset: 0; width: 100%; height: 100%; }
  /* The title and the buttons of the apps: a ninth at the top, a fifth at the bottom, and the right edge. */
  .safe { position: absolute; z-index: 4; left: 5%; right: 12%; top: 11%; bottom: 20%; border: 1px dashed #ffffff9c; border-radius: 6px; pointer-events: none; outline: 1px dashed #0006; }
</style>
