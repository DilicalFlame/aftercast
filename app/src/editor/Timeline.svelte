<script>
  // The timeline: one ruler and playhead over every track. Video tracks above the voice
  // (the waveform, with its own tools), sound tracks under it. Clips are dragged to move
  // (across tracks of their kind too), their ends to trim; they snap to the playhead, to
  // lines and to each other (Alt: they do not).
  import { hint } from "../ui/actions.svelte.js";
  import { onMount, untrack } from "svelte";
  import { view, zoom, app, ui, nr, tl, audio, ax, un, seekTo, clock, toEdit } from "./core.svelte.js";
  import { menu } from "./pop.js";
  import { tlx, beside, clipsOn, trackOf, media, scenesTrack, copy, clipMenu, cutMenu, laneMenu, aim, aimed as lit, adrift, soundOf, halves, crossings, setTrack, addTitle, showClip, addTrack, pick, addClip, lanes, setTail, addImport, picked, choose, markers, markerAt, PAINT, setWaits, dB, gainOf, setVoice, live, trySeq, laid, soundOnly, setSnap, wayOf, nameOf, MOVED } from "./seq.svelte.js";
  import Icon from "../ui/Icon.svelte";
  import { innerHeight } from "svelte/reactivity/window";
  import { sized } from "../ui/sized.svelte.js";
  import Edge from "../ui/Edge.svelte";
  import Pick from "./Pick.svelte";
  import Tile from "./Tile.svelte";
  import Num from "./Num.svelte";
  import { wheelAlong, RULER } from "./wave.js";
  import { everyFrame } from "./frames.js";
  import { add } from "./elements.svelte.js";
  import Notes from "./timeline/Notes.svelte";
  import Cross from "./timeline/Cross.svelte";
  import { aimed, CURSOR, grabber, said } from "./timeline/Drag.js";
  import { saveSeq, openPanel, publish, loadPublish } from "./core.svelte.js";

  let { detail = $bindable() } = $props();
  // The chapters of a recording of sound: they stand where the pictures would.
  $effect(() => { if (sound) untrack(() => app.Pub ?? loadPublish()); });
  let parts = $derived((app.Pub?.own ?? []).filter(c => c.vod_t != null).map(c => ({ ...c, at: c.vod_t + (app.Pub.zero ?? 0) })).sort((a, b) => a.at - b.at));
  const addPart = async () => { await publish("chapter", { title: "New chapter", vod_t: Math.max(0, audio.currentTime - (app.Pub?.zero ?? 0)) }); openPanel("chapters"); };
  // The rows: the pictures tall, words over them low, sounds lower still; the voice has what is left.
  const GAP = 8, TALL = { scenes: 72, video: 36, audio: 34 };
  let W = $state(0), body = $state();
  // The axis as the waveform has it, followed every frame (it scrolls and zooms by itself).
  let axis = $state({ start: 0, span: 30, rev: 0, orig: false }), now = $state(0);
  onMount(() => everyFrame(() => {
    now = audio.currentTime;
    if (tl.start !== axis.start || tl.span !== axis.span || nr.rev !== axis.rev || ui.original !== axis.orig) axis = { start: tl.start, span: tl.span, rev: nr.rev, orig: ui.original };
  }));
  const X = s => ((ax(s) - axis.start) / axis.span) * W; // a second of the recording, in pixels from the left

  let tracks = $derived(app.Q?.seq.tracks ?? []);
  let sound = $derived(soundOnly());
  let vids = $derived(sound ? [] : tracks.filter(t => t.kind === "video")), auds = $derived(tracks.filter(t => t.kind === "audio"));
  let pictures = $derived(tracks.findLast(t => t.kind === "video")?.id); // the row of pictures, hidden or not
  // Each track's lanes: as many as its clips overlap, one when none do.
  const MORE = { video: 34, audio: 30 }; // a lane after the first
  let lay = $derived(Object.fromEntries(tracks.map(t => [t.id, lanes(t.id)])));
  const count = t => Math.max(1, ...lay[t.id].map(x => x.lane + 1));
  const tall = t => TALL[t.id === pictures ? "scenes" : t.kind] + (count(t) - 1) * MORE[t.kind];
  let fixed = $derived(RULER + (sound ? 40 : 0) + [...vids, ...auds].reduce((s, t) => s + tall(t), 0));
  // As high as its rows need until it is dragged; lower than that, it scrolls. The player keeps 290.
  const high = sized("timeline", () => Math.max(304, fixed + 52), 120, () => (innerHeight.current ?? 778) - 290);
  let H = $derived(Math.max(high.now, fixed + 52));
  let rows = $derived.by(() => { // every row's place: video tracks, the voice, sound tracks
    const voice = H - fixed; // a strip in Video, what is left in Audio
    let y = RULER; const out = [];
    const add = t => { const h = tall(t), n = count(t); out.push({ t, top: y, h, n, clips: lay[t.id] }); y += h; };
    if (sound) { out.push({ parts: true, top: y, h: 40 }); y += 40; }
    for (const t of vids) add(t);
    out.push({ voice: true, top: y, h: voice }); y += voice;
    for (const t of auds) add(t);
    return out;
  });
  // A clip's lane within its row: a picture in front is above, a sound added over another below.
  const spot = (r, lane) => r.n < 2 ? "" : `top:${(r.t.kind === "video" ? r.n - 1 - lane : lane) * ((r.h - GAP) / r.n)}px;height:${(r.h - GAP) / r.n - 3}px;bottom:auto;`;
  $effect(() => { const v = rows.find(r => r.voice); nr.wave = { top: v.top, bottom: v.top + v.h, blocks: sound }; nr.rev++; });

  /* ---- dragging a clip, or its ends ---- */
  let held = $derived(tlx.held); // { id, how, side, x, y, was }, while it is dragged
  const grab = grabber({ get per() { return axis.span / W; }, get rows() { return rows; }, top: () => body.getBoundingClientRect().top, hold: h => (tlx.held = h) });
  const point = (e, c) => { if (!held) e.currentTarget.style.cursor = CURSOR[aimed(e, c).how]; }; // which of them a press would do
  // Twice on a cut opens it, twice on a clip its settings.
  function twice(e, c) {
    const { side } = aimed(e, c), by = side && beside(c, side);
    if (by) ui.cut = side === "start" ? c.id : by.id; else showClip(c.id);
  }
  function lane(e, t) { // a click on a track's empty place: the playhead goes there
    if (e.button || e.target !== e.currentTarget) return;
    choose(null);
    const r = body.getBoundingClientRect(); seekTo(un(axis.start + ((e.clientX - r.left) / W) * axis.span));
  }
  const at = e => { const r = body.getBoundingClientRect(); return un(axis.start + ((e.clientX - r.left) / W) * axis.span); };
  function drop(e, t) { // from the side panel onto a video track: there, from then
    e.preventDefault();
    const file = e.dataTransfer.getData("application/x-import");
    tlx.carried = ghost = null;
    if (file) return addImport(JSON.parse(file), ax(at(e)), t.id, goes(e));
    const it = e.dataTransfer.getData("application/x-element");
    if (it && t.kind === "video") add(JSON.parse(it), { at: at(e), track: t.id });
  }
  // A file dragged over it: a line where it pushes its way in, a box over what gives way.
  let ghost = $state(null); // { x, w, top, h, how }
  const goes = e => ((e.ctrlKey || e.metaKey) !== tlx.snap ? "insert" : "overwrite");
  function over(e, r) {
    e.preventDefault(); const f = tlx.carried; if (!f) return;
    const x = e.clientX - body.getBoundingClientRect().left;
    ghost = { x, w: ((f.len ?? 5) / axis.span) * W, top: r.top, h: r.h - GAP, how: goes(e) };
  }
  $effect(() => { if (!tlx.carried) ghost = null; });
  // The markers on a clip, where they stand on it.
  const on = c => { axis; return markers().filter(m => m.clip === c.id && markerAt(m) != null).map(m => ({ m, x: X(c.start) + ((markerAt(m) - ax(c.start)) / axis.span) * W })); };
  function laneCtx(e, t) { e.preventDefault(); e.stopPropagation(); if (e.target.closest(".clip")) return; menu(e, laneMenu(e, t.id, at(e))); }
  function clipCtx(e, c) { // at a cut, what can be done with the cut comes first
    e.preventDefault(); e.stopPropagation();
    const { side } = aimed(e, c), by = side && beside(c, side), next = side === "start" ? c : by, own = clipMenu(e, c);
    menu(e, by && soundOf(next) ? [...cutMenu(next.id), "-", ...own] : own);
  }
  // Where a sound goes on over what is not its picture, in pixels from its start: [left, width].
  const overhang = c => { axis; const v = halves(c).find(o => trackOf(o)?.kind === "video"); if (!v) return []; const a = X(c.start), b = X(c.end), x = X(v.start), y = X(v.end); return [[0, x - a], [y - a, b - y]].filter(([, w]) => w > 2); };
  const frames = c => { axis; const n = Math.round(adrift(c) * (app.Q.seq.fps || 30)); return n && `${n > 0 ? "+" : ""}${n} ${Math.abs(n) === 1 ? "frame" : "frames"}`; };
  function headCtx(e, t) { e.preventDefault(); e.stopPropagation(); menu(e, laneMenu(e, t.id, audio.currentTime)); }

  /* ---- the video's end, dragged: longer than the recording, or back to it ---- */
  let pull = $state(null); // seconds added or taken while it is dragged
  function stretch(e) {
    if (e.button) return; e.preventDefault(); e.stopPropagation();
    const x0 = e.clientX, was = app.Q.seq.tail ?? 0, per = axis.span / W;
    const move = ev => (pull = Math.max(-was, Math.round((ev.clientX - x0) * per * 2) / 2));
    const up = async () => {
      removeEventListener("pointermove", move);
      const d = pull; pull = null;
      if (d) { await setTail(was + d); view(0, Infinity); }
    };
    addEventListener("pointermove", move); addEventListener("pointerup", up, { once: true });
  }
  let endAt = $derived.by(() => { axis; return X(app.P.duration) + ((pull ?? 0) / axis.span) * W; });
  /* ---- the wheel moves along from anywhere on the timeline, not only over the waveform ---- */
  $effect(() => {
    const el = body, over = e => { if (e.target !== detail) wheelAlong(e, el); };
    el.addEventListener("wheel", over, { passive: false });
    return () => el.removeEventListener("wheel", over);
  });
  /* ---- a sound's level, dragged on the clip: top +12 dB, bottom -40 dB ---- */
  const TOP = 12, LOW = -40, lvl = c => Math.max(0, Math.min(100, ((Math.max(LOW, dB(c.gain ?? 1)) - LOW) / (TOP - LOW)) * 100));
  let showDb = $state(null); // { id, d } while dragged
  function level(e, c) {
    if (e.button) return; e.stopPropagation(); e.preventDefault(); choose(c.id);
    const r = e.currentTarget.parentElement.getBoundingClientRect();
    const move = ev => {
      const f = 1 - Math.max(0, Math.min(1, (ev.clientY - r.top - 3) / (r.height - 6))), d = Math.round((LOW + f * (TOP - LOW)) * 2) / 2;
      const s = copy(), x = s.clips.find(y => y.id === c.id); x.gain = gainOf(d); if (x.gain === 1) delete x.gain;
      trySeq(s); showDb = { id: c.id, d };
    };
    const up = () => { removeEventListener("pointermove", move); if (showDb) saveSeq(JSON.parse(JSON.stringify(app.Q.seq))); showDb = null; };
    addEventListener("pointermove", move); addEventListener("pointerup", up, { once: true });
  }
  /* ---- the joins between scenes: their transitions, chosen there ---- */
  let joins = $derived.by(() => { axis; const id = scenesTrack(); if (!id) return []; const l = laid(id); return l.slice(1).map((x, i) => (x.a - l[i].b < 0.05 ? x.c : null)).filter(Boolean); });
  let head = $derived.by(() => { axis; return X(now); });
  const NAMES = { Overlays: "Titles", Scenes: "Pictures", "Voice +": "Added voice" }; // as they are first called
  const name = t => NAMES[t.name] ?? t.name;
  const icon = t => (t.kind === "video" ? (t.id === pictures ? "pic" : "text") : t.id === "a1" ? "plus" : /music/i.test(t.name) ? "music" : "spark");
  const mk = c => media(c);
  const tip = c => `${nameOf(c)}\n${clock(toEdit(c.start))} to ${clock(toEdit(c.end))}${c.into ? "\nComes in: " + wayOf(c.into) : ""}${c.move ? "\n" + MOVED[c.move] : ""}`;
  // Where no picture lies over a recording of sound alone: a place for one.
  let holes = $derived.by(() => {
    axis; const id = scenesTrack(); if (!id || app.P.picture || !clipsOn(id).length || ui.original) return [];
    const out = [], end = app.P.length; let from = 0;
    for (const x of [...laid(id), { a: end, b: end }]) { if (x.a - from > 0.3) out.push([from, x.a]); from = Math.max(from, x.b); }
    return out.map(([a, b]) => ({ a, x: ((a - axis.start) / axis.span) * W, w: ((b - a) / axis.span) * W })).filter(h => h.x + h.w > 0 && h.x < W && h.w > 26);
  });
