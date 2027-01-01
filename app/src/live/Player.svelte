<script>
  // What goes out, and all of it so far: play it from anywhere while it goes on. It is the
  // recording OBS makes, so it needs one that can be read while it is written.
  import { onMount } from "svelte";
  import { clock } from "../lib/time.js";
  import { go, name, say } from "../shell/shell.svelte.js";
  import { read } from "../shell/places.js";
  import { can, onKey } from "../ui/actions.svelte.js";
  import Icon from "../ui/Icon.svelte";
  import Full, { fillScreen } from "../ui/Full.svelte";
  import { menu } from "../ui/Menu.svelte";
  import { L, by, over, tell } from "./live.svelte.js";
  import Monitor from "./Monitor.svelte";
  import { recorded, when } from "./times.js";
  import { replay } from "./replay.js";

  let { id, place, on } = $props();
  let v = $derived(L.v), going = $derived(v?.begun && !over(v));
  let film = $state(), page = $state(), I = $state.raw(null), looked = $state(false), opened = $state(false), t = $state(0), paused = $state(true), muted = $state(true), loud = $state(1), speed = $state(1), hover = $state(null);
  let file = $derived(v?.anchors.recordings?.at(-1) ?? { start: I ? new Date(I.started_ms).toISOString() : null });
  // The file began before the stream did: the clock shown is the stream's.
  let zero = $derived(v?.live_since && file.start ? (Date.parse(v.live_since) - Date.parse(file.start)) / 1000 : 0);
  let end = $derived(I?.duration ?? 0), behind = $derived(Math.max(0, end - t)), live = $derived(going && behind < 12);
  let chapters = $derived((v?.kind === "record" ? v.state.checkpoints.map(c => ({ title: c.title, at: recorded([file], c.pressed_at) })) : (v?.chapters ?? []).map(c => ({ title: c.title, at: c.vod_t + zero })))
    .filter(c => c.at != null && c.at < end).map(c => ({ ...c, at: Math.max(0, c.at) })).sort((a, b) => a.at - b.at));
  let marks = $derived((v?.state.marks ?? []).map(([m, w]) => ({ title: w || "Good moment", at: recorded([file], m) })).filter(m => m.at != null));
  let here = $derived(chapters.findLastIndex(c => c.at <= t + 0.5));
  let parts = $derived((chapters.length && chapters[0].at < 1 ? chapters : [{ title: "", at: 0 }, ...chapters]).map((c, i, a) => ({ ...c, end: a[i + 1]?.at ?? end })));

  async function poll() { try { I = await replay.index(); } catch { I = null; } looked = true; }
  onMount(() => {
    name(id, "Player", "play");
    let timer = setInterval(() => { if (on && !document.hidden) poll(); }, 3000);
    poll();
    return () => { clearInterval(timer); replay.close(); };
  });
  $effect(() => { if (film && I && !opened) { opened = true; const { q } = read(place); start(q.t != null ? +q.t + zero : Math.max(0, I.duration - 6)); } });
  $effect(() => { if (!on && film && !paused) film.pause(); });
  $effect(() => { if (film) { film.muted = muted; film.volume = loud; film.playbackRate = speed; } });
  const start = at => replay.open(film, at).catch(e => say("It cannot be played: " + e.message, true));
  const to = at => { t = Math.max(0, Math.min(at, end - 1)); film.currentTime = t; };
  const play = () => (film.paused ? film.play().catch(() => {}) : film.pause());
  const back = () => { speed = 1; to(end - 6); film.play().catch(() => {}); };
  const mark = () => tell("mark", { pressed_at: when(file, t), ...by }).then(() => say("Marked"));
  const full = () => fillScreen(page);
  const at = e => { const r = e.currentTarget.getBoundingClientRect(); return Math.max(0, Math.min(1, (e.clientX - r.left) / r.width)) * end; };
  let dragging = false;
  function down(e) { dragging = true; e.currentTarget.setPointerCapture(e.pointerId); t = at(e); }
  function move(e) { hover = at(e); if (dragging) t = hover; }
  function up(e) { if (dragging) { dragging = false; to(at(e)); } }
  const show = s => (s < zero ? "-" + clock(zero - s) : clock(s - zero));
  function keys(e) {
    if (!on || !film || e.target.closest("input, textarea, dialog, [popover]")) return;
    if (onKey(e, ["player"])) e.preventDefault();
  }
  const there = () => !!film;
  onMount(() => can("player", { play: [play, there], "play-toggle": [play, there], "ten-back": [() => to(t - 10), there], "ten-on": [() => to(t + 10), there], "live-mark": [mark, there], "fill-screen": [full, there], "to-live": [back, there] }));
