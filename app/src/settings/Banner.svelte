<script>
  // How YouTube or OBS stands, over its settings.
  import { api, pathsOf } from "../lib/api.js";
  import { go, fail, say } from "../shell/shell.svelte.js";
  import Icon from "../ui/Icon.svelte";
  import Ring from "../ui/Ring.svelte";
  import { P, lookObs } from "./prefs.svelte.js";
  let { what } = $props();
  let tube = $state.raw(null), busy = $state(false), sure = $state(false), file = $state();
  // svelte-ignore state_referenced_locally
  if (what === "Tube") api("/api/start/youtube").then(t => (tube = t), fail);
  async function act(path, body = {}) { busy = true; try { return await api(path, body); } catch (e) { fail(e); } finally { busy = false; } }
  async function key() { const [path] = await pathsOf(file.files).catch(e => (fail(e), [])); file.value = ""; if (path) tube = (await act("/api/start/youtube/key", { path })) ?? tube; }
  async function leave() {
    if (!sure) { sure = true; setTimeout(() => (sure = false), 4000); return; }
    if (await act("/api/prefs/youtube/leave")) { tube = { ...tube, ok: false }; say("Signed out"); }
    sure = false;
  }
  const again = async () => { busy = true; await lookObs(); busy = false; };
</script>

{#if what === "Tube"}
  <section class="tube" class:off={!tube?.ok}>
    <Ring size={300} />
    <div><h2>{!tube ? "Looking" : tube.ok ? "You are signed in" : tube.key ? "You are not signed in" : "No Google key yet"}</h2><p>{tube?.ok ? "Aftercast can go live, read the chat and change descriptions." : tube?.key ? "It opens your browser and comes back here. Aftercast never sees your password." : tube ? "A file you download from Google Cloud, once. It stays on this computer." : ""}</p></div>
    {#if tube?.ok}<button disabled={busy} onclick={leave}>{sure ? "Press again to sign out" : "Sign out"}</button>
    {:else if tube?.key}<button disabled={busy} onclick={async () => { tube = (await act("/api/start/youtube")) ?? tube; }}>{busy ? "Waiting for your browser" : "Sign in with Google"}</button>
    {:else if tube}<button onclick={() => file.click()}>Choose the file</button>{/if}
    <input type="file" accept=".json" hidden bind:this={file} onchange={key}>
  </section>
{:else}
  {@const o = P.obs}
  <section class="obs" class:off={!o?.ok}>
    <Ring size={300} />
    <div><h2>{!o || busy ? "Looking for OBS" : o.ok ? "OBS is connected" : o.password ? "OBS wants its password" : o.installed ? "OBS is closed" : "OBS is not here"}</h2><p>{!o ? "" : o.ok ? `${o.scenes} ${o.scenes === 1 ? "scene" : "scenes"}. ${o.overlays ? "Your overlays are in." : "Your overlays are not in it yet."}` : o.password ? "It is under Tools, WebSocket Server Settings, Show Connect Info. Give it below." : o.installed ? "Or its WebSocket server is off: Tools, WebSocket Server Settings." : "It makes the picture of your streams and recordings."}</p></div>
    {#if o && !o.ok && o.installed && !o.password}<button disabled={busy} onclick={() => act("/api/start/obs")}>Open OBS</button>{/if}
    {#if o?.ok && !o.overlays}<button onclick={() => go("overlays")}>Put them in</button>{/if}
    <button disabled={busy} onclick={again}><Icon name="redo" size={17} />{o?.ok ? "Connect again" : "Look again"}</button>
  </section>
{/if}

<style>
  section { position: relative; overflow: hidden; border-radius: 26px; min-height: 142px; padding: 26px 24px 26px 28px; display: flex; align-items: center; gap: 10px; margin-bottom: 16px; }
  section > :global(svg) { position: absolute; right: 20px; top: -40px; } div { flex: 1; position: relative; } h2 { font-size: 32px; font-weight: 800; } p { font-size: 16px; font-weight: 500; margin-top: 8px; max-width: 560px; }
  .tube { background: var(--red); color: var(--on-red); } .tube > :global(svg) { color: var(--red-ring); } .obs { background: var(--moss); color: var(--on-moss); } .obs > :global(svg) { color: var(--moss-ring); }
  .off { background: var(--panel); color: var(--text); } .off > :global(svg) { color: var(--raised); }
  button { position: relative; height: 44px; padding: 0 17px; border-radius: 14px; font-weight: 600; display: flex; align-items: center; gap: 8px; } .tube button { background: var(--on-red); color: var(--red); } .obs button { background: var(--on-moss); color: var(--moss); } .off button { background: var(--marigold); color: var(--on-marigold); } .off button:last-of-type:not(:first-of-type) { background: var(--raised); color: var(--text); }
  button:disabled { opacity: .7; }
</style>
