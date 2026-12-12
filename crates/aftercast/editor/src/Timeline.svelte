<script>
  // The timeline: one ruler and playhead over every track. Video tracks above the voice
  // (the waveform, with its own tools), sound tracks under it. Clips are dragged to move
  // (across tracks of their kind too), their ends to trim; they snap to the playhead, to
  // lines and to each other (Alt: they do not).
  import { onMount } from "svelte";
  import { app, ui, nr, tl, audio, ax, un, seekTo, clock, toEdit } from "./core.svelte.js";
  import { menu } from "./pop.js";
  import { tlx, setHeight, clipsOn, trackOf, media, scenesTrack, copy, trans, clipMenu, laneMenu, setTrack, showClip, addTrack, pick, addClip, settle, picked, choose } from "./seq.svelte.js";
  import { RULER } from "./wave.js";
  import { saveSeq } from "./core.svelte.js";

  let { detail = $bindable() } = $props();
  const VH = 46, AH = 32, WORDS = 18;
  let W = $state(0), body = $state();
  // The axis as the waveform has it, followed every frame (it scrolls and zooms by itself).
  let axis = $state({ start: 0, span: 30, rev: 0, orig: false });
  onMount(() => {
    let id; const loop = () => {
      id = requestAnimationFrame(loop);
      if (tl.start !== axis.start || tl.span !== axis.span || nr.rev !== axis.rev || ui.original !== axis.orig) axis = { start: tl.start, span: tl.span, rev: nr.rev, orig: ui.original };
    }; loop();
    return () => cancelAnimationFrame(id);
  });
  const X = s => ((ax(s) - axis.start) / axis.span) * W; // a second of the recording, in pixels from the left
  const s0c = id => app.Q.seq.clips.find(x => x.id === id);

  let tracks = $derived(app.Q?.seq.tracks ?? []);
  let vids = $derived(tracks.filter(t => t.kind === "video")), auds = $derived(tracks.filter(t => t.kind === "audio"));
  let H = $derived(tlx.height);
  let rows = $derived.by(() => { // every row's place: video tracks, the voice, sound tracks
    const fixed = RULER + vids.length * VH + auds.length * AH, voice = Math.max(64, H - fixed);
    let y = RULER; const out = [];
    for (const t of vids) { out.push({ t, top: y, h: VH }); y += VH; }
    out.push({ voice: true, top: y, h: voice }); y += voice;
    for (const t of auds) { out.push({ t, top: y, h: AH }); y += AH; }
    return out;
  });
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
      const top = Math.max(0, ax(0)), end = ax(app.P.duration);
      if (what === "move") {
        // The start or the end, whichever is nearer something to snap to.
        let a = a0 + dt; const da = snap(a, ev) - a, db = snap(b0 + dt, ev) - (b0 + dt);
        a += da && (!db || Math.abs(da) <= Math.abs(db)) ? da : db;
        a = Math.max(top, Math.min(end - (b0 - a0), a));
        x.start = +un(a).toFixed(3); x.end = +un(a + (b0 - a0)).toFixed(3);
        // The others picked go as far; one clip alone may go across tracks of its kind.
        for (const id of group) {
          const g0 = s0.clips.find(y => y.id === id), g = s.clips.find(y => y.id === id), d = a - a0;
          g.start = +un(Math.max(top, ax(g0.start) + d)).toFixed(3); g.end = +un(Math.min(end, ax(g0.end) + d)).toFixed(3);
        }
        const y = ev.clientY - body.getBoundingClientRect().top, row = rows.find(r => r.t && y >= r.top && y < r.top + r.h);
        if (!group.length && row && row.t.kind === kind && !row.t.lock) x.track = row.t.id;
      } else if (what === "start") {
        const a = Math.max(top, Math.min(b0 - 0.1, snap(a0 + dt, ev)));
        x.start = +un(a).toFixed(3);
        const k = media(c0)?.kind; if (k === "video" || k === "audio") x.from = +Math.max(0, (c0.from || 0) + (a - a0)).toFixed(3);
      } else {
        const b = Math.min(end, Math.max(a0 + 0.1, snap(b0 + dt, ev)));
        x.end = +un(b).toFixed(3);
      }
      app.Q = { ...app.Q, seq: s };
    };
    const up = () => { removeEventListener("pointermove", move); held = null; if (moved) { const s = JSON.parse(JSON.stringify(app.Q.seq)); saveSeq(group.length ? s : settle(s, c.id)); } };
    addEventListener("pointermove", move); addEventListener("pointerup", up, { once: true });
  }
  function lane(e, t) { // a click on a track's empty place: the playhead goes there
    if (e.button || e.target !== e.currentTarget) return;
    choose(null);
    const r = body.getBoundingClientRect(); seekTo(un(axis.start + ((e.clientX - r.left) / W) * axis.span));
  }
  const at = e => { const r = body.getBoundingClientRect(); return un(axis.start + ((e.clientX - r.left) / W) * axis.span); };
  function laneCtx(e, t) { e.preventDefault(); e.stopPropagation(); if (e.target.closest(".clip")) return; menu(e, laneMenu(e, t.id, at(e))); }
  function clipCtx(e, c) { e.preventDefault(); e.stopPropagation(); menu(e, clipMenu(e, c)); }
  function headCtx(e, t) { e.preventDefault(); e.stopPropagation(); menu(e, laneMenu(e, t.id, audio.currentTime)); }

  /* ---- resizing the timeline ---- */
  function resize(e) {
    const y0 = e.clientY, h0 = tlx.height;
    const move = ev => setHeight(h0 - (ev.clientY - y0));
    addEventListener("pointermove", move); addEventListener("pointerup", () => removeEventListener("pointermove", move), { once: true });
  }
  const name = t => (t.kind === "video" ? "V" : "A") + (t.kind === "video" ? vids.length - vids.indexOf(t) : auds.indexOf(t) + 2);
  const mk = c => media(c);
  const tip = c => `${c.label || mk(c)?.name || c.id}\n${clock(toEdit(c.start))} to ${clock(toEdit(c.end))}${c.into ? "\nin: " + c.into : ""}${c.move ? "\nmoves " + c.move : ""}`;
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div class="tl" style:height="{H}px">
  <div class="tlgrip" title="Drag to resize the timeline" onpointerdown={resize}></div>
  <div class="heads">
    <div class="rulerhead" style:height="{RULER}px"></div>
    {#each rows as r (r.t?.id ?? "voice")}
      {#if r.voice}
        <div class="head voice" style:height="{r.h}px"><b>A1</b><span>Voice</span></div>
      {:else}
        <div class="head" class:off={r.t.off} style:height="{r.h}px" oncontextmenu={e => headCtx(e, r.t)}>
          <b>{name(r.t)}</b><span>{r.t.name}</span>
          <button class="ic" aria-pressed={!r.t.off} title={r.t.kind === "audio" ? (r.t.off ? "Unmute" : "Mute") : r.t.off ? "Show" : "Hide"} onclick={() => setTrack(r.t.id, { off: !r.t.off })}>{r.t.kind === "audio" ? (r.t.off ? "M" : "♪") : r.t.off ? "○" : "◉"}</button>
          <button class="ic" aria-pressed={!!r.t.lock} title={r.t.lock ? "Unlock" : "Lock"} onclick={() => setTrack(r.t.id, { lock: !r.t.lock })}>{r.t.lock ? "■" : "□"}</button>
        </div>
      {/if}
    {/each}
  </div>
  <div class="tlbody" bind:this={body} bind:clientWidth={W}>
    <canvas id="detail" aria-label="Waveform. Drag to select, the wheel scrolls it, Ctrl and the wheel zoom." bind:this={detail}></canvas>
    {#each rows.filter(r => r.t) as r (r.t.id)}
      {@const t = r.t}
      <div class="lane" class:off={t.off} class:audio={t.kind === "audio"} class:scenes={t.id === scenesTrack()} data-track={t.id} style:top="{r.top}px" style:height="{r.h}px"
        onpointerdown={e => lane(e, t)} oncontextmenu={e => laneCtx(e, t)} ondblclick={e => { if (e.target === e.currentTarget) { const s = at(e); pick(e, t.kind === "audio", a => addClip(t.id, s, a)); } }}>
        {#each clipsOn(t.id) as c (c.id)}
          {@const x = X(c.start)}
          {@const w = X(c.end) - x}
          {#if x + w > -40 && x < W + 40 && w > 0}
            {@const m = mk(c)}
            {@const tr = t.id === scenesTrack() ? trans(c.into) : null}
            <div class="clip" class:on={picked().includes(c.id)} class:title={!!c.text} class:held={held?.id === c.id} class:lost={m && !m.found} class:sound={t.kind === "audio"}
              style:left="{x}px" style:width="{Math.max(2, w)}px" title={tip(c)}
              style:background-image={t.kind === "video" && c.asset && m?.thumb ? `url(/asset/thumb/${c.asset})` : null}
              onpointerdown={e => grab(e, c)} oncontextmenu={e => clipCtx(e, c)} ondblclick={() => showClip(c.id)}>
              {#if tr}<i class="tr" style:width="{Math.max(6, (tr.d / axis.span) * W)}px" title="in: {c.into}"></i>{/if}
              {#if w > 34}<span class="cl">{#if c.scene}<b>{c.scene}</b>{/if}{#if c.text}<b>T</b>{c.text.split("\n")[0]}{:else}{c.label || m?.name || ""}{/if}</span>{/if}
              {#each c.keys ?? [] as k}<i class="kf" style:left="{(k.at / axis.span) * W}px" title="Keyframe at {k.at.toFixed(2)} s"></i>{/each}
              {#if t.kind === "audio" && w > 20}<i class="gain" style:bottom="{Math.min(1, (c.gain ?? 1)) * 70 + 10}%"></i>{/if}
              {#if c.move && w > 18}<i class="mv">{{ in: "+", out: "−", left: "←", right: "→", up: "↑", down: "↓" }[c.move] ?? ""}</i>{/if}
            </div>
          {/if}
        {/each}
      </div>
    {/each}
    {#if !tracks.length}<div class="lane hint" style:top="{RULER}px" style:height="{VH}px"><button class="tx" onclick={() => addTrack("video")}>Add a track</button></div>{/if}
  </div>
</div>
