<script>
  // Under the scenes, what is the same whatever is chosen: going live and recording, whether
  // viewers see this scene, how it comes on, and what is heard.
  import AskObs from "../live/AskObs.svelte";
  import Sound from "../live/Sound.svelte";
  import { L, by, length, paused, recording, tell } from "../live/live.svelte.js";
  import { clock } from "../lib/time.js";
  import { go } from "../shell/shell.svelte.js";
  import Choose from "../ui/Choose.svelte";
  import Icon from "../ui/Icon.svelte";
  import Ring from "../ui/Ring.svelte";
  import Field from "./Field.svelte";
  import { ALL, O, linked, open } from "./store.svelte.js";
  let { on } = $props();
  let v = $derived(L.v), scene = $derived(v.state.scene), here = $derived(O.scene === scene), t = $derived(v.obs.transitions), studio = $derived(v.obs.studio);
  let airing = $derived(v.begun && !v.state.ended && v.kind !== "overlays");
  const BLOCK = { live: "red", record: "marigold", rehearse: "sky" };
  const WORD = { live: "Live", record: "Recording", rehearse: "Rehearsal" };
  let word = $derived(v.kind === "record" && paused(v) ? "Paused" : WORD[v.kind]);
  let ticks = $derived(airing && (v.kind === "record" ? recording(v) : v.live_since));
  let says = $derived(!here ? `${airing ? "Viewers see" : "OBS shows"} ${scene}` : studio ? "Changes wait" : airing ? "Each change shows at once" : "OBS shows this scene");
  let own = $derived(t.own[O.scene]), fixed = name => t.all.find(x => x.name === name)?.fixed;
  let comes = $derived(own?.name ?? t.current), ms = $derived(own ? own.ms ?? t.ms : t.ms);
  const set = more => tell("edit_scene", { edit: { do: "transition", ...more } }), within = ms => Math.max(50, Math.min(20000, ms));
  let box = $state(), me = $state(), opened = $state(false);
  function place() {
    const r = me.getBoundingClientRect(), b = box.getBoundingClientRect();
    box.style.left = Math.max(8, Math.min(r.left + r.width / 2 - b.width / 2, innerWidth - b.width - 8)) + "px"; box.style.top = r.top - b.height - 10 + "px";
  }
  const putOn = () => tell("scene", { name: O.scene });
</script>

