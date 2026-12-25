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
  import Switch from "../ui/Switch.svelte";
  import { L, already, start, tell, mic } from "./live.svelte.js";
  import { checks } from "./checks.js";
  import { connected, parts } from "./scene.js";
  import Description from "./Description.svelte";
  import Monitor from "./Monitor.svelte";
  import Plan from "./Plan.svelte";
  import Sound from "./Sound.svelte";

  let { on, kind, begin } = $props();
  let v = $derived(L.v), rec = $derived(kind === "record");
  let H = $state.raw(null), naming = $state(false), choosing = $state(false), opening = $state(false), going = $state(false), describing = $state(false);
  $effect(() => { shell.changes; if (on) api("/api/projects").then(got => (H = got), () => {}); });
  let series = $derived(seriesOf(H));
  let mine = $derived(series.get(v.series.slug));
  let hours = $derived(v.series.aired_s / 3600);
  let what = $derived(`${cap(count(v.series.episodes - (v.fresh ? 1 : 0), "episode"))}${hours >= 1 ? `, ${count(Math.round(hours), "hour").toLowerCase()} ${rec ? "recorded" : "live"}` : ""}`);
  let all = $derived(checks(v)), ok = $derived(all.filter(c => c.state === "ok").length), bad = $derived(all.filter(c => c.state === "fail"));
  let can = $derived(!all.some(c => c.state === "fail" && c.stops));
  const WORDS = { live: ["Go live", "live", "Starting soon shows first"], record: ["Record", "rec", ""], rehearse: ["Rehearse", "live", "Only you see it"] };
  let words = $derived(already(v) ? ["Go on", "live", "It is live on YouTube already"] : WORDS[kind]);
  let under = $derived(!can ? `First: ${bad.find(c => c.stops).label.toLowerCase().replace("obs", "OBS").replace("youtube", "YouTube")}`
    : rec ? (v.record.countdown_s ? `Counts down from ${v.record.countdown_s}, then rolls` : "Starts at once")
    : kind === "live" && !already(v) && !v.starting_screen ? "Your main scene shows first" : words[2]);
  $effect(() => { if (going) { const t = setTimeout(() => (going = false), 6000); return () => clearTimeout(t); } });

  async function openObs() {
    opening = true;
    try { await api("/api/start/obs", {}); } catch (e) { fail(e); }
    setTimeout(() => (opening = false), 15000);
  }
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
  <div class="tops">
    <section class="series" style={tint(mine?.colour)}>
      <span class="ring"><Ring size={360} /></span>
      <div><small>{kind === "rehearse" ? "Nobody else sees it" : "This goes in"}</small><h1>{kind === "rehearse" ? "A try of your stream" : v.series.name}</h1><p>{kind === "rehearse" ? "The chat, the overlays and the recording work as they do live" : what}</p></div>
      <div class="no">{#if kind !== "rehearse"}<b>#{mine?.next && v.fresh ? mine.next : v.episode}</b>{/if}
        {#if v.fresh && kind !== "rehearse"}<button onclick={() => (choosing = true)}><Icon name="down" size={16} />Change series</button>{/if}</div>
    </section>
    <button class="start {kind}" disabled={!can || going} onclick={() => { going = true; begin(); }}>
      <span class="ring"><Ring size={300} /></span><Icon name={words[1]} size={26} /><strong>{going ? "Starting" : words[0]}</strong><small>{under}</small>
    </button>
  </div>

  <div class="cols">
    <section class="left">
      <div class="name">
        {#if naming}<Rename value={v.title} done={t => { naming = false; if (t && t !== v.title) tell("title", { title: t }); }} />
        {:else}<h2 class:none={!v.title}>{v.title || "No name yet"}</h2><button class="tool" title="Name it" aria-label="Name it" onclick={() => (naming = true)}><Icon name="note" size={18} /></button>{/if}
      </div>
      <p class="link">{rec ? "Only recorded, nothing is streamed" : kind === "rehearse" ? "Nothing goes to YouTube" : `youtu.be/${v.video_id}, ${v.youtube?.privacy ?? "asking YouTube"}`}</p>
      {#if connected(v)}
        <div class="pic"><Monitor plain {on} /></div>
        <div class="chips scenes" role="radiogroup" aria-label="Scene">{#each v.obs.scenes as s}<button role="radio" aria-checked={s === v.state.scene} onclick={() => tell("scene", { name: s })}>{s}</button>{/each}</div>
        <div class="parts">{#each parts(v, tell) as p (p.name)}<Switch label={p.name} on={p.on} set={p.flip} />{/each}</div>
      {:else}
        <div class="closed"><Icon name="cam" size={36} /><h2>OBS is closed</h2><p>Aftercast {rec ? "records" : "streams"} through OBS. Open it and this screen fills in by itself.</p>
          <div><button class="btn big next" disabled={opening} onclick={openObs}><Icon name="play" size={18} />{opening ? "Opening" : "Open OBS"}</button><button class="btn big" onclick={() => go("settings/obs")}><Icon name="gear" size={18} />OBS settings</button></div></div>
      {/if}
      <div class="ways"><button class="btn" onclick={() => go("overlays")}><Icon name="layers" size={17} />Edit this scene</button>{#if kind === "live"}<button class="btn" onclick={() => go("rehearse")}><Icon name="redo" size={17} />Rehearse instead</button>{/if}</div>
    </section>

    <section class="mid">
      <div class="panel list">
        <div class="head"><h2>Checks</h2><span class={ok === all.length ? "done" : "next"}>{ok === all.length ? `All ${ok} ready` : `${ok} of ${all.length} ready`}</span></div>
        {#each all as c (c.label)}
          {#if c.state === "fail"}
            <div class="bad"><Icon name="close" size={16} /><div><b>{c.label}</b>{#if c.detail}<p>{c.detail}</p>{/if}{#if c.fix}<button class="btn next" disabled={c.fix.do === "obs" && opening} onclick={() => fix(c)}>{c.fix.say}</button>{/if}</div></div>
          {:else if c.state === "wait"}<div class="wait"><i></i><div><span>{c.label}</span>{#if c.detail}<p>{c.detail}</p>{/if}</div></div>
          {:else}<div class="good"><Icon name="check" size={16} /><span>{c.label}</span><small title={c.detail}>{c.detail}</small></div>{/if}
        {/each}
      </div>
      {#if rec}<Plan />{/if}
    </section>

    <section class="right">
      <Sound />
      {#if kind === "live" && v.youtube}
        <div class="facts"><h2>YouTube</h2>
          <p><span>Who can watch</span><b>{PRIVACY[v.youtube.privacy] ?? "Not known"}</b></p>
          {#if v.youtube.resolution}<p><span>Picture</span><b>{v.youtube.resolution}{v.youtube.frame_rate ? `, ${parseInt(v.youtube.frame_rate)} frames` : ""}</b></p>{/if}
          <p><span>Delay</span><b>{DELAY[v.youtube.latency] ?? "Not known"}</b></p>
          <p><span>Viewers can rewind</span><b>{v.youtube.dvr ? "Yes" : "No"}</b></p>
          <p title="YouTube lets a program ask so much a day. A stream takes a few hundred."><span>Left to use today</span><b>{v.quota.toLocaleString("en-IN")}</b></p></div>
      {/if}
      {#if rec}
        <div class="facts"><h2>The file</h2>
          {#if v.rec}<p><span>Room on the disk</span><b>{Math.round(v.rec.disk_mb / 1024)} GB</b></p>{/if}
          <p><span>If the mic goes quiet</span><b>{v.record.silent_mic_s ? `Warns after ${v.record.silent_mic_s} s` : "Says nothing"}</b></p>
          <p><span>Key presses</span><b>{v.keys === "off" ? "Not kept" : "Kept"}</b></p></div>
      {:else}
        <div class="facts"><h2>This session</h2>
          <p><span>Description</span><b>{(v.description?.length ?? 0).toLocaleString("en-IN")} of 5,000</b></p>
          <p><span></span><button onclick={() => (describing = true)}>Write the description</button></p></div>
      {/if}
      {#if v.obs.devices.length}
        <div class="facts"><h2>Devices</h2>{#each v.obs.devices as d}<p><span>{d.video ? "Camera" : "Microphone"}</span><b title={d.name}>{d.name.replace(/^Microphone \((.*)\)$/, "$1")}</b></p>{/each}</div>
      {/if}
    </section>
  </div>
</div>

{#if describing}<Description close={() => (describing = false)} />{/if}
{#if choosing}
  <Dialog label="Which series is this for?" width={980} close={() => (choosing = false)}>
    <div class="which"><h2>Which series is this for?</h2><p>It decides the episode number, title, description and overlays.</p>
      {#each [...series.values()].filter(s => s.slug !== "rehearse") as s}
        <button class="one" class:now={s.slug === v.series.slug} style={tint(s.colour)} onclick={() => change(s.slug)}><span class="ring"><Ring size={250} /></span><span><strong>{s.name}</strong><small>{cap(count(H.projects.filter(p => p.series === s.slug).length, "episode"))}</small></span><b>#{s.next}</b></button>
      {/each}
      <div class="foot"><button class="btn raised" onclick={() => { choosing = false; shell.over = { kind: "series" }; }}><Icon name="plus" size={17} />New series</button></div></div>
  </Dialog>
{/if}

<style>
  .page { max-width: 1640px; margin: 0 auto; padding: 14px 24px 20px; min-height: 100%; display: flex; flex-direction: column; gap: 16px; }
  .tops { display: grid; grid-template-columns: 1.75fr 1fr; gap: 16px; }
  .series, .start { position: relative; overflow: hidden; border-radius: 30px; height: 164px; padding: 22px 30px; }
  .series { background: var(--c); color: var(--on); display: flex; justify-content: space-between; }
  .series > div { position: relative; min-width: 0; } .series small { font-weight: 600; font-size: 15px; } .series p { margin-top: 16px; font-weight: 500; }
  h1 { font-size: clamp(36px, 4.2vw, 60px); font-weight: 800; letter-spacing: -.02em; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; padding-bottom: 4px; }
  .no { text-align: right; flex: none; } .no b { display: block; font: 800 74px/64px var(--head); letter-spacing: -.03em; }
  .no button { margin-top: 14px; height: 40px; padding: 0 16px 0 12px; border-radius: 14px; background: var(--on); color: var(--c); font-weight: 600; display: inline-flex; align-items: center; gap: 9px; } .no button:hover { filter: brightness(1.5); }
  .ring { position: absolute; left: 63%; top: -76px; color: var(--ring); } .start .ring { color: var(--ring); left: auto; right: -50px; top: -70px; }
  .start { --ring: var(--red-ring); background: var(--red); color: var(--on-red); text-align: left; display: flex; flex-direction: column; align-items: flex-start; transition: filter .12s; } .start:not(:disabled):hover { filter: brightness(1.06); }
  .start.record { --ring: var(--marigold-ring); background: var(--marigold); color: var(--on-marigold); } .start.rehearse { --ring: var(--sky-ring); background: var(--sky); color: var(--on-sky); }
  .start:disabled { opacity: .55; }
  .start strong { font: 800 58px/62px var(--head); letter-spacing: -.02em; position: relative; margin-top: 2px; } .start small { font-size: 15px; font-weight: 600; position: relative; margin-top: auto; }
  .start > :global(svg) { position: relative; }
  .cols { display: grid; grid-template-columns: minmax(0, 1.5fr) minmax(0, 1fr) minmax(0, 1.02fr); gap: 24px; flex: 1; }
  .left { min-width: 0; }
  .name { display: flex; align-items: center; justify-content: space-between; gap: 10px; min-height: 38px; } .name h2 { font-size: 27px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; } .none { color: var(--dim); }
  .link { color: var(--dim); margin: 0 0 12px; user-select: text; }
  .pic { max-width: calc((100vh - 505px) * 16 / 9); min-width: 340px; } 
  .scenes { margin: 12px -6px 8px; } .scenes button { height: 34px; padding: 0 14px; }
  .parts { display: grid; grid-template-columns: repeat(3, 1fr); gap: 2px 28px; }
  .closed { border-radius: 20px; background: var(--raised); padding: 34px 32px; } .closed :global(svg:first-child) { color: var(--marigold-text); } .closed h2 { font-size: 38px; margin: 18px 0 8px; } .closed p { color: var(--dim); font-size: 16px; max-width: 440px; }
  .closed div { display: flex; gap: 8px; margin-top: 28px; } .closed .btn :global(svg:first-child) { color: inherit; }
  .ways { display: flex; gap: 4px; margin: 10px -12px 0; }
  .mid { display: flex; flex-direction: column; gap: 14px; } .list { padding: 18px 12px 14px; flex: 1; }
  .head { display: flex; justify-content: space-between; align-items: center; padding: 0 10px 12px; } .head h2, .facts h2 { font-size: 20px; } .head span { font-weight: 600; font-size: 14px; }
  .bad { background: var(--raised); border-radius: 18px; padding: 14px 14px; display: flex; gap: 14px; margin-bottom: 6px; } .bad > :global(svg) { color: var(--marigold-text); margin-top: 2px; } .bad p, .wait p { font-size: 13.5px; color: var(--dim); margin-top: 2px; } .bad .btn { height: 36px; border-radius: 12px; padding: 0 14px; margin-top: 10px; }
  .wait, .good { display: flex; align-items: center; gap: 14px; min-height: 40px; padding: 4px 14px; } .wait { align-items: baseline; color: var(--dim); } .wait i { width: 8px; height: 8px; margin: 0 4px; border-radius: 50%; background: var(--faint); flex: none; }
  .good :global(svg) { color: var(--moss-text); flex: none; } .good span { flex: 1; white-space: nowrap; font-weight: 500; } .good small { color: var(--dim); font-size: 13.5px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .right { display: flex; flex-direction: column; gap: 24px; padding: 6px 4px 0; }
  .facts h2 { margin-bottom: 6px; } .facts p { display: flex; justify-content: space-between; gap: 16px; min-height: 29px; align-items: center; } .facts span { color: var(--dim); white-space: nowrap; } .facts b, .facts button { font-weight: 600; text-align: right; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; } .facts button:hover { color: var(--marigold-text); }
  .which { padding: 28px 24px 22px; } .which h2 { font-size: 32px; padding: 0 8px; } .which > p { color: var(--dim); padding: 4px 8px 18px; font-size: 16px; }
  .one { position: relative; overflow: hidden; width: 100%; height: 118px; border-radius: 26px; background: var(--c); color: var(--on); display: flex; align-items: center; justify-content: space-between; padding: 0 30px 0 26px; margin-bottom: 10px; text-align: left; } .one.now { box-shadow: inset 0 0 0 3px var(--text); } .one:hover { filter: brightness(1.05); }
  .one > :not(.ring) { position: relative; } .one strong { display: block; font: 800 36px/42px var(--head); } .one small { font-size: 15px; font-weight: 500; } .one b { font: 800 50px var(--head); } .one .ring { top: -66px; left: 60%; }
  .foot { padding-top: 10px; }
</style>