</script>

<svelte:window onkeydown={keys} />
{#if !v}
  <div class="alone"><h1>Nothing is on</h1><p>This plays what goes out now, and lets you go back in it.</p><div><button class="btn big next" onclick={() => go("live")}><Icon name="live" size={18} />Go live</button><button class="btn big raised" onclick={() => go("sessions")}>Past sessions</button></div></div>
{:else}
  <div class="page" bind:this={page}>
    <div class="top">
      <div class="film">
        {#if I}
          <!-- svelte-ignore a11y_media_has_caption -->
          <video bind:this={film} playsinline onclick={play} ondblclick={full} onplay={() => (paused = false)} onpause={() => (paused = true)} ontimeupdate={() => { if (!dragging) t = film.currentTime; }}></video>
          {#if going && !live}<p class="say"><b>You are {clock(behind)} behind</b> {v.kind === "record" ? "It goes on recording" : "The stream goes on"}</p>{/if}
        {:else}<div class="now"><Monitor plain {on} />{#if looked && going}<p class="say"><b>This is now</b> To go back, OBS must record as Fragmented MP4: Settings, Output, Recording</p>{/if}</div>{/if}
      </div>
      {#if I}
        <aside><h2>{v.kind === "record" ? "In this recording" : "In this stream"}</h2>
          <div class="ch">{#each chapters as c, i}<button class:at={i === here} onclick={() => to(c.at)}><span>{c.title}</span><small>{show(c.at)}</small></button>{:else}<p>No chapters yet</p>{/each}</div>
          {#if marks.length}<h2>Marked moments</h2>{#each marks as m}<button class="mark" onclick={() => to(m.at - 5)}><Icon name="star" size={16} /><span>{m.title}</span><small>{show(m.at)}</small></button>{/each}{/if}</aside>
      {/if}
    </div>
    {#if I}
      <div class="bar">
        <!-- svelte-ignore a11y_no_static_element_interactions -->
        <div class="seek" role="slider" tabindex="-1" aria-label="Where in it" aria-valuenow={Math.round(t)} aria-valuemax={Math.round(end)} onpointerdown={down} onpointermove={move} onpointerup={up} onpointerleave={() => (hover = null)}>
          {#each parts as p}<i style:left="{p.at / end * 100}%" style:width="calc({(p.end - p.at) / end * 100}% - 3px)"><b style:width="{Math.max(0, Math.min(1, (t - p.at) / (p.end - p.at))) * 100}%"></b></i>{/each}
          <u style:left="{t / end * 100}%"></u>
          {#each marks as m}<span class="star" style:left="{m.at / end * 100}%"><Icon name="star" size={14} /></span>{/each}
          {#if hover != null}<em style:left="{hover / end * 100}%">{parts.findLast(p => p.at <= hover)?.title} {show(hover)}</em>{/if}
        </div>
        <div class="ctl"><div><strong>{show(t)}</strong>{#if going}<button class="back" class:live onclick={back} title="To the newest of it  L"><i></i>{live ? (v.kind === "record" ? "Now" : "Live") : v.kind === "record" ? "Back to now" : "Back to live"}</button>{/if}</div>
          <div class="mid"><button class="tool" title="10 seconds back" aria-label="10 seconds back" onclick={() => to(t - 10)}><Icon name="b10" size={24} /></button><button class="play" title="Space" aria-label={paused ? "Play" : "Pause"} onclick={play}><Icon name={paused ? "play" : "pause"} size={26} /></button><button class="tool" title="10 seconds on" aria-label="10 seconds on" onclick={() => to(t + 10)}><Icon name="f10" size={24} /></button></div>
          <div class="right">{#if going}<button class="txtb" title="Marks what you see now  M" onclick={mark}><Icon name="star" size={17} />Mark</button>{/if}
            <button class="tool" title={muted ? "Turn the sound on. Your viewers may hear it too" : "Turn the sound off"} aria-label="Sound" aria-pressed={!muted} onclick={() => (muted = !muted)}><Icon name={muted ? "mute" : "vol"} size={19} /></button>
            <input type="range" min="0" max="1" step="0.02" aria-label="How loud" value={muted ? 0 : loud} style:--p="{(muted ? 0 : loud) * 100}%" oninput={e => { loud = +e.target.value; muted = loud === 0; }}>
            <button class="txtb" title="How fast" onclick={e => menu(e, [0.5, 1, 1.25, 1.5, 2, 3].map(s => [`${s}x`, () => (speed = s), { on: s === speed }]))}>{speed}x</button>
            <Full go={full} /></div></div>
      </div>
    {/if}
  </div>
{/if}

<style>
  .alone { height: 100%; display: flex; flex-direction: column; align-items: center; justify-content: center; gap: 10px; } .alone h1 { font-size: 44px; font-weight: 800; } .alone p { color: var(--dim); font-size: 17px; margin-bottom: 18px; } .alone div { display: flex; gap: 8px; }
  .page { height: 100%; display: flex; flex-direction: column; background: var(--page); color: var(--text); } .top { flex: 1; min-height: 0; display: flex; } .film { flex: 1; min-width: 0; position: relative; background: #000; } video { width: 100%; height: 100%; object-fit: contain; display: block; } .now { height: 100%; display: grid; place-items: center; } .now :global(.mon) { width: min(100%, calc((100vh - 44px) * 16 / 9)); border-radius: 0; }
  .say { position: absolute; left: 20px; top: 20px; background: #0f0f10e6; color: #94938f; border-radius: 20px; padding: 9px 17px; font-size: 14.5px; } .say b { color: #f6f5f2; margin-right: 6px; }
  aside { width: 372px; flex: none; padding: 22px 12px; overflow: auto; scrollbar-width: none; } h2 { font-size: 21px; padding: 0 12px 12px; } h2:not(:first-child) { padding-top: 22px; } .ch button { width: 100%; text-align: left; padding: 11px 14px; border-radius: 16px; display: flex; justify-content: space-between; gap: 12px; font-weight: 600; align-items: baseline; } .ch button:hover, .mark:hover { background: var(--panel); } .ch .at, .ch .at:hover { background: var(--raised); } small { color: var(--dim); font-size: 14px; font-variant-numeric: tabular-nums; } aside p { padding: 0 12px; color: var(--dim); }
  .mark { width: 100%; display: flex; gap: 14px; align-items: center; height: 40px; padding: 0 14px; border-radius: 13px; font-weight: 500; text-align: left; } .mark span { flex: 1; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; } .mark :global(svg) { color: var(--marigold-text); }
  .bar { flex: none; padding: 16px 36px 16px; } .seek { position: relative; height: 38px; cursor: pointer; touch-action: none; } .seek i { position: absolute; top: 7px; height: 9px; border-radius: 4px; background: var(--hover); overflow: hidden; } .seek i b { display: block; height: 100%; background: var(--text); } .seek:hover i { top: 6px; height: 11px; } u { position: absolute; top: 1px; width: 21px; height: 21px; margin-left: -10px; border-radius: 50%; background: var(--text); box-shadow: 0 1px 6px #0006; } .star { position: absolute; top: 21px; margin-left: -7px; color: var(--marigold-text); pointer-events: none; }
  em { position: absolute; bottom: 42px; transform: translateX(-50%); background: var(--raised); border-radius: 12px; padding: 7px 13px; font-style: normal; font-size: 14px; font-weight: 600; white-space: nowrap; pointer-events: none; box-shadow: 0 6px 20px #0005; }
  .ctl { display: grid; grid-template-columns: 1fr auto 1fr; align-items: center; } .ctl > div { display: flex; align-items: center; gap: 8px; } strong { font: 800 36px var(--head); font-variant-numeric: tabular-nums; min-width: 96px; } .back { height: 44px; border-radius: 22px; background: var(--red); color: var(--on-red); padding: 0 20px 0 18px; font-weight: 600; display: flex; align-items: center; gap: 10px; margin-left: 14px; } .back i { width: 9px; height: 9px; border-radius: 50%; background: currentColor; } .back.live { background: var(--raised); color: var(--text); } .back.live i { background: var(--red); }
  .mid { gap: 18px !important; } .play { width: 64px; height: 64px; border-radius: 50%; background: var(--text); color: var(--page); display: grid; place-items: center; } .play:hover { filter: brightness(.92); } .right { justify-content: flex-end; } .txtb { display: flex; gap: 9px; align-items: center; height: 40px; padding: 0 12px; border-radius: 12px; font-weight: 600; color: var(--dim); } .txtb:hover, .right .tool:hover { background: var(--raised); color: var(--text); }
  input { appearance: none; width: 84px; height: 18px; background: none; margin-right: 10px; } input::-webkit-slider-runnable-track { height: 4px; border-radius: 2px; background: linear-gradient(90deg, var(--text) var(--p), var(--hover) var(--p)); } input::-webkit-slider-thumb { appearance: none; width: 14px; height: 14px; margin-top: -5px; border-radius: 50%; background: var(--text); }
  @media (max-width: 1100px) { aside { width: 280px; } }
</style>
