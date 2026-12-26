<script>
  // What OBS shows now, moving, through its Virtual Camera: the picture under the overlays.
  import { onMount } from "svelte";
  let { shows = $bindable(false) } = $props();
  let video = $state();
  const cams = async () => (await navigator.mediaDevices.enumerateDevices()).filter(d => d.kind === "videoinput");
  onMount(() => {
    let stream, over = false;
    const end = () => { shows = false; stream?.getTracks().forEach(t => t.stop()); };
    (async () => {
      let all = await cams();
      // Cameras have names only after one was allowed. Whether this one opens is all the same.
      if (all.some(c => !c.label)) { (await navigator.mediaDevices.getUserMedia({ video: true }).catch(() => null))?.getTracks().forEach(t => t.stop()); all = await cams(); }
      const obs = all.find(c => /obs/i.test(c.label));
      if (!obs || over) return;
      stream = await navigator.mediaDevices.getUserMedia({ video: { deviceId: { exact: obs.deviceId }, width: { ideal: 1920 }, height: { ideal: 1080 }, frameRate: { ideal: 60 } } });
      if (over) return end();
      stream.getTracks()[0].onended = () => (shows = false);
      video.srcObject = stream;
    })().catch(e => console.warn("camera:", e)); // the pictures of each source stay
    return () => { over = true; end(); };
  });
</script>

<!-- svelte-ignore a11y_media_has_caption -->
<video bind:this={video} autoplay muted playsinline class:shows onplaying={() => (shows = true)}></video>

<style>
  video { position: absolute; inset: 0; width: 100%; height: 100%; object-fit: contain; visibility: hidden; pointer-events: none; } .shows { visibility: visible; }
</style>
