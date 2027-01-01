<script module>
  // The sound of a clip's file as peaks, 100 a second: read once, for as long as the page is open.
  const heard = new Map();
  let ears;
  function peaksOf(url) {
    if (!heard.has(url)) heard.set(url, (async () => {
      ears ??= new OfflineAudioContext(1, 1, 8000); // ponytail: a sound is decoded whole; ask the server for peaks if hour-long files are laid here
      const b = await ears.decodeAudioData(await (await fetch(url)).arrayBuffer()), d = b.getChannelData(0), step = b.sampleRate / 100, out = new Uint8Array(Math.ceil(d.length / step));
      for (let i = 0; i < out.length; i++) { let m = 0; for (let k = Math.floor(i * step); k < (i + 1) * step && k < d.length; k++) if (Math.abs(d[k]) > m) m = Math.abs(d[k]); out[i] = m * 255; }
      const top = Math.max(1, ...out); return out.map(v => (v * 255) / top);
    })().catch(() => null));
    return heard.get(url);
  }
</script>

<script>
  // What a clip looks like on the timeline: its picture again and again, its words, or its sound.
  import { C, app, nr } from "./core.svelte.js";
  import { clipUrl, fileAt, fileRate, heardUrl, nameOf, sourceAt } from "./seq.svelte.js";
  import { loudest } from "./wave.js";
  let { clip: c, m, x, w, full, per, sound } = $props();

  let tag = $state(0), cv = $state(), peaks = $state.raw(null);
  $effect(() => { if (sound) peaksOf(heardUrl(c)).then(got => (peaks = got)); });
  // Only what shows of it is drawn: from `a` to `b`, in pixels from the clip's start.
  let a = $derived(Math.max(0, -x)), b = $derived(Math.min(w, full - x));
  $effect(() => {
    app.P; nr.rev; if (!cv || !peaks) return;
    const d = devicePixelRatio || 1, W = Math.max(1, Math.round((b - a) * d)), H = Math.round(cv.clientHeight * d); if (cv.width !== W) cv.width = W; if (cv.height !== H) cv.height = H;
    const g = cv.getContext("2d"); g.clearRect(0, 0, W, H); g.fillStyle = C.faint;
    const name = a + (tag ? tag + 18 : 0), len = peaks.length / 100;
    for (let k = Math.ceil(a / 5); k * 5 < b; k++) {
      if (k * 5 < name) continue;
      let s = fileAt(c, sourceAt(c, k * 5 * per)); if (c.loop && len) s %= len; if (s > len) break;
      const h = Math.max(3 * d, loudest(peaks, s, s + 5 * per * fileRate(c)) * (H - 10 * d));
      g.beginPath(); g.roundRect((k * 5 - a) * d, (H - h) / 2, 2 * d, h, d); g.fill();
    }
  });
  let src = $derived(sound || c.text ? "" : c.asset && m?.thumb ? `asset/thumb/${c.asset}` : m?.kind === "image" ? clipUrl(c) : "");
</script>

{#if sound}
  <canvas bind:this={cv} style:left="{a}px" style:width="{b - a}px"></canvas>
  {#if w > 40}<span class="dim" bind:clientWidth={tag} style:left="{a + 10}px">{nameOf(c)}</span>{/if}
{:else if src}<i style:background-image="url({JSON.stringify(src)})"></i>
{:else if m?.kind === "video"}<!-- svelte-ignore a11y_media_has_caption --><video src="{clipUrl(c)}#t={fileAt(c, c.from || 0) + 0.1}" preload="metadata" muted></video>
{:else if w > 24}<span style:left="{a + 10}px">{nameOf(c)}</span>{/if}

<style>
  i { position: absolute; inset: 0; background-size: auto 100%; background-repeat: repeat-x; }
  video { position: absolute; height: 100%; pointer-events: none; }
  canvas { position: absolute; top: 0; height: 100%; }
  span { position: absolute; top: 50%; translate: 0 -50%; white-space: nowrap; font-size: 13.5px; font-weight: 600; pointer-events: none; font-family: Figtree, var(--hindi), sans-serif; } .dim { color: var(--dim); font-weight: 500; }
</style>
