<script>
  // OBS is closed, or does not let us in: said once it is known, with the button that helps.
  import { api } from "../lib/api.js";
  import { go } from "../shell/shell.svelte.js";
  import Icon from "../ui/Icon.svelte";
  import { obs, openObs, showObs } from "./obs.svelte.js";
  let { on, text } = $props();
  let o = $state.raw(null); // what /api/start/obs says
  $effect(() => {
    if (!on) return;
    const see = () => api("/api/start/obs").then(got => (o = got), () => {});
    see(); const often = setInterval(see, 4000);
    return () => clearInterval(often);
  });
</script>

{#if o && !o.ok}
  <div class="ask" role="status">
    <Icon name="cam" size={26} />
    <div><b>{o.password ? "OBS wants its password" : o.running ? "OBS is getting ready" : o.installed ? "OBS is closed" : "OBS is not on this computer"}</b><p>{o.password ? "It is in OBS under Tools, WebSocket Server Settings, Show Connect Info." : o.running ? "If this stays: in OBS, Tools, WebSocket Server Settings, turn the server on." : o.installed ? text : "Aftercast shows, streams and records through it."}</p></div>
    {#if o.password}<button class="btn next bare" onclick={() => go("settings/obs")}>Enter it</button>
    {:else if o.running}<button class="btn raised" onclick={() => showObs(true)}><Icon name="window" size={17} />Show OBS</button>
    {:else if o.installed}<button class="btn next" disabled={obs.opening} onclick={openObs}><Icon name="play" size={17} />{obs.opening ? "Opening" : "Open OBS"}</button>
    {:else}<a class="btn next bare" href="https://obsproject.com/download" target="_blank" rel="noreferrer">Get OBS</a>{/if}
  </div>
{/if}

<style>
  .ask { display: flex; align-items: center; gap: 14px; text-align: left; padding: 14px 14px 14px 18px; border-radius: 20px; background: var(--raised); max-width: 620px; margin-top: 22px; } .ask > :global(svg) { color: var(--dim); flex: none; } .ask > div { flex: 1; } b { font: 700 18px var(--head); } p { color: var(--dim); font-size: 15px; } .btn { flex: none; }
</style>
