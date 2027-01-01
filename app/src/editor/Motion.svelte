<script>
  // Motion: the project's animations (ai/motion/<name>). The page plays here in a sandboxed
  // frame, told which moment to draw; a click on a still frame pins a note there; notes and
  // the storyboard's approval go to Claude, who builds; drafts and renders run as the job.
  import { can, hint, onKey } from "../ui/actions.svelte.js";
  import { parts } from "./does.js";
  import { onDestroy, onMount } from "svelte";
  import Chat from "./Chat.svelte";
  import Icon from "../ui/Icon.svelte";
  import Full, { fillScreen } from "../ui/Full.svelte";
  import { innerWidth } from "svelte/reactivity/window";
  import { sized } from "../ui/sized.svelte.js";
  import Edge from "../ui/Edge.svelte";
  import Choose from "../ui/Choose.svelte";
  import { menu } from "../ui/Menu.svelte";
  import { app, ui, api, fail, sendAsk, askBusy, start, stop, canAsk, clock } from "./core.svelte.js";

  let wide = $derived(innerWidth.current ?? 1440); // the sides' widths, dragged
  const right = sized("motion.side", 326, 260, () => Math.min(560, wide - 640));
  const left = sized("motion.list", 250, 180, () => Math.min(480, wide - 448 - right.now));
  let list = $state.raw([]), name = $state(localStorage.getItem("motion") || "");
  let cur = $derived(list.find(m => m.name === name) || list[0]);
  let show = $state("page"); // the page, or a render's file name
  let info = $state(null), err = $state(""); // what the page reported: size, total, events
  let t = $state(0), playing = $state(false), side = $state("notes");
  let notes = $state([]), frame = $state(), box = $state({ w: 0, h: 0 });
  let job = $derived(app.job), busy = $derived(!!job?.running);

  let wanted = null; // a render was asked for: its file shows once it is made
  const load = async () => {
    try { list = await api("api/motion"); } catch (e) { return fail(e); }
    const newest = cur && cur.name === wanted?.name && cur.renders[0];
    if (newest && newest.at >= wanted.since) { pause(); show = newest.file; }
    wanted = null;
  };
  $effect(() => { busy; app.claude?.running; load(); }); // a render or Claude's work ended: what it made shows
  // The notes as they are kept; one still being written stays when the list is read again.
  let kept = $derived(cur && JSON.stringify([cur.name, cur.notes ?? []]));
  $effect(() => { if (kept) { const [n, list] = JSON.parse(kept); localStorage.setItem("motion", n); notes = list; } });
  // A Blender scene has no page to play: its newest render shows.
  $effect(() => { if (cur && !cur.page && show === "page") show = cur.renders[0]?.file ?? "none"; });
  let src = $derived(cur?.page && `motion/${encodeURIComponent(cur.name)}/index.html?t=0&v=${cur.at}`);
  $effect(() => { src; info = null; err = ""; t = 0; pause(); });

  const draw = at => frame?.contentWindow?.postMessage({ t: at }, "*");
  function message(e) {
    if (e.source !== frame?.contentWindow) return;
    if (e.data?.ready) { info = e.data; draw(t); } else if (e.data?.error) err = e.data.error;
  }
  $effect(() => { if (info) draw(t); });

  // Playing: the voice and the mixed sound are the clock when there are any.
  let sounds = [], raf = 0, t0 = 0;
  function play() {
    if (!info) return;
    if (t >= info.total - 0.01) t = 0;
    sounds = [cur.voice && "voice.m4a", cur.sound && `out/sound.wav?v=${cur.sound}`].filter(Boolean)
      .map(s => Object.assign(new Audio(`motion/${encodeURIComponent(cur.name)}/${s}`), { currentTime: t }));
    sounds.forEach(a => a.play().catch(() => {}));
    t0 = performance.now() - t * 1000; playing = true;
    const tick = () => {
      const at = sounds[0] && !sounds[0].paused ? sounds[0].currentTime : (performance.now() - t0) / 1000;
      if (at >= info.total) { t = info.total; return pause(); }
      t = at; raf = requestAnimationFrame(tick);
    };
    raf = requestAnimationFrame(tick);
  }
  function pause() { cancelAnimationFrame(raf); sounds.forEach(a => a.pause()); sounds = []; playing = false; }
  onDestroy(pause);
  const seek = at => { if (playing) pause(); t = Math.max(0, Math.min(info?.total ?? 0, at)); };
  const byFrame = n => seek(t + n / set.fps);
  onMount(() => can("motion", { play: () => (playing ? pause() : play()), "frame-back": () => byFrame(-1), "frame-on": () => byFrame(1), "fill-screen": fillScreen,
    "second-back": () => seek(t - 1), "second-on": () => seek(t + 1), "five-back": () => seek(t - 5), "five-on": () => seek(t + 5), ...parts }));
  function keys(e) { if (ui.view === "motion" && !e.target.closest("input:not([type=range]), textarea, select") && onKey(e)) e.preventDefault(); }

  // The frame scaled to fit its place.
  let k = $derived(info ? Math.min(box.w / info.size[0], box.h / info.size[1]) || 0 : 0);
  let near = n => Math.abs(n.t - t) < 0.02;
  const saveNotes = async () => { try { list = await api("api/motion/notes", { name: cur.name, notes: $state.snapshot(notes) }); } catch (e) { fail(e); } };
  function pin(e) {
    if (!info || playing) return;
    const r = e.currentTarget.getBoundingClientRect();
    notes.push({ t: +t.toFixed(2), x: Math.round((e.clientX - r.left) / k), y: Math.round((e.clientY - r.top) / k), text: "" });
    side = "notes";
    requestAnimationFrame(() => [...document.querySelectorAll(".mnote textarea")].at(-1)?.focus());
  }
  const askName = () => ({ motion: cur.name, at: t });
  function sendNotes() {
    const said = notes.filter(n => n.text.trim());
    if (!said.length) return;
    const [w, h] = info?.size ?? [1920, 1080];
    sendAsk(`Notes on frames of this animation (seconds; pixels of the ${w}x${h} stage):\n` +
      said.map((n, i) => `${i + 1}. at ${n.t.toFixed(2)} s, (${n.x}, ${n.y}): ${n.text.trim()}`).join("\n") +
      `\nLook at each with \`aftercast motion still\`, change the page, then a sheet, then a draft.`, askName());
    notes = []; saveNotes(); side = "chat";
  }
  function approve() { sendAsk("The storyboard is approved. Build it, look at a sheet, then render a draft.", askName()); side = "chat"; }
  const run = what => (what !== "board" && (wanted = { name: cur.name, since: Math.floor(Date.now() / 1000) }), start("api/motion/run", { name: cur.name, what, ...(what === "render" ? set : {}) }));
  // How it is rendered, kept from one time to the next.
  let set = $state({ double: false, fps: 25, alpha: false, ...JSON.parse(localStorage.getItem("mrender") || "{}") });
  $effect(() => localStorage.setItem("mrender", JSON.stringify(set)));
  const at = (m, file) => `motion/${encodeURIComponent(m.name)}/out/${file}`;
  const TINTS = ["sky", "rose", "marigold", "moss"], tint = i => `--c: var(--${TINTS[i % 4]}); --on: var(--on-${TINTS[i % 4]})`;
  const say = n => { const s = n.replace(/[-_]+/g, " "); return s[0].toUpperCase() + s.slice(1); };
  let making = $derived(busy && job.kind === "motion");
  let scene = $derived(cur?.shots.findIndex(s => t >= s.from && t < s.to) ?? -1);
  const pick = m => { name = m.name; show = "page"; };
  const out = (file, how) => api("api/out", { what: `motion/${cur.name}/${file}`, open: how }).catch(fail);
  async function fresh() { try { const had = new Set(list.map(m => m.name)); list = await api("api/motion/new", {}); pick(list.find(m => !had.has(m.name))); } catch (e) { fail(e); } }
  let asking = $state(false); // Claude beside the empty page
  const ask = () => { ui.draft = "Make an animation: "; side = "chat"; };
  const add = e => menu(e, [...(canAsk() ? [["Describe one to Claude", ask]] : []), ["Start from an example", fresh]], { under: e.currentTarget });
