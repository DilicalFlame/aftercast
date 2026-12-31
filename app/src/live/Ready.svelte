<script>
  // Before going live, recording or rehearsing: the series it is for, what is not ready yet,
  // and the one button that starts it.
  import { api } from "../lib/api.js";
  import { seriesOf, tint } from "../lib/projects.js";
  import { cap, count } from "../lib/time.js";
  import { shell, go, fail } from "../shell/shell.svelte.js";
  import Dialog from "../ui/Dialog.svelte";
  import Icon from "../ui/Icon.svelte";
  import Rename from "../ui/Rename.svelte";
  import Ring from "../ui/Ring.svelte";
  import { obs, openObs } from "./obs.svelte.js";
  import { L, already, start, tell, mic } from "./live.svelte.js";
  import { checks } from "./checks.js";
  import { connected } from "./scene.js";
  import Checks from "./Checks.svelte";
  import Description from "./Description.svelte";
  import Monitor from "./Monitor.svelte";
  import OnScreen from "./OnScreen.svelte";
  import Plan from "./Plan.svelte";
  import Scenes from "./Scenes.svelte";
  import Sound from "./Sound.svelte";

  let { on, kind, begin } = $props();
  let v = $derived(L.v), rec = $derived(kind === "record");
  let H = $state.raw(null), naming = $state(false), choosing = $state(false), opening = $derived(obs.opening), going = $state(false), describing = $state(false), listing = $state(false), picked = $state("On screen");
  let tabs = $derived([...(connected(v) ? ["On screen"] : []), ...(kind === "record" ? ["Plan"] : []), "Details"]), tab = $derived(tabs.includes(picked) ? picked : tabs[0]);
  $effect(() => { shell.changes; if (on) api("/api/projects").then(got => (H = got), () => {}); });
  let series = $derived(seriesOf(H));
  let mine = $derived(series.get(v.series.slug));
  let hours = $derived(v.series.aired_s / 3600);
  let what = $derived(`${cap(count(v.series.episodes - (v.fresh ? 1 : 0), "episode"))}${hours >= 1 ? `, ${count(Math.round(hours), "hour").toLowerCase()} ${rec ? "recorded" : "live"}` : ""}`);
  let all = $derived(checks(v)), bad = $derived(all.filter(c => c.state === "fail"));
  let can = $derived(!all.some(c => c.state === "fail" && c.stops));
  const WORDS = { live: ["Go live", "live", "Starting soon shows first"], record: ["Record", "rec", ""], rehearse: ["Start rehearsing", "live", "Only you see it"] };
  let words = $derived(already(v) ? ["Go on", "live", "It is live on YouTube already"] : WORDS[kind]);
  // Said once: what needs OBS is not listed while the page says that OBS is closed.
  let todo = $derived(connected(v) ? bad : bad.filter(c => !["obs", "mic", "rec"].includes(c.fix?.do)));
  let under = $derived(!can ? ""
    : rec ? (v.record.countdown_s ? `Counts down from ${v.record.countdown_s}, then rolls` : "Starts at once")
    : kind === "live" && !already(v) && !v.starting_screen ? "Your main scene shows first" : words[2]);
  $effect(() => { if (going) { const t = setTimeout(() => (going = false), 6000); return () => clearTimeout(t); } });

  function fix(c) {
    if (c.fix.do === "obs") openObs();
    else if (c.fix.do === "mic") tell("mute", { input: mic(v).name, on: false });
    else if (c.fix.do === "rec") tell("record", { action: "start" });
    else if (c.fix.do) go(c.fix.do);
    else if (c.fix.url) window.open(c.fix.url);
  }
  function change(slug) { choosing = false; if (slug !== v.series.slug) start(kind, { series: slug, link: kind === "live" ? v.video_id : "" }); }
  function keys(e) {
    if (!choosing || !(+e.key >= 1)) return;
    const s = [...series.values()].filter(s => s.slug !== "rehearse")[e.key - 1];
    if (s) { e.preventDefault(); change(s.slug); }
  }
  const PRIVACY = { public: "Everyone", unlisted: "Who has the link", private: "Only you" }, DELAY = { normal: "Normal", low: "Low", ultraLow: "Very low" };
