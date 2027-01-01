<script>
  // A scene that viewers do not see, moving: OBS makes one picture of it after another, the next
  // as soon as the last is there. The Virtual Camera has only the scene that is on.
  let { scene, width, shows = $bindable(false) } = $props();
  const EVERY = 30; // ms: about as smooth as a stream, and light beside one
  let canvas = $state(), wide = $derived(Math.ceil(Math.min(1920, width * devicePixelRatio) / 160) * 160);
  const nap = ms => new Promise(r => setTimeout(r, ms));
  $effect(() => {
    const of = scene, paper = canvas?.getContext("2d");
    if (!paper) return;
    let over = false;
    (async () => {
      while (!over) {
        const began = performance.now();
        try {
          if (document.hidden) { await nap(300); continue; }
          const got = await fetch(`/engine/live/frame?of=${encodeURIComponent(of)}&width=${wide}`);
          if (!got.ok) throw new Error(got.statusText);
          const p = await createImageBitmap(await got.blob());
          if (over) return p.close();
          if (canvas.width !== p.width || canvas.height !== p.height) { canvas.width = p.width; canvas.height = p.height; }
          paper.drawImage(p, 0, 0); p.close(); shows = true;
          await nap(Math.max(0, EVERY - (performance.now() - began)));
        } catch { // the pictures of each source stay, until OBS answers again
          if (over) return;
          shows = false; await nap(1500);
        }
      }
    })();
    return () => { over = true; shows = false; };
  });
</script>

<canvas bind:this={canvas} class:shows></canvas>

<style>canvas { position: absolute; inset: 0; width: 100%; height: 100%; object-fit: contain; visibility: hidden; pointer-events: none; } .shows { visibility: visible; }</style>