</script>

<svelte:window onmessage={message} onkeydown={keys} />
<section style:--left="{left.now}px" style:--right="{right.now}px">
  <Edge size={left} label="The list's width" style="left: {left.now + 11}px; top: 62px; bottom: 12px" />
  {#if cur || asking}<Edge size={right} way={-1} label="The right side's width" style="right: {right.now + 11}px; top: 62px; bottom: 12px" />{/if}
  <div class="list">
    <header><h1>Animations</h1><button class="tool" aria-label="A new one" title="A new one" aria-haspopup="menu" onclick={add}><Icon name="plus" size={18} /></button></header>
    <div class="rows">
      {#each list as m, i (m.name)}
        <button class="one" aria-current={m === cur} onclick={() => pick(m)}>
          {#if m.pictures}<img src="{at(m, 'shots/' + Math.ceil(m.pictures / 2) + '.jpg')}?v={m.board}" alt="">{:else}<span class="art" style={tint(i)}>{say(m.name)}</span>{/if}
          <span class="name"><b>{say(m.name)}</b><small>{m.shots.length ? clock(m.shots.at(-1).to, 0) : ""}</small></span></button>
      {:else}<p class="dim none">None yet.</p>{/each}
    </div>
  </div>

  {#if cur}
  <div class="mid">
    <div class="view" bind:clientWidth={box.w} bind:clientHeight={box.h}>
      {#if show === "none"}<div class="say">A Blender scene. Take a quick look to see it move.</div>
      {:else if show.endsWith(".mov")}<div class="say">See-through videos play in other programs, not here.<button class="btn" onclick={() => out(show, "folder")}>Show the file</button></div>
      {:else if show !== "page"}
        <!-- svelte-ignore a11y_media_has_caption -->
        <video controls src="{at(cur, encodeURIComponent(show))}?v={cur.renders.find(r => r.file === show)?.at}"></video>
      {/if}
      <div class="frame" hidden={show !== "page"} style:width="{(info?.size[0] ?? 0) * k}px" style:height="{(info?.size[1] ?? 0) * k}px">
        <iframe bind:this={frame} {src} title="The animation" sandbox="allow-scripts" style:transform="scale({k})" style:width="{info?.size[0] ?? 1920}px" style:height="{info?.size[1] ?? 1080}px"></iframe>
        <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
        <div class="pins" class:live={!playing} title={playing ? null : "Click to pin a note here"} onclick={pin}>{#each notes as n, i}{#if near(n)}<i style:left="{n.x * k}px" style:top="{n.y * k}px">{i + 1}</i>{/if}{/each}</div>
      </div>
      {#if show === "page" && err}<div class="say"><b>It has a mistake in it</b>{err}{#if canAsk()}<button class="btn" disabled={askBusy()} onclick={() => { sendAsk("This animation does not play: " + err, askName()); side = "chat"; }}>Ask Claude to fix it</button>{/if}</div>{/if}
      {#if show !== "page" && cur.page}<button class="btn small back" onclick={() => (show = "page")}><Icon name="left" size={16} />Back to the animation</button>{/if}
    </div>
    {#if show === "page" && info}
      <div class="play">
        <button class="tool" title="One frame back{hint("frame-back")}" aria-label="One frame back" onclick={() => byFrame(-1)}><Icon name="stepb" /></button>
        <button class="go" aria-label={playing ? "Pause" : "Play"} title="{playing ? 'Pause' : 'Play'}{hint("play")}" onclick={() => (playing ? pause() : play())}><Icon name={playing ? "pause" : "play"} size={22} /></button>
        <button class="tool" title="One frame on{hint("frame-on")}" aria-label="One frame on" onclick={() => byFrame(1)}><Icon name="stepf" /></button>
        <b>{clock(t)}</b>
        <div class="time">
          <input type="range" min="0" max={info.total} step="0.01" value={t} aria-label="Time" style:--p="{(t / info.total) * 100}%" oninput={e => seek(+e.target.value)}>
          {#each info.events as ev}<i style:left="{(ev.t / info.total) * 100}%" title="{ev.name}, {clock(ev.t)}"></i>{/each}
          {#each notes as n, i}<em style:left="{(n.t / info.total) * 100}%" title="Note {i + 1}"></em>{/each}
        </div>
        <small>{clock(info.total, 0)}</small>
        <Full />
      </div>
    {/if}
    {#if cur.shots.length}
      <div class="story"><h2>The story, scene by scene</h2>
        {#if cur.page}<button class="tool" disabled={busy} aria-label="Draw the scenes again" title="Draw the scenes again" onclick={() => run("board")}><Icon name="redo" size={16} /></button>{/if}
        {#if canAsk()}<button class="btn small raised" disabled={askBusy()} title="Claude builds the animation from these scenes" onclick={approve}>Build it like this</button>{/if}</div>
      <div class="scenes">{#each cur.shots as s, i}<button class:on={i === scene} title={[s.line, s.what, s.moves].filter(Boolean).join("\n")} style={tint(i)} onclick={() => { show = "page"; seek(s.from + 0.01); }}>{#if i < cur.pictures}<img src="{at(cur, `shots/${i + 1}.jpg`)}?v={cur.board}" alt="">{/if}<b>{s.title || i + 1}</b></button>{/each}</div>
    {/if}
  </div>

  <aside>
    <div class="chips">{#each [["notes", "Notes"], ["chat", "Claude"]] as [s, label]}<button aria-pressed={side === s} onclick={() => (side = s)}>{label}{#if s === "notes" && notes.length}<small>{notes.length}</small>{/if}</button>{/each}</div>
    <div class="notes" hidden={side !== "notes"}>
      {#each notes as n, i}
        <div class="mnote"><button class="n" title="Go there" onclick={() => { show = "page"; seek(n.t); }}>{i + 1}</button><small>{clock(n.t)}</small><button class="tool" aria-label="Take note {i + 1} away" title="Take it away" onclick={() => { notes.splice(i, 1); saveNotes(); }}><Icon name="trash" size={16} /></button>
          <textarea class="say" rows="2" aria-label="Note {i + 1}" placeholder="What to change here" bind:value={n.text} onchange={saveNotes}></textarea></div>
      {:else}<p class="dim">Pause and click the picture to pin a note.</p>{/each}
      {#if notes.length && canAsk()}<button class="btn next" disabled={askBusy() || !notes.some(n => n.text.trim())} onclick={sendNotes}><Icon name="send" size={18} />Send the notes to Claude</button>{/if}
    </div>
    <div class="chat" hidden={side !== "chat"}><Chat about={() => cur && askName()} how={{ source: t => t, go: at => { show = "page"; seek(at); } }} /></div>
    {#if side === "notes"}<div class="render">
      {#each cur.renders.slice(0, 4) as r (r.file)}<div class="file" class:on={show === r.file}><button title="Watch it" onclick={() => { pause(); show = r.file; }}><Icon name="film" size={16} />{r.file}</button><button class="tool" aria-label="Show the file" title="Show the file" onclick={() => out(r.file, "folder")}><Icon name="folder" size={16} /></button></div>{/each}
      <h2>Render</h2>
      {#if cur.page}
        <div class="set"><span>Size</span><Choose label="Size" value={set.double} options={[[false, info ? info.size.join(" by ") : "As drawn"], [true, info ? info.size.map(x => x * 2).join(" by ") : "Twice that"]]} pick={v => (set.double = v)} /></div>
        <div class="set"><span>Frames a second</span><Choose label="Frames a second" value={set.fps} options={[24, 25, 30, 50, 60].map(f => [f, String(f)])} pick={v => (set.fps = v)} /></div>
        <div class="set"><span>Behind it</span><Choose label="Behind it" value={set.alpha} options={[[false, "As drawn"], [true, "See through"]]} pick={v => (set.alpha = v)} /></div>
      {/if}
      <div class="do">{#if making}<button class="btn raised" onclick={stop}>Stop</button><span class="dim">{job.label ?? "Working"}</span>
        {:else}<button class="btn raised" disabled={busy} title="Half size, to check how it moves" onclick={() => run("draft")}>Quick look</button><button class="btn next" disabled={busy} onclick={() => run("render")}>Render</button>{/if}</div>
    </div>{/if}
  </aside>
  {:else}
    <div class="first"><Icon name="move" size={56} /><h1>Make something move</h1><p>An opener, a title, an explainer. Built for this project and rendered here.</p>
      <div>{#if canAsk()}<button class="btn big bare" onclick={() => { ui.draft = "Make an animation: "; asking = true; }}>Describe one to Claude</button>{/if}<button class="btn big raised" onclick={fresh}>Start from an example</button></div></div>
    {#if asking}<aside><div class="chat"><Chat about={() => ({ motion: "" })} /></div></aside>{/if}
  {/if}
</section>

<style>
  section { position: absolute; inset: 0; display: flex; gap: 12px; padding: 62px 12px 12px; } h1 { font: 700 22px var(--head); flex: 1; } h2 { font: 700 18px var(--head); } small { color: var(--dim); } header { display: flex; align-items: center; padding: 0 0 8px 10px; }
  .list { width: var(--left); flex: none; border-radius: 24px; background: var(--panel); padding: 10px 8px 0; display: flex; flex-direction: column; } .rows { flex: 1; min-height: 0; overflow-y: auto; scrollbar-width: none; } .none { padding: 10px; }
  .one { display: block; width: 100%; padding: 8px; border-radius: 18px; margin-bottom: 8px; text-align: left; } .one:hover { background: color-mix(in srgb, var(--raised) 60%, transparent); } .one[aria-current="true"] { background: var(--raised); } .one img, .art { display: flex; width: 100%; aspect-ratio: 16/9; border-radius: 12px; object-fit: cover; }
  .art { align-items: flex-end; padding: 12px; font: 700 21px var(--head); color: var(--on); background: var(--c); background-image: radial-gradient(circle at 86% 70%, rgb(255 255 255 / .3) 8%, transparent 8.6% 20%, rgb(255 255 255 / .26) 20.6% 36%, transparent 36.6%); } .name { display: flex; justify-content: space-between; padding: 8px 4px 2px; } .name b { font-weight: 600; }
  .mid { flex: 1; min-width: 0; display: flex; flex-direction: column; } .view { position: relative; flex: 1; min-height: 0; display: grid; place-items: center; border-radius: 22px; background: #0c0c0d; color: #f6f5f2; overflow: hidden; } .view video { position: absolute; inset: 0; width: 100%; height: 100%; } .view .say { position: absolute; display: grid; justify-items: center; gap: 10px; max-width: 44ch; text-align: center; } .back { position: absolute; left: 12px; top: 12px; background: #f6f5f2; color: #101011; }
  :global(:root:fullscreen) .mid { position: fixed; inset: 0; z-index: 30; padding: 12px 16px 0; background: var(--page); } :global(:root:fullscreen) :is(.story, .scenes) { display: none; }
  .frame { position: relative; overflow: hidden; border-radius: 16px; } .frame[hidden] { display: none; } iframe { border: 0; transform-origin: 0 0; display: block; } .pins { position: absolute; inset: 0; } .pins.live { cursor: crosshair; } .pins i, .n { width: 30px; height: 30px; min-height: 0; border-radius: 50%; display: grid; place-items: center; font: 700 15px var(--ui); } .pins i { position: absolute; margin: -15px 0 0 -15px; background: #101011; color: #f6f5f2; box-shadow: 0 0 0 2px #f6f5f2; }
  .play { display: flex; align-items: center; gap: 8px; height: 72px; flex: none; } .go { width: 48px; height: 48px; border-radius: 50%; display: grid; place-items: center; background: var(--text); color: var(--page); } .go:hover { background: var(--dim); } .play b { font: 800 20px var(--head); font-variant-numeric: tabular-nums; min-width: 64px; }
  .time { position: relative; flex: 1; height: 30px; } .time input { appearance: none; position: absolute; inset: 0; width: 100%; margin: 0; background: none; cursor: pointer; z-index: 1; } .time input::-webkit-slider-runnable-track { height: 6px; border-radius: 3px; background: linear-gradient(90deg, var(--text) var(--p), var(--hover) var(--p)); } .time input::-webkit-slider-thumb { appearance: none; width: 18px; height: 18px; margin-top: -6px; border-radius: 50%; background: var(--text); }
  .time i { position: absolute; top: 8px; width: 3px; height: 14px; margin-left: -1px; border-radius: 2px; background: var(--faint); } .time em { position: absolute; top: -3px; width: 10px; height: 10px; margin-left: -5px; border-radius: 50%; background: var(--marigold); }
  .story { display: flex; align-items: center; gap: 6px; height: 40px; flex: none; } .story h2 { margin-right: auto; } .scenes { display: grid; grid-auto-flow: column; grid-auto-columns: minmax(150px, 1fr); gap: 9px; flex: none; overflow-x: auto; padding: 3px; scrollbar-width: none; } .scenes button { position: relative; height: 94px; border-radius: 14px; overflow: hidden; background: var(--c); color: var(--on); display: flex; align-items: flex-end; padding: 9px 12px; text-align: left; } .scenes img { position: absolute; inset: 0; width: 100%; height: 100%; object-fit: cover; } .scenes b { position: relative; font-weight: 600; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; } .scenes img + b { color: #fff; text-shadow: 0 0 6px #000, 0 1px 2px #000; } .scenes .on { box-shadow: 0 0 0 3px var(--text); }
  aside { width: var(--right); flex: none; border-radius: 24px; background: var(--panel); display: flex; flex-direction: column; min-height: 0; padding: 12px; } .notes { flex: 1; min-height: 0; overflow-y: auto; display: flex; flex-direction: column; gap: 10px; padding-top: 12px; } .notes > * { flex: none; } .notes .btn { align-self: flex-start; } .notes p { padding: 4px 6px; font-size: 15px; } .notes[hidden], .chat[hidden] { display: none; } .chips small { margin-left: 6px; color: inherit; opacity: .7; }
  .mnote { display: grid; grid-template-columns: auto 1fr auto; align-items: center; gap: 4px 10px; background: var(--raised); border-radius: 16px; padding: 8px 8px 6px 12px; } .n { background: var(--text); color: var(--page); width: 26px; height: 26px; } .mnote textarea { grid-column: 1 / -1; border: 0; background: none; outline: none; resize: none; padding: 2px; field-sizing: content; }
  .chat { flex: 1; min-height: 0; display: flex; flex-direction: column; margin: 8px -4px -4px; } .render { padding: 12px 4px 2px; flex: none; } .render h2 { margin: 10px 0 4px; } .file { display: flex; align-items: center; border-radius: 12px; } .file.on, .file:hover { background: var(--raised); } .file button:first-child { flex: 1; display: flex; align-items: center; gap: 9px; padding: 0 10px; height: 38px; overflow: hidden; } .do { display: flex; align-items: center; gap: 8px; margin-top: 12px; }
  .first { flex: 1; border-radius: 24px; background: var(--rose); color: var(--on-rose); display: grid; place-content: center; justify-items: center; gap: 10px; text-align: center; } .first h1 { font: 800 44px var(--head); margin-top: 10px; } .first p { font-size: 18px; max-width: 38ch; } .first div { display: flex; gap: 8px; margin-top: 16px; } .first .btn { background: var(--on-rose); color: var(--rose); }
</style>