</script>

<svelte:window onkeydown={keys} />
<div class="page">
  <!-- The picture, as big as the window lets it be, and its scenes. -->
  <div class="stage">
    {#if connected(v)}<Monitor plain {on} />
    {:else}
      <div class="closed"><Icon name="cam" size={44} /><h2>OBS is closed</h2><p>Aftercast {rec ? "records" : "streams"} through OBS. Open it and this screen fills in by itself.</p>
        <div><button class="btn big next" disabled={opening} onclick={openObs}><Icon name="play" size={18} />{opening ? "Opening" : "Open OBS"}</button><button class="btn big raised" onclick={() => go("settings/obs")}><Icon name="gear" size={18} />OBS settings</button></div></div>
    {/if}
    {#if connected(v)}<Scenes pictures {on} />{/if}
  </div>

  <aside>
    <header class={kind} style={kind === "rehearse" ? null : tint(mine?.colour)}>
      <span class="ring"><Ring size={300} /></span>
      {#if kind === "rehearse"}<h1>Rehearsal</h1>
      {:else}
        <div class="of"><h1 title={v.series.name}>{v.series.name}</h1><b>#{mine?.next && v.fresh ? mine.next : v.episode}</b></div>
        <p class="what"><span>{what}</span>{#if v.fresh}<button class="soft" onclick={() => (choosing = true)}>Change<Icon name="down" size={14} /></button>{/if}</p>
        <div class="name">{#if naming}<Rename value={v.title} done={t => { naming = false; if (t && t !== v.title) tell("title", { title: t }); }} />
          {:else}<button title="{v.title || 'No name yet'}. Press to name it" onclick={() => (naming = true)}><span>{v.title || "Give it a name"}</span><Icon name="note" size={16} /></button>{/if}</div>
      {/if}
      <button class="go" disabled={!can || going} onclick={() => { going = true; begin(); }}><Icon name={words[1]} size={24} width={2} />{going ? "Starting" : words[0]}</button>
      <div class="foot"><button class="soft" title="See every check" onclick={() => (listing = true)}><Icon name={bad.length ? "warn" : "check"} size={15} />{bad.length ? `${bad.length} to put right` : "All ready"}</button>
        {#if kind === "live"}<button class="soft" onclick={() => go("rehearse")}><Icon name="redo" size={14} />Rehearse</button>{/if}<small title={kind === "rehearse" ? "The chat, the overlays and the recording work as they do live" : under}>{under}</small></div>
    </header>

    <div class="rest">
      {#if todo.length}<Checks all={todo} {fix} {opening} />{/if}
      {#if connected(v)}<Sound />{/if}
      {#if tabs.length > 1}<div class="tabs" role="tablist">{#each tabs as t}<button role="tab" aria-selected={t === tab} onclick={() => (picked = t)}>{t}</button>{/each}</div>{/if}
      {#if tab === "On screen"}<OnScreen />
      {:else if tab === "Plan"}<div class="plan"><Plan /></div>
      {:else}
        <div class="facts">
          {#if !rec}<p><span>Description</span><button class="btn raised" onclick={() => (describing = true)}><Icon name="note" size={15} />{(v.description?.length ?? 0).toLocaleString("en-IN")} of 5,000</button></p>{/if}
          {#if kind === "live"}<p><span>Link</span><b class="link">youtu.be/{v.video_id}</b></p>{/if}
          {#if kind === "live" && v.youtube}
            <p><span>Who can watch</span><b>{PRIVACY[v.youtube.privacy] ?? "Not known"}</b></p>
            {#if v.youtube.resolution}<p><span>Picture</span><b>{v.youtube.resolution}{v.youtube.frame_rate ? `, ${parseInt(v.youtube.frame_rate)} frames` : ""}</b></p>{/if}
            <p><span>Delay</span><b>{DELAY[v.youtube.latency] ?? "Not known"}</b></p>
            <p><span>Viewers can rewind</span><b>{v.youtube.dvr ? "Yes" : "No"}</b></p>
            <p title="YouTube lets a program ask so much a day. A stream takes a few hundred."><span>Left to use today</span><b>{v.quota.toLocaleString("en-IN")}</b></p>
          {/if}
          {#if rec}
            {#if v.rec}<p><span>Room on the disk</span><b>{Math.round(v.rec.disk_mb / 1024)} GB</b></p>{/if}
            <p><span>If the mic goes quiet</span><b>{v.record.silent_mic_s ? `Warns after ${v.record.silent_mic_s} s` : "Says nothing"}</b></p>
            <p><span>Key presses</span><b>{v.keys === "off" ? "Not kept" : "Kept"}</b></p>
          {/if}
          {#each v.obs.devices as d}<p><span>{d.video ? "Camera" : "Microphone"}</span><b>{d.name.replace(/^Microphone \((.*)\)$/, "$1")}</b></p>{/each}
        </div>
      {/if}
    </div>
  </aside>
</div>

{#if listing}<Dialog label="Checks" width={560} close={() => (listing = false)}><div class="listing"><h2>{bad.length ? "Not all is ready" : "All ready"}</h2><Checks {all} {fix} {opening} whole /></div></Dialog>{/if}
{#if describing}<Description close={() => (describing = false)} />{/if}
{#if choosing}
  <Dialog label="Which series is this for?" width={980} close={() => (choosing = false)}>
    <div class="which"><h2>Which series is this for?</h2><p>It decides the episode number, title, description and overlays.</p>
      {#each [...series.values()].filter(s => s.slug !== "rehearse") as s}
        <button class="one" class:now={s.slug === v.series.slug} style={tint(s.colour)} onclick={() => change(s.slug)}><span class="ring"><Ring size={250} /></span><span><strong>{s.name}</strong><small>{cap(count(H.projects.filter(p => p.series === s.slug).length, "episode"))}</small></span><b>#{s.next}</b></button>
      {/each}
      <div class="add"><button class="btn raised" onclick={() => { choosing = false; shell.over = { kind: "series" }; }}><Icon name="plus" size={17} />New series</button></div></div>
  </Dialog>
{/if}

<style>
  /* The picture takes what the height allows, the panel all that is left beside it. */
  .page { height: 100%; min-height: 500px; padding: 16px; display: grid; grid-template-columns: minmax(0, calc((100vh - 186px) * 16 / 9)) minmax(348px, 1fr); gap: 16px; }
  .stage { min-width: 0; display: flex; flex-direction: column; gap: 12px; }
  .closed { flex: 1; border-radius: 24px; background: var(--panel); display: flex; flex-direction: column; align-items: center; justify-content: center; text-align: center; padding: 24px; } .closed > :global(svg) { color: var(--marigold-text); } .closed h2 { font-size: 40px; margin: 14px 0 8px; } .closed p { color: var(--dim); font-size: 16px; max-width: 420px; } .closed div { display: flex; gap: 8px; margin-top: 26px; }
  aside { min-width: 0; min-height: 0; display: flex; flex-direction: column; gap: 14px; }
  header { position: relative; overflow: hidden; flex: none; border-radius: 26px; padding: 18px 18px 14px 20px; background: var(--c); color: var(--on); } header.rehearse { --c: var(--sky); --on: var(--on-sky); --ring: var(--sky-ring); }
  header > :not(.ring) { position: relative; } .ring { position: absolute; right: -96px; top: -92px; color: var(--ring); }
  .of { display: flex; justify-content: space-between; align-items: flex-start; gap: 12px; } h1 { font-size: 32px; line-height: 34px; font-weight: 800; letter-spacing: -.02em; overflow: hidden; display: -webkit-box; -webkit-box-orient: vertical; -webkit-line-clamp: 2; line-clamp: 2; padding-bottom: 2px; } .rehearse h1 { font-size: 42px; line-height: 44px; } .of b { font: 800 32px/34px var(--head); }
  header p { font-weight: 500; margin-top: 6px; } .what { display: flex; align-items: center; justify-content: space-between; gap: 10px; }
  .soft { height: 30px; padding: 0 11px; border-radius: 10px; background: color-mix(in srgb, var(--on) 14%, transparent); font-weight: 600; font-size: 14px; display: inline-flex; align-items: center; gap: 6px; flex: none; white-space: nowrap; } .soft:hover { background: color-mix(in srgb, var(--on) 26%, transparent); }
  .name { margin-top: 10px; font-weight: 600; font-size: 16px; } .name > button { width: 100%; height: 38px; padding: 0 12px; border-radius: 12px; background: color-mix(in srgb, var(--on) 14%, transparent); display: flex; align-items: center; justify-content: space-between; gap: 10px; text-align: left; } .name > button:hover { background: color-mix(in srgb, var(--on) 26%, transparent); } .name span { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .go { width: 100%; height: 62px; margin: 12px 0 10px; border-radius: 20px; background: var(--on); color: var(--c); font: 800 25px var(--head); display: flex; align-items: center; justify-content: center; gap: 13px; transition: filter .12s; } .go:not(:disabled):hover { filter: brightness(1.5); } .live .go { color: #ff7c62; } .record .go { color: #ffbf3f; } .go:disabled { opacity: .6; }
  .foot { display: flex; align-items: center; gap: 6px; min-height: 30px; } .foot small { flex: 1; min-width: 0; text-align: right; font-size: 13px; line-height: 15px; font-weight: 600; }
  .rest { flex: 1; min-height: 0; overflow: hidden auto; scrollbar-gutter: stable; margin-right: -12px; padding-bottom: 4px; display: flex; flex-direction: column; gap: 14px; }
  .tabs { flex: none; display: flex; padding: 4px; border-radius: 15px; background: var(--panel); } .tabs button { flex: 1; height: 34px; border-radius: 11px; font-weight: 600; color: var(--dim); } .tabs button:hover { color: var(--text); } .tabs [aria-selected="true"] { background: var(--raised); color: var(--text); }
  .plan { display: flex; } .plan > :global(*) { min-width: 0; }
  .facts p { display: flex; justify-content: space-between; align-items: center; gap: 16px; min-height: 40px; border-bottom: 1px solid var(--line); padding: 5px 2px; } .facts p:last-child { border: 0; } .facts span { color: var(--dim); white-space: nowrap; } .facts b { font-weight: 600; text-align: right; overflow-wrap: anywhere; } .facts .btn { height: 32px; padding: 0 12px; border-radius: 10px; font-size: 14px; } .link { user-select: text; }
  .listing { padding: 26px 20px 20px; display: flex; flex-direction: column; gap: 4px; } .listing h2 { font-size: 28px; padding: 0 8px 10px; }
  .which { padding: 28px 24px 22px; } .which h2 { font-size: 32px; padding: 0 8px; } .which > p { color: var(--dim); padding: 4px 8px 18px; font-size: 16px; }
  .one { position: relative; overflow: hidden; width: 100%; height: 118px; border-radius: 26px; background: var(--c); color: var(--on); display: flex; align-items: center; justify-content: space-between; padding: 0 30px 0 26px; margin-bottom: 10px; text-align: left; } .one.now { box-shadow: inset 0 0 0 3px var(--text); } .one:hover { filter: brightness(1.05); }
  .one > :not(.ring) { position: relative; } .one strong { display: block; font: 800 36px/42px var(--head); } .one small { font-size: 15px; font-weight: 500; } .one b { font: 800 50px var(--head); } .one .ring { top: -66px; left: 60%; }
  .add { padding-top: 10px; }
</style>
