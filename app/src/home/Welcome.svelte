<script>
  // Getting the computer ready the first time. Everything can be skipped and is in Settings too.
  import { api, pathsOf } from "../lib/api.js";
  import { go, fail } from "../shell/shell.svelte.js";
  import { setKeys, table } from "../ui/actions.svelte.js";
  import Icon from "../ui/Icon.svelte";
  import Ring from "../ui/Ring.svelte";

  let { on } = $props();
  let obs = $state.raw(null), tube = $state.raw(null), tools = $state.raw(null);
  let busy = $state(""), password = $state(""), left = $state([]), chosen = $state(null), pickKey;
  const look = {
    obs: () => api("/api/start/obs").then(g => (obs = g), e => (obs = { error: e.message })),
    tube: () => api("/api/start/youtube").then(g => (tube = g), fail),
    tools: () => api("/api/start/tools").then(g => (tools = g), fail),
  };
  $effect(() => { if (!on) return; look.obs(); look.tube(); look.tools(); });
  // OBS is opened by hand and the tools take a while: look again now and then.
  $effect(() => { if (!on || (obs?.ok && !tools?.running)) return; const t = setInterval(() => { if (!obs?.ok) look.obs(); if (tools?.running) look.tools(); }, 3000); return () => clearInterval(t); });

  async function act(what, path, body = {}) {
    busy = what;
    try { return await api(path, body); } catch (e) { fail(e); } finally { busy = ""; }
  }
  const signIn = async () => { tube = (await act("tube", "/api/start/youtube")) ?? tube; };
  async function key() {
    const [path] = await pathsOf(pickKey.files).catch(e => (fail(e), []));
    if (path) tube = (await act("tube", "/api/start/youtube/key", { path })) ?? tube;
    pickKey.value = "";
  }
  const setPassword = async e => { e.preventDefault(); obs = (await act("obs", "/api/start/obs/password", { password })) ?? obs; password = ""; };

  let steps = $derived([
    { id: "obs", icon: "video", done: obs?.ok, title: obs?.ok ? "OBS is connected" : "Connect OBS", text: obs?.ok ? `With ${obs.scenes} ${obs.scenes === 1 ? "scene" : "scenes"}.${obs.overlays ? " Your overlays are in." : ""}` : "OBS makes the picture of your streams and recordings." },
    { id: "tube", icon: "live", done: tube?.ok, title: tube?.ok ? "Signed in to YouTube" : "Sign in to YouTube", text: tube?.ok ? "Your streams, chat and chapters go through your own account." : "Needed to go live, read the chat and send chapters. Aftercast never sees your password." },
    { id: "mic", icon: "mic", done: !!(obs?.mic && obs?.camera), title: obs?.mic || obs?.camera ? "Your microphone and camera" : "Pick your microphone and camera", text: obs?.ok ? ([obs.mic, obs.camera].filter(Boolean).join(" and ") || "None found") + (obs.mic || obs.camera ? " found in OBS" : " in OBS yet") : "They are found once OBS is connected." },
    { id: "tools", icon: "get", done: tools?.ok, title: tools?.ok ? "The listening tools are here" : "Get the listening tools", text: tools?.running ? tools.step || "Starting" : tools?.ok ? "What you say is written down on this computer." : "Writes down what you say, on this computer. Several GB, once." },
  ]);
  let done = $derived(steps.filter(s => s.done).length);
  let at = $derived(chosen ?? steps.find(s => !s.done && !left.includes(s.id))?.id);
</script>

