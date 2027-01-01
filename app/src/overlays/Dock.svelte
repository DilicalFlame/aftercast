<script>
  // Under the picture, a bar that is the same whatever is chosen: whether viewers see this scene,
  // how it comes on, and what is heard. In studio mode, over it, what viewers see now and the
  // button that puts this on.
  import { tick } from "svelte";
  import AskObs from "../live/AskObs.svelte";
  import ScenePic from "../live/ScenePic.svelte";
  import Sound from "../live/Sound.svelte";
  import { L, by, length, paused, recording, tell } from "../live/live.svelte.js";
  import { clock } from "../lib/time.js";
  import { go } from "../shell/shell.svelte.js";
  import Choose from "../ui/Choose.svelte";
  import Icon from "../ui/Icon.svelte";
  import Camera from "./Camera.svelte";
  import Field from "./Field.svelte";
  import { ALL, O, linked, open, picked } from "./store.svelte.js";
  let { on } = $props();
  let v = $derived(L.v), scene = $derived(v.state.scene), here = $derived(O.scene === scene), t = $derived(v.obs.transitions), studio = $derived(v.obs.studio);
  let airing = $derived(v.begun && !v.state.ended && v.kind !== "overlays");
  const WORD = { live: "Live", record: "Recording", rehearse: "Rehearsal" };
  let word = $derived(!airing ? "Not live" : v.kind === "record" && paused(v) ? "Paused" : WORD[v.kind]);
  let ticks = $derived(airing && (v.kind === "record" ? recording(v) : v.live_since));
  let says = $derived(!here ? `${airing ? "Viewers see" : "OBS shows"} ${scene}` : studio ? "Changes wait" : airing ? "Each change shows at once" : "OBS shows this scene");
  let own = $derived(t.own[O.scene]), fixed = name => t.all.find(x => x.name === name)?.fixed;
  let comes = $derived(own?.name ?? t.current), ms = $derived(own ? own.ms ?? t.ms : t.ms);
  const set = more => tell("edit_scene", { edit: { do: "transition", ...more } }), within = ms => Math.max(50, Math.min(20000, ms));
  let ours = $derived(picked().some(l => l.overlay)), shows = $state(false);
  let box = $state(), me = $state(), opened = $state(false);
  async function ways() {
    box.togglePopover(); await tick();
    const r = me.getBoundingClientRect(), b = box.getBoundingClientRect();
    box.style.left = Math.max(8, Math.min(r.left + r.width / 2 - b.width / 2, innerWidth - b.width - 8)) + "px"; box.style.top = r.top - b.height - 10 + "px";
  }
  const putOn = () => tell("scene", { name: O.scene });
</script>