{#snippet block(kind, icon, name, run, { under, title, pressed } = {})}<button class="block {kind}" aria-pressed={pressed} {title} onclick={run}><span class="ring"><Ring size={130} /></span><Icon name={icon} size={24} width={2} /><b>{name}</b>{#if under}<time>{under}</time>{/if}</button>{/snippet}

{#if !linked()}<div class="closed"><AskObs {on} text="Your scenes, cameras and screens are in it. Without it only the overlays themselves can be changed." /></div>
{:else}
  <div class="dock">
    <section class="bar">
      {#if airing}
        {@render block(BLOCK[v.kind], v.kind === "record" ? "rec" : "live", word, () => go(v.kind), { under: ticks ? clock(length(v)) : "", title: "Back to it" })}
        {@render block("plain", v.state.privacy ? "eye" : "lock", v.state.privacy ? "Show screen" : "Hide screen", () => tell("privacy", by), { pressed: v.state.privacy, title: v.state.privacy ? "Show my screen again" : "Viewers see your privacy scene" })}
      {:else}
        {@render block("red", "live", "Go live", () => go("live"), { title: "Get your stream ready" })}
        {@render block("marigold", "rec", "Record", () => go("record"), { title: "Get a recording ready" })}
      {/if}
      <div class="mid">
        <div class="state"><div><b><i class:live={airing}></i>{airing ? "On air" : "Not live"}</b><small title={says}>{says}</small></div>
          {#if !here && !studio}{#if O.scene === ALL}<button class="act" title="Edit {scene}" onclick={() => open(scene)}><Icon name="note" size={16} /><span>Edit it</span></button>{:else}<button class="act go" title="Put {O.scene} on, with {comes}" onclick={putOn}><Icon name="play" size={15} /><span>Put it on</span></button>{/if}{/if}</div>
        <div class="how">
          <button class="act" bind:this={me} title="How scenes come on: {comes}{fixed(comes) ? '' : `, ${ms} ms`}" aria-haspopup="dialog" aria-expanded={opened} popovertarget="ways"><Icon name="swap" size={16} /><span>{comes}</span></button>
          <button class="act" aria-pressed={studio} title={studio ? "Studio mode is on. Turned off, what waits shows at once" : "Studio mode: get a scene ready before viewers see it"} onclick={() => tell("studio", { on: !studio })}><Icon name="split" size={16} /><span>Studio</span></button></div>
      </div>
      <div class="heard"><Sound row /></div>
    </section>
  </div>
  <div id="ways" class="ways" popover="auto" role="dialog" aria-label="How scenes come on" bind:this={box} ontoggle={e => { opened = e.newState === "open"; if (opened) place(); }}>
    <h2>How scenes come on</h2>
    <div class="set"><span>All scenes</span><Choose label="The transition of all scenes" value={t.current} options={t.all.map(x => [x.name, x.name])} pick={name => set({ name })} />
      <div>{#if !fixed(t.current)}<Field label="" title="How long it takes, in milliseconds" unit=" ms" step={50} value={t.ms} set={ms => set({ ms: within(ms) })} />{/if}</div></div>
    {#if O.scene !== ALL}<div class="set"><span title={O.scene}>{O.scene}</span><Choose label="The transition of {O.scene}" value={own?.name ?? ""} options={[["", "The same"], ...t.all.map(x => [x.name, x.name])]} pick={name => set({ scene: O.scene, name: name || null, ms: name ? own?.ms ?? t.ms : null })} />
      <div>{#if own && !fixed(own.name)}<Field label="" title="How long it takes, in milliseconds" unit=" ms" step={50} value={own.ms ?? t.ms} set={ms => set({ scene: O.scene, name: own.name, ms: within(ms) })} />{/if}</div></div>{/if}
  </div>
{/if}

<style>
  .dock, .closed { flex: none; display: grid; container-type: inline-size; } .closed :global(.ask) { margin: 0; max-width: none; }
  .bar { height: 104px; padding: 8px; border-radius: 22px; background: var(--panel); display: grid; grid-template-columns: 112px 112px minmax(190px, 1fr) minmax(150px, 1.3fr); gap: 8px; min-width: 0; }
  /* As on Home. */
  .block { position: relative; overflow: hidden; min-width: 0; padding: 12px 12px 10px 14px; border-radius: 16px; display: flex; flex-direction: column; justify-content: space-between; align-items: flex-start; text-align: left; transition: filter .12s; } .block:hover { filter: brightness(1.06); } .block > :not(.ring, time) { position: relative; }
  .block b { max-width: 100%; font: 800 20px/1.1 var(--head); white-space: nowrap; } .block time { position: absolute; right: 12px; top: 14px; font-weight: 600; font-size: 14px; font-variant-numeric: tabular-nums; } .ring { position: absolute; right: -58px; top: -34px; }
  .red { background: var(--red); color: var(--on-red); } .red .ring { color: var(--red-ring); } .marigold { background: var(--marigold); color: var(--on-marigold); } .marigold .ring { color: var(--marigold-ring); } .sky { background: var(--sky); color: var(--on-sky); } .sky .ring { color: var(--sky-ring); }
  .plain { background: var(--raised); } .plain:hover { background: var(--hover); filter: none; } .plain .ring { color: var(--hover); } .plain b { font-size: 17px; } .plain[aria-pressed="true"] { color: var(--marigold-text); }
  .mid { min-width: 0; display: grid; grid-template-rows: 42px 42px; gap: 4px; padding-left: 8px; } .state { min-width: 0; display: flex; align-items: center; gap: 8px; } .state > div { flex: 1; min-width: 0; display: grid; line-height: 1.3; } .state b { display: flex; align-items: center; gap: 8px; font-size: 15px; white-space: nowrap; } .state small { color: var(--dim); font-size: 13px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  i { width: 8px; height: 8px; border-radius: 50%; background: var(--faint); flex: none; } .live { background: var(--red); }
  .how { display: flex; gap: 6px; } .how .act { flex: 1 1 0; justify-content: center; }
  .act { min-width: 0; height: 42px; padding: 0 12px; border-radius: 14px; background: var(--raised); display: flex; align-items: center; gap: 8px; font-weight: 600; font-size: 14.5px; white-space: nowrap; } .act > :global(svg) { flex: none; } .act span { overflow: hidden; text-overflow: ellipsis; } .act:hover { background: var(--hover); } .act[aria-pressed="true"] { color: var(--marigold-text); } .state .act { flex: none; height: 36px; border-radius: 12px; }
  .go { background: var(--marigold); color: var(--on-marigold); } .go:hover { background: var(--marigold-ring); } .heard { min-width: 0; }
  .ways { position: fixed; inset: auto; margin: 0; border: 0; padding: 16px 16px 12px 20px; width: 380px; border-radius: 20px; background: var(--raised); color: var(--text); box-shadow: 0 18px 50px #0009; } .ways h2 { font-size: 17px; margin-bottom: 6px; } .ways :global(label) { background: var(--hover); padding: 0 10px; } .ways :global(.choose:hover) { background: var(--hover); }
  .set { display: grid; grid-template-columns: minmax(0, 1fr) auto 84px; align-items: center; gap: 8px; height: 46px; } .set span { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-weight: 500; } .set div { height: 36px; } .set :global(.choose) { max-width: 160px; overflow: hidden; }
  /* In a narrow window the sound has a line of its own. */
  @container (max-width: 700px) { .bar { height: auto; grid-template: 76px auto / 108px 108px minmax(0, 1fr); } .mid { grid-template-rows: 36px 36px; } .act { height: 36px; } .state .act span { display: none; } .heard { grid-column: 1 / -1; } }
  @container (max-width: 560px) { .bar { grid-template-columns: 64px 64px minmax(0, 1fr); } .block { padding: 0; align-items: center; justify-content: center; } .block b, .block time { position: absolute; width: 1px; height: 1px; overflow: hidden; clip-path: inset(50%); } }
</style>