<div class="all">
  <section>
    <Ring size={760} />
    <h1>{done === 4 ? "Your desk is ready" : "Let’s get your desk ready"}</h1>
    <p>Four things, about five minutes. You can skip any of them and come back.</p>
  </section>
  <div class="steps">
    <div class="top"><span aria-live="polite">{done} of 4 done</span><button class="btn" onclick={() => go("home")}>{done === 4 ? "Start" : "Skip for now"}</button></div>
    {#each steps as s (s.id)}
      {@const open = s.id === at && !s.done}
      <article class:open class:done={s.done}>
        <Icon name={s.icon} size={26} />
        <div class="what">
          <h2>{s.title}</h2><p>{s.text}</p>
          {#if open}
            {#if s.id === "obs" && obs}
              {#if obs.password}
                <form onsubmit={setPassword}><input class="field" type="password" bind:value={password} placeholder="OBS's password" aria-label="OBS's password" autocomplete="off"><button class="btn next" disabled={!password || busy}>Connect</button></form>
                <small>In OBS: Tools, WebSocket Server Settings, Show Connect Info</small>
              {:else}
                <div class="do">{#if obs.installed}<button class="btn next" onclick={() => act("obs", "/api/start/obs")}>Open OBS</button>{:else}<a class="btn next" href="https://obsproject.com/download" target="_blank" rel="noreferrer">Get OBS</a>{/if}<button class="btn" onclick={() => left.push("obs")}>Later</button></div>
                <small>In OBS, turn on Tools, WebSocket Server Settings, Enable WebSocket server</small>
              {/if}
            {:else if s.id === "tube" && tube}
              <div class="do">
                {#if tube.key}<button class="btn next" disabled={busy === "tube"} onclick={signIn}>{busy === "tube" ? "Waiting for your browser" : "Sign in with Google"}</button>
                {:else}<button class="btn next" onclick={() => pickKey.click()}>Choose your Google key</button><a class="btn" href="https://github.com/DilicalFlame/aftercast/wiki/Setup" target="_blank" rel="noreferrer">How to get one</a>{/if}
                <button class="btn" onclick={() => left.push("tube")}>I only record</button>
              </div>
              <small>{tube.key ? "Opens your browser and comes back here" : "A file you download from Google Cloud, once. It stays on this computer."}</small>
              <input type="file" accept=".json" hidden bind:this={pickKey} onchange={key}>
            {:else if s.id === "tools" && tools?.error}<small class="red">{tools.error}</small>{/if}
          {/if}
        </div>
        {#if s.done}<em><Icon name="check" />Done</em>
        {:else if s.id === "mic"}<button class="btn raised" disabled={!obs?.ok} onclick={() => go("settings/sound")}>Check them</button>
        {:else if s.id === "tools"}<button class="btn raised" disabled={!tools || tools.running} onclick={async () => { tools = (await act("tools", "/api/start/tools")) ?? tools; }}>{tools?.running ? "Downloading" : tools?.error ? "Try again" : "Download"}</button>
        {:else if !open}<button class="btn" onclick={() => (chosen = s.id)}>Open</button>{/if}
      </article>
    {/each}
    <p class="also keys">Keys like <span class="chips" role="group" aria-label="Keys">{#each [["before", "Aftercast"], ["premiere", "Premiere Pro"]] as [id, name]}<button aria-pressed={table().set === id} onclick={() => setKeys(id).catch(fail)}>{name}</button>{/each}</span></p>
    <p class="also">Everything here is also in Settings.</p>
  </div>
</div>

<style>
  .all { min-height: 100%; padding: 16px; display: grid; grid-template-columns: minmax(360px, 640fr) minmax(0, 928fr); }
  section { position: relative; overflow: hidden; border-radius: 30px; background: var(--marigold); color: var(--on-marigold); padding: 50px 42px; }
  section > :global(svg) { position: absolute; left: 190px; top: 260px; color: var(--marigold-ring); }
  h1 { position: relative; font-size: 72px; line-height: 74px; font-weight: 800; max-width: 520px; } section p { position: relative; font-size: 19px; line-height: 27px; font-weight: 500; margin: 48px 2px 0; max-width: 440px; }
  .steps { padding: 8px 32px 0 56px; max-width: 1100px; } .top { display: flex; justify-content: space-between; align-items: center; height: 56px; color: var(--dim); font-size: 16px; font-weight: 500; }
  article { min-height: 112px; border-radius: 26px; background: var(--panel); display: flex; align-items: center; gap: 28px; padding: 22px 28px 22px 30px; margin-bottom: 14px; }
  article > :global(svg) { color: var(--dim); flex: none; } .open { background: var(--raised); align-items: flex-start; } .open > :global(svg) { color: var(--marigold-text); margin-top: 8px; } .done > :global(svg) { color: var(--moss-text); }
  .open > .btn { align-self: center; background: var(--hover); }
  .what { flex: 1; min-width: 0; } h2 { font-size: 25px; color: var(--dim); } .open h2, .done h2 { color: var(--text); } .what p { color: var(--dim); font-size: 16px; margin-top: 5px; }
  .do, form { display: flex; gap: 8px; margin: 26px 0 10px; } form .field { width: 260px; height: 46px; background: var(--panel); font-size: 16px; } .do .btn, form .btn { height: 46px; border-radius: 14px; padding: 0 18px; } a { text-decoration: none; }
  small { font-size: 14px; color: var(--dim); display: block; margin-top: 8px; } em { font-style: normal; font-weight: 600; font-size: 16px; color: var(--moss-text); display: flex; align-items: center; gap: 8px; } em :global(svg) { width: 18px; }
  .also { color: var(--dim); font-size: 15px; margin: 24px 28px; } .keys { display: flex; align-items: center; gap: 12px; margin-bottom: 0; }
</style>
