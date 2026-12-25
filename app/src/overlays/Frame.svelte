<script>
  // The page of one overlay with its sample in it, exactly as OBS shows it. The page is closed
  // off, so it is told what to draw by messages.
  import { O, barVars, plugin, vars } from "./store.svelte.js";
  let { l, all, port, z, alone, frame = $bindable() } = $props();
  let ready = $state(false);
  const tell = (op, more) => frame?.contentWindow?.postMessage({ aftercast: op, ...more }, "*");
  let place = $derived(JSON.stringify(vars(l.overlay))), bar = $derived(JSON.stringify(barVars(all))), own = $derived(JSON.stringify(plugin(l.overlay).params_in_effect));
  $effect(() => { if (ready) tell("vars", { vars: JSON.parse(place) }); });
  $effect(() => { if (ready) tell("vars", { vars: JSON.parse(bar) }); });
  $effect(() => { if (ready) tell("push", { data: { plugins: { [l.overlay]: { params: JSON.parse(own) } } } }); });
  $effect(() => { if (ready) tell("sound", { on: O.view.sound && alone }); });
</script>

<iframe bind:this={frame} title={l.name} src="http://127.0.0.1:{port}/overlay/{l.overlay}?demo" tabindex="-1" style:z-index={z} onload={() => (ready = true)}></iframe>

<style>iframe { position: absolute; inset: 0; width: 1920px; height: 1080px; border: 0; pointer-events: none; color-scheme: normal; }</style>