{#if !linked()}<div class="closed"><AskObs {on} text="Your scenes, cameras and screens are in it. Without it only the overlays themselves can be changed." /></div>
{:else}
  <div class="dock">
    {#if studio}
      <section class="studio">
        <div class="seen">{#if !shows && !here}<ScenePic scene={scene} />{/if}{#if on && v.obs.camera}<Camera bind:shows />{/if}{#if !v.obs.camera}<button onclick={() => tell("camera")}><Icon name="play" size={16} />Start the picture</button>{/if}<b class:live={airing}><i></i>{scene}</b></div>
        <div class="what"><h2>{here ? "What you move here waits" : O.scene === ALL ? "Choose a scene to get ready" : `${O.scene} is getting ready`}</h2>
          <p>{ours ? "Aftercast's overlays, settings and filters do not wait: they change for viewers at once." : `Viewers go on seeing ${scene} as it was until you put this on.`}</p></div>
        {#if O.scene !== ALL}<button class="btn next big" title={`With ${comes}`} onclick={putOn}><Icon name="live" size={19} />Put it on</button>{/if}
      </section>
    {/if}
    <section class="bar">
      <div class="state"><b class:live={airing}>{#if airing}<i></i>{/if}{word}{#if ticks}<time>{clock(length(v))}</time>{/if}</b><small title={says}>{says}</small></div>
      {#if airing}<button class="act" aria-pressed={v.state.privacy} title={v.state.privacy ? "Show my screen" : "Hide my screen"} onclick={() => tell("privacy", by)}><Icon name={v.state.privacy ? "eye" : "lock"} size={16} /><span>{v.state.privacy ? "Show my screen" : "Hide my screen"}</span></button><button class="act" title="Back to it" aria-label="Back to it" onclick={() => go(v.kind)}><Icon name="left" size={16} /></button>
      {:else}<button class="act" title="Go live" onclick={() => go("live")}><Icon name="live" size={16} /><span>Go live</span></button><button class="act" title="Record" onclick={() => go("record")}><Icon name="rec" size={16} /><span>Record</span></button>{/if}
      {#if !here && !studio}{#if O.scene === ALL}<button class="act" title="Edit {scene}" onclick={() => open(scene)}><Icon name="note" size={16} /><span>Edit {scene}</span></button>{:else}<button class="act go" title="Put {O.scene} on" onclick={putOn}><Icon name="play" size={15} /><span>Put it on</span></button>{/if}{/if}
      <hr>
      <button class="act" bind:this={me} title="How scenes come on" aria-haspopup="dialog" aria-expanded={opened} onclick={ways}><Icon name="swap" size={16} /><span>{comes}</span>{#if !fixed(comes)}<small>{ms} ms</small>{/if}</button>
      <button class="act" class:lit={studio} aria-pressed={studio} title={studio ? "Studio mode is on. Turned off, what waits shows at once" : "Studio mode: get a scene ready before viewers see it"} onclick={() => tell("studio", { on: !studio })}><Icon name="split" size={16} /><span>Studio</span></button>
      <div class="heard"><Sound row /></div>
    </section>
  </div>
  <div class="ways" popover="auto" role="dialog" aria-label="How scenes come on" bind:this={box} ontoggle={e => (opened = e.newState === "open")}>
    <h2>How scenes come on</h2>
    <div class="set"><span>All scenes</span><Choose label="The transition of all scenes" value={t.current} options={t.all.map(x => [x.name, x.name])} pick={name => set({ name })} />
      <div>{#if !fixed(t.current)}<Field label="" title="How long it takes, in milliseconds" unit=" ms" step={50} value={t.ms} set={ms => set({ ms: within(ms) })} />{/if}</div></div>
    {#if O.scene !== ALL}<div class="set"><span title={O.scene}>{O.scene}</span><Choose label="The transition of {O.scene}" value={own?.name ?? ""} options={[["", "The same"], ...t.all.map(x => [x.name, x.name])]} pick={name => set({ scene: O.scene, name: name || null, ms: name ? own?.ms ?? t.ms : null })} />
      <div>{#if own && !fixed(own.name)}<Field label="" title="How long it takes, in milliseconds" unit=" ms" step={50} value={own.ms ?? t.ms} set={ms => set({ scene: O.scene, name: own.name, ms: within(ms) })} />{/if}</div></div>{/if}
  </div>
{/if}

<style>
  .dock, .closed { flex: none; display: grid; gap: 8px; container-type: inline-size; } .closed :global(.ask) { margin: 0; max-width: none; }
  section { background: var(--panel); border-radius: 20px; display: flex; align-items: center; min-width: 0; }
  .bar { height: 58px; padding: 0 8px 0 18px; gap: 6px; } .state { flex: none; min-width: 92px; max-width: 200px; margin-right: 8px; display: grid; line-height: 1.3; } .state b { display: flex; align-items: center; gap: 8px; font-size: 15px; white-space: nowrap; } .state small { color: var(--dim); font-size: 13px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  i { width: 8px; height: 8px; border-radius: 50%; background: var(--faint); flex: none; } .live i, .state i { background: var(--red); } time { color: var(--dim); font-weight: 600; font-variant-numeric: tabular-nums; }
  hr { width: 1px; height: 24px; border: 0; margin: 0 4px 0 auto; background: var(--line); flex: none; }
  .act { flex: none; height: 42px; min-height: 0; padding: 0 13px; border-radius: 14px; background: var(--raised); display: flex; align-items: center; gap: 8px; font-weight: 600; font-size: 14.5px; white-space: nowrap; } .act span { max-width: 130px; overflow: hidden; text-overflow: ellipsis; } .act small { color: var(--dim); font-weight: 500; font-size: 13px; } .act:hover { background: var(--hover); } .act[aria-pressed="true"] { color: var(--marigold-text); }
  .go { background: var(--marigold); color: var(--on-marigold); } .go:hover { background: var(--marigold-ring); } .heard { flex: 0 1 390px; min-width: 212px; overflow: hidden; }
  .studio { height: 142px; padding: 8px 18px 8px 8px; gap: 20px; } .seen { position: relative; height: 126px; aspect-ratio: 16 / 9; flex: none; border-radius: 14px; overflow: hidden; background: #101116; display: grid; place-items: center; } .seen button { display: flex; align-items: center; gap: 8px; height: 36px; min-height: 0; padding: 0 12px; border-radius: 11px; color: #cfcdc8; font-weight: 600; font-size: 14px; } .seen button:hover { background: #fff2; }
  .seen b { position: absolute; left: 7px; bottom: 7px; max-width: calc(100% - 14px); height: 24px; padding: 0 10px; border-radius: 8px; background: #000b; color: #fff; display: flex; align-items: center; gap: 7px; font-size: 13px; white-space: nowrap; overflow: hidden; }
  .what { flex: 1; min-width: 0; } .what h2 { font-size: 20px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; } .what p { color: var(--dim); font-size: 14.5px; line-height: 1.4; margin-top: 4px; max-width: 460px; height: 2.8em; overflow: hidden; } .big { flex: none; }
  .ways { position: fixed; inset: auto; margin: 0; border: 0; padding: 16px 16px 12px 20px; width: 380px; border-radius: 20px; background: var(--raised); color: var(--text); box-shadow: 0 18px 50px #0009; } .ways h2 { font-size: 17px; margin-bottom: 6px; } .ways :global(label) { background: var(--hover); padding: 0 10px; } .ways :global(.choose:hover) { background: var(--hover); }
  .set { display: grid; grid-template-columns: minmax(0, 1fr) auto 84px; align-items: center; gap: 8px; height: 46px; } .set span { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-weight: 500; } .set div { height: 36px; } .set :global(.choose) { max-width: 160px; overflow: hidden; }
  @container (max-width: 1040px) { .act:not(.go) { padding: 0 12px; } .act:not(.go) span, .act small { display: none; } } @container (max-width: 700px) { .act.go span { display: none; } .what p { display: none; } .seen { height: 100px; } .studio { height: 116px; } }
</style>
