<script>
  // In place of the questions and chapters while something else matters more: starting soon, a
  // break, a hidden screen, the ending, a weak connection.
  import { clock } from "../lib/time.js";
  import Icon from "../ui/Icon.svelte";
  import Ring from "../ui/Ring.svelte";
  import { L, by, mic, recording, since, tell } from "./live.svelte.js";
  import Monitor from "./Monitor.svelte";
  let { stage, away } = $props();
  let v = $derived(L.v), m = $derived(mic(v));
  const minutes = [2, 5, 10];
  const back = n => tell("say", { text: `Back in about ${n} minutes` }).then(() => (asking = false));
  let asking = $state(false);
  const wait = ms => new Promise(r => setTimeout(r, ms));
  async function again() { away(); await tell("stream", { on: false }); await wait(4000); tell("stream", { on: true }); }
</script>

{#if stage === "soon"}
  <div class="card soon"><section><span class="ring"><Ring size={440} /></span><b class="say">Starting soon has shown for</b><strong class="big">{clock(since(v.starting_since))}</strong>
      <div><button class="btn big ink" onclick={() => tell("scene", { name: v.scenes.main })}><Icon name="play" size={18} />Begin now</button></div></section>
    <dl><div><dt>Watching already</dt><dd>{v.viewers ?? "Not told"}</dd></div><div><dt>OBS is recording</dt><dd class={recording(v) ? "done" : "next"}>{recording(v) ? "Yes" : "No"}</dd></div>{#if m}<div><dt>Your mic</dt><dd>{m.muted ? "Off" : "On, they hear you"}</dd></div>{/if}</dl></div>
{:else if stage === "break"}
  <div class="card brb"><div class="pic"><Monitor plain scene={v.state.scene} /></div>
    <footer><div><strong>{clock(since(v.state.brb_starts.at(-1)))}</strong><p>on a break</p>{#if m}<p class={m.muted ? "done" : "next"}>{m.muted ? "Your mic is off" : "Your mic is on, they hear you"}</p>{/if}</div>
      <span>{#if asking}{#each minutes as n}<button class="btn big raised" onclick={() => back(n)}>{n} min</button>{/each}{:else}<button class="btn big raised" title="Tells the chat when you are back" onclick={() => (asking = true)}><Icon name="clock" size={18} />Say when</button>{/if}<button class="btn big next" onclick={() => tell("brb", { on: false, ...by })}><Icon name="play" size={18} />Come back</button></span></footer></div>
{:else if stage === "hidden"}
  <div class="card hid"><Icon name="lock" size={44} /><h1>Nobody can see your screen</h1><p>They see the privacy screen{m && !m.muted ? " and still hear you" : ""}. Hidden for {clock(since(v.log.findLast(e => e.type === "privacy.start")?.t))}.</p>
    <div><button class="btn big next" onclick={() => tell("privacy", { on: false, ...by })}><Icon name="eye" size={18} />Show it again</button>{#if m}<button class="btn big ghost" onclick={() => tell("mute", { input: m.name, on: !m.muted })}><Icon name={m.muted ? "mic" : "mute"} size={18} />{m.muted ? "Turn the mic on" : "Turn the mic off too"}</button>{/if}</div>
    <small>It is marked, so it stays out of your clips.</small></div>
{:else if stage === "ending"}
  <div class="card end"><span class="ring"><Ring size={620} /></span><b class="say">Off air in</b><strong class="big">{clock(Math.max(0, (Date.parse(v.ending_at) - L.now) / 1000))}</strong><p>They see your ending.</p>
    <div><button class="btn big ink" onclick={() => tell("end", { screen_s: 0 })}><Icon name="live" size={18} />End now</button><button class="btn big flat" onclick={() => tell("cancel_end")}><Icon name="undo" size={18} />Stay live</button></div>
    {#if m && !m.muted}<small>Say goodbye, the mic is still on.</small>{/if}</div>
{:else}
  <div class="card weak"><section><span class="ring"><Ring size={300} /></span><h1>YouTube gets a broken picture</h1><p>Viewers may see it stop.{recording(v) ? " Your own copy on this computer is fine." : ""}</p></section>
    <div class="body">{#if v.youtube.issues?.length}<h2>What YouTube says</h2>{#each v.youtube.issues as i}<p>{i}</p>{/each}{/if}
      <h2>What helps</h2><div class="help"><span><b>Start the sending again</b><small>They see a stop of about 10 seconds.</small></span><button class="btn next" onclick={again}>Do it</button></div>
      <div class="help"><span><b>Leave it</b><small>Shows here again if it gets better and worse.</small></span><button class="btn" onclick={away}>Close</button></div></div></div>
{/if}

<style>
  .card { position: relative; overflow: auto; scrollbar-width: none; border-radius: 28px; background: var(--panel); min-height: 0; display: flex; flex-direction: column; } .ring { position: absolute; right: -60px; top: -40px; }
  section { position: relative; overflow: hidden; border-radius: 28px; background: var(--marigold); color: var(--on-marigold); padding: 28px 30px; flex: none; } section .ring { color: var(--marigold-ring); } section > :not(.ring), .end > :not(.ring) { position: relative; }
  .say { font-size: 19px; } .big:not(.btn) { display: block; font: 800 clamp(96px, 11vw, 160px)/1 var(--head); letter-spacing: -.03em; margin: 14px 0 26px; font-variant-numeric: tabular-nums; }
  .ink { background: var(--on-marigold); color: var(--marigold); } .end .ink { background: var(--on-red); color: var(--red); } .flat, .flat:hover { color: inherit; background: none; } .flat:hover { background: #0002; }
  dl { padding: 22px 30px; margin: 0; max-width: 380px; } dl div { display: flex; justify-content: space-between; height: 38px; align-items: center; } dt { color: var(--dim); } dd { margin: 0; font-weight: 600; }
  .pic { padding: 14px 14px 0; } .brb { justify-content: space-between; } .pic :global(.mon) { max-width: calc((100vh - 390px) * 16 / 9); margin: 0 auto; }
  footer { display: flex; justify-content: space-between; align-items: center; padding: 14px 20px 20px 26px; gap: 12px; } footer strong { font: 800 54px/1.1 var(--head); font-variant-numeric: tabular-nums; } footer span { display: flex; gap: 8px; } footer p { font-weight: 500; } footer p:first-of-type { color: var(--dim); }
  .hid { background: var(--text); color: var(--page); padding: 36px 34px; } h1 { font-size: clamp(34px, 4vw, 54px); font-weight: 800; line-height: 1.05; margin: 26px 0 18px; } .hid p { font-size: 17px; font-weight: 500; } .hid div, .end div { display: flex; gap: 8px; margin: 44px 0 30px; } .hid small, .end small { margin-top: auto; font-size: 15px; font-weight: 500; } .ghost { color: inherit; } .ghost:hover { background: #8883; color: inherit; }
  .end { background: var(--red); color: var(--on-red); padding: 30px 34px; } .end .ring { color: var(--red-ring); right: -170px; top: 10px; } .end p { font-weight: 600; font-size: 17px; }
  section h1 { font-size: 36px; margin: 0 0 14px; max-width: 460px; } section p { font-size: 16px; font-weight: 500; max-width: 440px; }
  .body { padding: 20px 14px; } .body h2 { font-size: 19px; padding: 6px 16px 10px; } .body > p { padding: 0 16px 12px; color: var(--dim); user-select: text; } .help { display: flex; justify-content: space-between; align-items: center; background: var(--raised); border-radius: 18px; padding: 12px 12px 12px 18px; margin-bottom: 6px; } .help small { display: block; color: var(--dim); font-size: 13.5px; }
</style>
