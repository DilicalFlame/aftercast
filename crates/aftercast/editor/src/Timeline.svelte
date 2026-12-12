<script>
  // The timeline: one ruler and playhead over every track. Video tracks above the voice
  // (the waveform, with its own tools), sound tracks under it. Clips are dragged to move
  // (across tracks of their kind too), their ends to trim; they snap to the playhead, to
  // lines and to each other (Alt: they do not).
  import { onMount } from "svelte";
  import { view, app, ui, nr, tl, audio, ax, un, seekTo, clock, toEdit } from "./core.svelte.js";
  import { menu } from "./pop.js";
  import { tlx, setHeight, clipsOn, trackOf, media, scenesTrack, copy, trans, clipMenu, laneMenu, setTrack, showClip, addTrack, pick, addClip, lanes, setTail, recAt, saveGrown, addImport, picked, choose, dB, gainOf, setVoice, live, trySeq, laid, transMenu, clipById } from "./seq.svelte.js";
  import ClipBar from "./ClipBar.svelte";
  import Num from "./Num.svelte";
  import { wheelAlong, RULER } from "./wave.js";
  import { add } from "./elements.svelte.js";
  import { saveSeq } from "./core.svelte.js";

  let { detail = $bindable() } = $props();
  // In Video the video tracks are the large ones and the voice is a strip; in Audio the
  // other way about.
  let VH = $derived(ui.board ? 62 : 46);
  const AH = 32, WORDS = 18;
  let W = $state(0), body = $state();
  // The axis as the waveform has it, followed every frame (it scrolls and zooms by itself).
  let axis = $state({ start: 0, span: 30, rev: 0, orig: false }), now = $state(0);
  onMount(() => {
    let id; const loop = () => {
      id = requestAnimationFrame(loop);
      now = audio.currentTime;
      if (tl.start !== axis.start || tl.span !== axis.span || nr.rev !== axis.rev || ui.original !== axis.orig) axis = { start: tl.start, span: tl.span, rev: nr.rev, orig: ui.original };
    }; loop();
    return () => cancelAnimationFrame(id);
  });
  const X = s => ((ax(s) - axis.start) / axis.span) * W; // a second of the recording, in pixels from the left
  const s0c = id => app.Q.seq.clips.find(x => x.id === id);

  let tracks = $derived(app.Q?.seq.tracks ?? []);
  let vids = $derived(tracks.filter(t => t.kind === "video")), auds = $derived(tracks.filter(t => t.kind === "audio"));
  // Each track's lanes: as many as its clips overlap, one when none do.
  const MORE = { video: 32, audio: 24 }; // a lane after the first
  let lay = $derived(Object.fromEntries(tracks.map(t => [t.id, lanes(t.id)])));
  const count = t => Math.max(1, ...lay[t.id].map(x => x.lane + 1));
  const tall = t => (t.kind === "video" ? VH : AH) + (count(t) - 1) * MORE[t.kind];
  let fixed = $derived(RULER + tracks.reduce((s, t) => s + tall(t), 0));
  let H = $derived(ui.board ? Math.max(tlx.dock - 40, fixed + 40) : Math.max(tlx.height, fixed + 64));
  let rows = $derived.by(() => { // every row's place: video tracks, the voice, sound tracks
    const voice = H - fixed; // a strip in Video, what is left in Audio
    let y = RULER; const out = [];
    const add = t => { const h = tall(t), n = count(t); out.push({ t, top: y, h, n, clips: lay[t.id] }); y += h; };
    for (const t of vids) add(t);
    out.push({ voice: true, top: y, h: voice }); y += voice;
    for (const t of auds) add(t);
    return out;
  });
  // Over the clip in hand, or under it when there is no room above; it goes where the clip goes.
  const BAR = 30;
  let barAt = $derived.by(() => {
    for (const r of rows) for (const { c, lane } of r.clips ?? []) {
      if (c.id !== tlx.clip || held) continue;
      const x = X(c.start), end = X(c.end);
      if (end < 0 || x > W) return null;
      const h = r.n < 2 ? r.h : r.h / r.n, top = r.top + (r.n < 2 ? 0 : (r.t.kind === "video" ? r.n - 1 - lane : lane) * h);
      return { x: Math.max(2, Math.min(x, W - 210)), y: top >= BAR ? top - BAR : top + h + 2 };
    }
    return null;
  });
  // A clip's lane within its row: a picture in front is above, a sound added over another below.
  const spot = (r, lane) => r.n < 2 ? "" : `top:${(r.t.kind === "video" ? r.n - 1 - lane : lane) * (r.h / r.n) + 2}px;height:${r.h / r.n - 3}px;bottom:auto;`;
  $effect(() => { const v = rows.find(r => r.voice); nr.wave = { top: v.top, bottom: v.top + v.h }; nr.rev++; });

  /* ---- dragging a clip, or its ends ---- */
  let held = $state(null); // { id, what: move|start|end }
  function grab(e, c) {
    if (e.button) return;
    e.stopPropagation();
    if (e.ctrlKey || e.metaKey || e.shiftKey) return choose(c.id, true);
    if (!picked().includes(c.id)) choose(c.id); else tlx.clip = c.id;
    if (trackOf(c)?.lock) return;
    const group = picked().filter(id => id !== c.id && !trackOf(s0c(id))?.lock); // moved along with it
    const r = e.currentTarget.getBoundingClientRect(), x0 = e.clientX;
    const what = e.clientX - r.left < 7 ? "start" : r.right - e.clientX < 7 ? "end" : "move";
    const s0 = copy(), c0 = s0.clips.find(x => x.id === c.id), a0 = ax(c0.start), b0 = ax(c0.end), kind = trackOf(c0).kind;
    const len = (axis.span / W) * 1; // seconds a pixel
    // What a clip's edges snap to: the playhead, the other clips, the lines' starts.
    const marks = [ax(audio.currentTime), ...s0.clips.filter(x => x.id !== c.id).flatMap(x => [ax(x.start), ax(x.end)]), ...app.P.chunks.filter(x => !x.cut && !x.noise).map(x => ax(x.s))];
    const snap = (t, ev) => { if (ev.altKey) return t; let best = t, d = 7 * len; for (const m of marks) if (Math.abs(m - t) < d) { d = Math.abs(m - t); best = m; } return best; };
    let moved = false;
    const move = ev => {
      const dt = (ev.clientX - x0) * len; if (!moved && Math.abs(ev.clientX - x0) < 3) return;
      moved = true; held = { id: c.id, what };
      const s = copy(), x = s.clips.find(y => y.id === c.id); if (!x) return;
      // Moved or drawn out past the end, a clip takes the video with it.
      const top = Math.max(0, ax(0)), end = Infinity;
      if (what === "move") {
        // The start or the end, whichever is nearer something to snap to.
        let a = a0 + dt; const da = snap(a, ev) - a, db = snap(b0 + dt, ev) - (b0 + dt);
        a += da && (!db || Math.abs(da) <= Math.abs(db)) ? da : db;
        a = Math.max(top, Math.min(end - (b0 - a0), a));
        x.start = +recAt(a).toFixed(3); x.end = +recAt(a + (b0 - a0)).toFixed(3);
        // The others picked go as far; one clip alone may go across tracks of its kind.
        for (const id of group) {
          const g0 = s0.clips.find(y => y.id === id), g = s.clips.find(y => y.id === id), d = a - a0;
          g.start = +recAt(Math.max(top, ax(g0.start) + d)).toFixed(3); g.end = +recAt(Math.min(end, ax(g0.end) + d)).toFixed(3);
        }
        const y = ev.clientY - body.getBoundingClientRect().top, row = rows.find(r => r.t && y >= r.top && y < r.top + r.h);
        if (!group.length && row && row.t.kind === kind && !row.t.lock) x.track = row.t.id;
      } else if (what === "start") {
        const a = Math.max(top, Math.min(b0 - 0.1, snap(a0 + dt, ev)));
        x.start = +recAt(a).toFixed(3);
        const k = media(c0)?.kind; if (k === "video" || k === "audio") x.from = +Math.max(0, (c0.from || 0) + (a - a0)).toFixed(3);
      } else {
        const b = Math.min(end, Math.max(a0 + 0.1, snap(b0 + dt, ev)));
        x.end = +recAt(b).toFixed(3);
      }
      app.Q = { ...app.Q, seq: s };
    };
    const up = () => {
      removeEventListener("pointermove", move); held = null;
      if (moved) { const seq = JSON.parse(JSON.stringify(app.Q.seq)); saveGrown(seq, Math.max(...seq.clips.map(x => ax(x.end)))); }
    };
    addEventListener("pointermove", move); addEventListener("pointerup", up, { once: true });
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
    if (file) return addImport(JSON.parse(file), ax(at(e)), t.id);
    const it = e.dataTransfer.getData("application/x-element");
    if (it && t.kind === "video") add(JSON.parse(it), { at: at(e), track: t.id });
  }
  function laneCtx(e, t) { e.preventDefault(); e.stopPropagation(); if (e.target.closest(".clip")) return; menu(e, laneMenu(e, t.id, at(e))); }
  function clipCtx(e, c) { e.preventDefault(); e.stopPropagation(); menu(e, clipMenu(e, c)); }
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
  /* ---- resizing the timeline ---- */
  function resize(e) {
    const y0 = e.clientY, h0 = tlx.height;
    const move = ev => setHeight(h0 - (ev.clientY - y0));
    addEventListener("pointermove", move); addEventListener("pointerup", () => removeEventListener("pointermove", move), { once: true });
  }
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
  const name = t => (t.kind === "video" ? "V" : "A") + (t.kind === "video" ? vids.length - vids.indexOf(t) : auds.indexOf(t) + 2);
  const mk = c => media(c);
  const tip = c => `${c.label || mk(c)?.name || c.id}\n${clock(toEdit(c.start))} to ${clock(toEdit(c.end))}${c.into ? "\nin: " + c.into : ""}${c.move ? "\nmoves " + c.move : ""}`;
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div class="tl" style:height="{H}px">
  <div class="tlgrip" title="Drag to resize the timeline" onpointerdown={resize}></div>
  <div class="heads">
    <div class="rulerhead" style:height="{RULER}px">
      <Num value={app.Q?.seq.tail ?? 0} min={0} max={3600} step={0.5} unit="s" label="end +" title="Seconds the video goes on after the recording ends. Drag, or type an exact number." onchange={setTail} />
    </div>
    {#each rows as r (r.t?.id ?? "voice")}
      {#if r.voice}
        <div class="head voice" style:height="{r.h}px"><b>A1</b><span>Voice</span>
          <Num value={dB(app.Q?.seq.voice ?? 1)} min={-30} max={12} step={0.5} unit="dB" title="The voice's level; drag or type. Effects and music are heard against it." {...live(setVoice)} />
        </div>
      {:else}
        <div class="head" class:off={r.t.off} style:height="{r.h}px" oncontextmenu={e => headCtx(e, r.t)}>
          <b>{name(r.t)}</b><span title={r.t.id === "a1" ? "Sound here goes on as the voice after the recording: it is put in the transcript" : undefined}>{r.t.name}</span>
          {#if r.t.kind === "audio"}<Num value={dB(r.t.gain ?? 1)} min={-40} max={12} step={0.5} unit="dB" title="The track's level, over each clip's own" {...live((d, how) => setTrack(r.t.id, { gain: gainOf(d) === 1 ? undefined : gainOf(d) }, how))} />{/if}
          <button class="ic" aria-pressed={!r.t.off} title={r.t.kind === "audio" ? (r.t.off ? "Unmute" : "Mute") : r.t.off ? "Show" : "Hide"} onclick={() => setTrack(r.t.id, { off: !r.t.off })}>{r.t.kind === "audio" ? (r.t.off ? "M" : "♪") : r.t.off ? "○" : "◉"}</button>
          <button class="ic" aria-pressed={!!r.t.lock} title={r.t.lock ? "Unlock" : "Lock"} onclick={() => setTrack(r.t.id, { lock: !r.t.lock })}>{r.t.lock ? "■" : "□"}</button>
        </div>
      {/if}
    {/each}
  </div>
  <div class="tlbody" bind:this={body} bind:clientWidth={W}>
    <canvas id="detail" aria-label="Waveform. Drag to select, the wheel scrolls it, Ctrl and the wheel zoom." bind:this={detail} ondragover={e => e.preventDefault()} ondrop={e => drop(e, { id: "a1", kind: "audio" })}></canvas>
    {#each rows.filter(r => r.t) as r (r.t.id)}
      {@const t = r.t}
      <div class="lane" class:off={t.off} class:audio={t.kind === "audio"} class:scenes={t.id === scenesTrack()} data-track={t.id} style:top="{r.top}px" style:height="{r.h}px"
        onpointerdown={e => lane(e, t)} ondragover={e => e.preventDefault()} ondrop={e => drop(e, t)} oncontextmenu={e => laneCtx(e, t)} ondblclick={e => { if (e.target === e.currentTarget) { const s = at(e); pick(e, t.kind === "audio", a => addClip(t.id, s, a)); } }}>
        {#each r.clips as { c, lane: at_ } (c.id)}
          {@const x = X(c.start)}
          {@const w = X(c.end) - x}
          {#if x + w > -40 && x < W + 40 && w > 0}
            {@const m = mk(c)}
            {@const tr = t.id === scenesTrack() && !at_ ? trans(c.into) : null}
            <div class="clip" class:on={picked().includes(c.id)} class:title={!!c.text} class:held={held?.id === c.id} class:lost={m && !m.found} class:sound={t.kind === "audio"}
              style="{spot(r, at_)}" style:left="{x}px" style:width="{Math.max(2, w)}px" title={tip(c)}
              style:background-image={t.kind === "video" && c.asset && m?.thumb ? `url(/asset/thumb/${c.asset})` : null}
              onpointerdown={e => grab(e, c)} oncontextmenu={e => clipCtx(e, c)} ondblclick={() => showClip(c.id)}>
              {#if tr}<i class="tr" style:width="{Math.max(6, (tr.d / axis.span) * W)}px" title="in: {c.into}"></i>{/if}
              {#if w > 34}<span class="cl">{#if c.scene}<b>{c.scene}</b>{/if}{#if c.text}<b>T</b>{c.text.split("\n")[0]}{:else}{c.label || m?.name || ""}{/if}</span>{/if}
              {#each c.keys ?? [] as k}<i class="kf" style:left="{(k.at / axis.span) * W}px" title="Keyframe at {k.at.toFixed(2)} s"></i>{/each}
              {#if t.kind === "audio" && w > 20}<i class="gain" style:bottom="{lvl(c)}%" title="{dB(c.gain ?? 1)} dB: drag up or down" onpointerdown={e => level(e, c)}></i>{#if showDb?.id === c.id}<b class="db">{showDb.d > 0 ? "+" : ""}{showDb.d} dB</b>{/if}{/if}
              {#if c.move && w > 18}<i class="mv">{{ in: "+", out: "−", left: "←", right: "→", up: "↑", down: "↓" }[c.move] ?? ""}</i>{/if}
            </div>
          {/if}
        {/each}
        {#if t.id === scenesTrack()}
          {#each joins as c (c.id)}
            {@const jx = X(c.start)}
            {#if jx > -10 && jx < W + 10}<button class="join" class:set={!!c.into} style:left="{jx - 9}px" style:top={r.n > 1 ? r.h - r.h / r.n / 2 - 9 + "px" : null} title="Transition: {c.into || "cut"} (click to change)" onpointerdown={e => e.stopPropagation()} onclick={e => transMenu(e, c)}>{c.into ? "⋈" : "|"}</button>{/if}
          {/each}
        {/if}
      </div>
    {/each}
    {#if app.Q && (pull != null || endAt <= W + 30)}
      <div class="tlend" class:pulled={pull != null} style:left="{Math.min(W - 8, endAt)}px" title="The end of the video: drag it to make the video longer, or back" onpointerdown={stretch}>
        {#if pull != null}<span>{pull >= 0 ? "+" : ""}{pull} s</span>{/if}</div>
    {/if}
    {#if barAt}<ClipBar x={barAt.x} y={barAt.y} />{/if}
    {#if head >= 0 && head <= W}<i class="playhead" style:left="{head}px" style:top="{RULER}px"></i>{/if}
    {#if !tracks.length}<div class="lane hint" style:top="{RULER}px" style:height="{VH}px"><button class="tx" onclick={() => addTrack("video")}>Add a track</button></div>{/if}
  </div>
</div>