</script>

{#snippet light(id, on, what)}<button class="light" class:lit={on} title="{on ? `Lift, take out and put in reach ${what}` : `Lift, take out and put in leave ${what} alone`}. With Alt, only this one" aria-pressed={on} aria-label="Reach {what}" onclick={e => aim(id, e.altKey)}></button>{/snippet}

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div class="hold">
<Edge size={high} way={-1} flat label="The timeline's height" style="left: 0; right: 0; top: -14px" />
<div class="tl" style:height="{high.now}px" style:grid-template-rows="{H}px">
  <div class="heads">
    <div class="tools" style:height="{RULER}px">
      <button aria-pressed={tlx.snap} title="Line things up as they are dragged, and bring along what follows an edge (hold Alt: not this once)" aria-label="Line things up" onclick={() => setSnap(!tlx.snap)}><Icon name="magnet" size={16} /></button>
      <button aria-pressed={tlx.waits} title="Your voice waits while what you put in plays" aria-label="Your voice waits" onclick={() => setWaits(!tlx.waits)}><Icon name="pause" size={16} /></button>
      <button title="Further away{hint("further")}, or Ctrl and the wheel. Double click: all of it{hint("see-all")}" aria-label="Further away" onclick={() => zoom(2)} ondblclick={() => view(0, Infinity)}><Icon name="minus" size={18} /></button>
      <button title="Closer{hint("closer")}, or Ctrl and the wheel" aria-label="Closer" onclick={() => zoom(0.5)}><Icon name="plus" size={18} /></button>
    </div>
    {#each rows as r (r.t?.id ?? (r.parts ? "parts" : "voice"))}
      {#if r.parts}
        <button class="head parts" style:height="{r.h}px" title="Name what begins at the playhead" onclick={addPart}><Icon name="list" size={17} /><span>Chapters</span></button>
      {:else if r.voice}
        <div class="head" style:height="{r.h}px">{@render light("voice", app.Q?.seq.voice_aim ?? true, "what you say")}<Icon name="mic" size={17} /><span>Voice</span>
          <Num value={dB(app.Q?.seq.voice ?? 1)} min={-30} max={12} step={0.5} unit=" dB" title="How loud your voice is. Drag or type" {...live(setVoice)} plain /><span class="spare"></span>
        </div>
      {:else}
        <div class="head" class:off={r.t.off} class:quiet_={!r.clips.length} style:height="{r.h}px" oncontextmenu={e => headCtx(e, r.t)}>
          {@render light(r.t.id, lit(r.t), name(r.t))}
          <button class="kind" title={r.t.kind === "audio" ? "Add a sound here" : r.t.id === pictures ? "Add a picture here" : "Add words here"} aria-label="Add to {name(r.t)}"
            onclick={() => (r.t.kind === "video" && r.t.id !== pictures ? addTitle(audio.currentTime, r.t.id) : pick(r.t.kind === "audio", a => addClip(r.t.id, audio.currentTime, a)))}><i class="own"><Icon name={icon(r.t)} size={17} /></i><i class="plus"><Icon name="plus" size={17} /></i></button>
          <span title={r.t.id === "a1" ? "Sound here goes on as your voice after the recording: its words join the lines" : name(r.t)}>{name(r.t)}</span>
          <button class="ic" class:held={r.t.off} title={r.t.kind === "audio" ? (r.t.off ? "Sound back on" : "Silence it") : r.t.off ? "Show it" : "Hide it"} aria-label={r.t.off ? "Back on" : "Off"} onclick={() => setTrack(r.t.id, { off: !r.t.off })}><Icon name={r.t.kind === "audio" ? (r.t.off ? "mute" : "vol") : r.t.off ? "eyeoff" : "eye"} size={16} /></button>
          <button class="ic" class:held={r.t.free} title={r.t.free ? "It stays when others are pushed. Press to let it go along" : "It goes along when others are pushed. Press to keep it where it is"} aria-label={r.t.free ? "Go along with the others" : "Stay where it is"} onclick={() => setTrack(r.t.id, { free: r.t.free ? undefined : true })}><Icon name="link" size={16} /></button>
          {#if r.t.lock}<button class="ic lock held" title="Unlock it" aria-label="Unlock" onclick={() => setTrack(r.t.id, { lock: false })}><Icon name="lock" size={16} /></button>{/if}
          {#if r.t.kind === "audio"}<Num value={dB(r.t.gain ?? 1)} min={-40} max={12} step={0.5} unit=" dB" title="How loud all of it is, over each sound's own. Drag or type" {...live((d, how) => setTrack(r.t.id, { gain: gainOf(d) === 1 ? undefined : gainOf(d) }, how))} plain />{/if}
        </div>
      {/if}
    {/each}
  </div>
  <div class="body" bind:this={body} bind:clientWidth={W}>
    <canvas id="detail" aria-label="Your voice. Drag to choose a stretch, the wheel moves along, Ctrl and the wheel come closer." bind:this={detail} ondragover={e => e.preventDefault()} ondrop={e => drop(e, { id: "a1", kind: "audio" })}></canvas>
    {#if sound}
      {#each parts as c, i (c.cid)}
        {@const x = X(c.at)}
        {@const w = X(parts[i + 1]?.at ?? app.P.duration) - x}
        {#if x + w > 0 && x < W && w > 1}<button class="part" class:on={now >= c.at && now < (parts[i + 1]?.at ?? Infinity)} style:left="{x + 1}px" style:width="{w - 3}px" style:top="{RULER + 2}px" title={c.title} onclick={() => seekTo(c.at)} ondblclick={() => openPanel("chapters")}><span style:margin-left="{Math.max(0, -x)}px">{c.title}</span></button>{/if}
      {/each}
      <button class="more" onclick={() => openPanel("pictures")}><Icon name="pic" size={16} />Add pictures</button>
    {/if}
    {#each rows.filter(r => r.t) as r (r.t.id)}
      {@const t = r.t}
      {@const scenes = t.id === pictures}
      <div class="lane" class:off={t.off} data-track={t.id} style:top="{r.top}px" style:height="{r.h}px"
        onpointerdown={e => lane(e, t)} ondragover={e => over(e, r)} ondragleave={() => (ghost = null)} ondrop={e => drop(e, t)} oncontextmenu={e => laneCtx(e, t)} ondblclick={e => { if (e.target === e.currentTarget) { const s = at(e); pick(t.kind === "audio", a => addClip(t.id, s, a), { at: s }); } }}>
        {#if scenes}{#each holes as h (h.a)}<button class="hole" style:left="{h.x + 3}px" style:width="{h.w - 6}px" style:height="{r.n > 1 ? null : r.h - GAP + "px"}" title="Add a picture here" onpointerdown={e => e.stopPropagation()} onclick={() => pick(false, a => addClip(t.id, un(h.a), a), { at: un(h.a) })}><Icon name="plus" size={18} />{#if h.w > 92}Picture{/if}</button>{/each}{/if}
        {#each r.clips as { c, lane: at_ } (c.id)}
          {@const x = X(c.start)}
          {@const w = X(c.end) - x}
          {#if x + w > -40 && x < W + 40 && w > 0}
            {@const m = mk(c)}
            <div class="clip" class:on={picked().includes(c.id)} class:held={held?.id === c.id} class:lost={m && !m.found} class:sound={t.kind === "audio"} class:scene={scenes}
              style="{spot(r, at_)}" style:left="{x + 1}px" style:width="{Math.max(3, w - 3)}px" title={tip(c)}
              onpointerdown={e => grab(e, c)} onpointermove={e => point(e, c)} oncontextmenu={e => clipCtx(e, c)} ondblclick={e => twice(e, c)}>
              <Tile clip={c} {m} {x} {w} full={W} per={axis.span / W} sound={t.kind === "audio"} />
              {#if t.kind === "audio"}{#each overhang(c) as [l, wide]}<i class="hang" style:left="{l}px" style:width="{wide}px"></i>{/each}{/if}
              {#if frames(c)}<b class="drift" title="Its sound and its picture are not in step. Right click to bring them together">{frames(c)}</b>{/if}
              {#each c.keys ?? [] as k}<i class="kf" style:left="{(k.at / axis.span) * W}px" title="A movement point"></i>{/each}
              {#each on(c) as n (n.m.id)}<i class="note" style:left="{n.x - x - 5}px" style:background={PAINT[n.m.colour || "yellow"]} title={n.m.words || "A marker"}></i>{/each}
              {#if t.kind === "audio" && w > 20 && picked().includes(c.id)}<i class="gain" style:bottom="{lvl(c)}%" title="{dB(c.gain ?? 1)} dB: drag up or down" onpointerdown={e => level(e, c)}></i>{#if showDb?.id === c.id}<b class="db">{showDb.d > 0 ? "+" : ""}{showDb.d} dB</b>{/if}{/if}
            </div>
          {/if}
        {/each}
        {#if t.kind === "audio"}{#each (axis, crossings(t.id)) as o (o.c.id)}{@const x = ((o.a - axis.start) / axis.span) * W}{@const w = ((o.b - o.a) / axis.span) * W}{#if w > 4 && x < W && x + w > 0}<Cross c={o.c} a={o.a} b={o.b} {x} {w} per={axis.span / W} />{/if}{/each}{/if}
        {#if scenes}
          {#each joins as c (c.id)}
            {@const jx = X(c.start)}
            {#if jx > -10 && jx < W + 10}<button class="join" class:set={!!c.into} class:at={ui.join === c.id} style:left="{jx - 11}px" style:top="{(r.n > 1 ? r.h - GAP - (r.h - GAP) / r.n / 2 : (r.h - GAP) / 2) - 11}px" title="Comes in: {wayOf(c.into)}" aria-label="How it comes in" onpointerdown={e => e.stopPropagation()} oncontextmenu={e => { e.preventDefault(); e.stopPropagation(); menu(e, soundOf(c) ? cutMenu(c.id) : cutMenu(c.id).slice(0, 1)); }} onclick={() => { choose(c.id); ui.join = c.id; }}><Icon name="trans" size={15} /></button>{/if}
          {/each}
        {/if}
      </div>
    {/each}
    {#if app.Q && (pull != null || endAt <= W + 30)}
      <div class="tail" class:pulled={pull != null} style:left="{Math.min(W - 8, endAt)}px" title="Where the video ends. Drag it on, and it lasts longer than the recording" onpointerdown={stretch}>
        {#if pull != null}<span>{pull >= 0 ? "+" : ""}{pull} s</span>{/if}</div>
    {/if}
    {#if head >= 0 && head <= W}<i class="playhead" style:left="{head}px"></i>{/if}
    {#if !tracks.length && app.Q}<button class="hole" style:left="8px" style:top="{RULER}px" style:height="40px" onclick={() => addTrack("video")}><Icon name="plus" size={18} />Pictures</button>{/if}
    {#if ghost}<i class="ghost {ghost.how}" style:left="{ghost.x}px" style:width="{ghost.w}px" style:top="{ghost.top}px" style:height="{ghost.h}px"></i>{/if}
    <Notes {X} {W} per={axis.span / W} voice={rows.find(r => r.voice)} />
    {#if held && said(held)}<b class="said" style:left="{held.x + 14}px" style:top="{held.y - 34}px">{said(held)}</b>{/if}
    <Pick {X} {W} top={rows.find(r => r.voice).top} />
  </div>
</div>
</div>

<style>
  .tl { position: relative; display: grid; grid-template-columns: 196px minmax(0, 1fr); background: var(--ink); overflow: hidden auto; }
  .hold { position: relative; }
  .heads { padding: 0 10px 0 12px; }
  .tools { display: flex; align-items: center; gap: 2px; margin-left: -4px; }
  .tools button { width: 26px; height: 26px; border-radius: 8px; display: grid; place-items: center; color: var(--dim); } .tools button:hover { background: var(--raised); color: var(--text); } .tools [aria-pressed="true"] { color: var(--text); } .tools [aria-pressed="false"] { opacity: .5; }
  .head { display: flex; align-items: center; gap: 7px; padding-bottom: 8px; font-weight: 600; font-size: 14.5px; } .head > :global(svg) { color: var(--dim); }
  .head > span { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .head { position: relative; } .light { position: absolute; left: -12px; top: 0; bottom: 8px; width: 12px; display: grid; place-items: center; } .light::before { content: ""; width: 5px; height: 5px; border-radius: 50%; background: var(--line); } .light.lit::before { background: var(--marigold); } .light:hover::before { outline: 2px solid var(--faint); }
  .head > :global(.num) { flex: none; } .head > .spare { flex: none; width: 16px; }
  .quiet_, .head.off { color: var(--faint); font-weight: 500; }
  .kind { display: grid; width: 17px; color: var(--dim); } .kind i { grid-area: 1/1; } .plus { opacity: 0; } .kind:hover { color: var(--marigold-text); } .kind:hover .own { opacity: 0; } .kind:hover .plus { opacity: 1; }
  .ic { color: var(--dim); display: grid; opacity: 0; order: 1; flex: none; } .ic:hover { color: var(--text); } .head:hover .ic, .ic:focus-visible, .ic.held { opacity: 1; } .lock { order: 0; } .ic.held { color: var(--marigold-text); }
  .body { position: relative; overflow: hidden; touch-action: none; }
  #detail { position: absolute; inset: 0; width: 100%; height: 100%; touch-action: none; }
  .lane { position: absolute; left: 0; right: 0; } .lane.off { opacity: .35; }
  .clip { position: absolute; top: 0; bottom: 8px; border-radius: 9px; background: var(--raised); overflow: hidden; cursor: grab; touch-action: none; }
  .scene { border-radius: 13px; } .sound { background: var(--panel); }
  .clip.held { cursor: grabbing; } .said { position: fixed; z-index: 20; padding: 4px 11px; border-radius: 9px; background: var(--text); color: var(--page); font-size: 13.5px; font-weight: 600; font-variant-numeric: tabular-nums; white-space: pre; pointer-events: none; } .clip.lost { outline: 2px dashed var(--red); outline-offset: -2px; }
  .clip.on::after { content: ""; position: absolute; inset: 0; border: 2.5px solid var(--text); border-radius: inherit; pointer-events: none; }
  .kf { position: absolute; bottom: 4px; width: 8px; height: 8px; margin-left: -4px; rotate: 45deg; background: var(--marigold); border-radius: 1px; }
  .gain { position: absolute; left: 0; right: 0; height: 7px; margin-bottom: -3px; cursor: ns-resize; background: linear-gradient(var(--marigold), var(--marigold)) center / 100% 2px no-repeat; }
  .db { position: absolute; right: 8px; top: 50%; translate: 0 -50%; font-size: 13px; background: var(--ink); padding: 1px 7px; border-radius: 7px; }
  .join { position: absolute; min-height: 0; z-index: 2; width: 22px; height: 22px; border-radius: 50%; display: grid; place-items: center; background: var(--text); color: var(--page); opacity: 0; } .join.set, .join:hover, .join:focus-visible, .join.at { opacity: 1; } .join.at { background: var(--marigold); color: var(--on-marigold); }
  .hole { position: absolute; top: 0; border: 1.5px dashed var(--faint); border-radius: 13px; display: flex; align-items: center; justify-content: center; gap: 7px; font-size: 14.5px; font-weight: 500; color: var(--dim); min-width: 0; overflow: hidden; } .hole :global(svg) { color: var(--marigold-text); flex: none; } .hole:hover { background: var(--panel); color: var(--text); }
  .hang { position: absolute; top: 0; bottom: 0; background: color-mix(in srgb, var(--ink) 45%, transparent); pointer-events: none; }
  .drift { position: absolute; right: 5px; top: 3px; padding: 0 6px; border-radius: 6px; font-size: 12px; line-height: 17px; background: var(--red); color: var(--on-red); z-index: 2; }
  .note { position: absolute; top: 0; width: 10px; height: 9px; clip-path: polygon(0 0, 100% 0, 100% 50%, 50% 100%, 0 50%); z-index: 2; }
  .ghost { position: absolute; z-index: 5; pointer-events: none; border-radius: 10px; } .overwrite { border: 2px solid var(--marigold); background: color-mix(in srgb, var(--marigold) 30%, transparent); } .insert { border-left: 3px solid var(--marigold); border-radius: 0; background: linear-gradient(90deg, color-mix(in srgb, var(--marigold) 32%, transparent), transparent); }
  .tail { position: absolute; z-index: 3; top: 0; bottom: 0; width: 8px; cursor: ew-resize; touch-action: none; border-left: 2px solid var(--line); } .tail:hover, .tail.pulled { border-color: var(--marigold); }
  .tail span { position: absolute; right: 12px; top: 4px; font-size: 13px; font-weight: 600; white-space: nowrap; }
  .playhead { position: absolute; z-index: 4; top: 18px; bottom: 0; width: 2px; margin-left: -1px; background: var(--marigold); pointer-events: none; }
  .playhead::before { content: ""; position: absolute; left: -6px; top: -2px; width: 14px; height: 14px; border-radius: 50%; background: var(--marigold); }
  .part { position: absolute; height: 34px; padding: 0 11px; border-radius: 10px; background: var(--panel); color: var(--dim); font-weight: 500; text-align: left; overflow: hidden; white-space: nowrap; min-height: 0; } .part:hover, .part.on { background: var(--raised); color: var(--text); }
  .parts { width: 100%; text-align: left; } .parts:hover { color: var(--marigold-text); }
  .more { position: absolute; right: 14px; bottom: 10px; z-index: 3; height: 34px; min-height: 0; padding: 0 14px 0 11px; border-radius: 17px; background: var(--raised); font-weight: 600; display: flex; align-items: center; gap: 7px; } .more:hover { background: var(--hover); }
</style>
