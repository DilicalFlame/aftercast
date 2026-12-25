<script>
  // The program monitor: the timeline at the playhead, drawn live (pictures, their moves, the
  // transitions as near as a page can, overlays, and the sound clips heard), or the rendered
  // preview played in step with the edit. With nothing on the timeline of a voice recording:
  // an empty storyboard to start from.
  import { onMount } from "svelte";
  import { app, ui, audio, toEdit, clock, doing } from "./core.svelte.js";
  import { add, addFile, penDone, pathOf, reshape } from "./elements.svelte.js";
  import { tlx, setMode, laid, lanes, scenesTrack, trans, moved, media, planBoard, fill, preview, showClip, keyed, clipUrl, mixer, sync, choose, transform, place as placeAll, picked, trackOf, saveNow, trySeq } from "./seq.svelte.js";

  // base: the recording's own picture shows under it. live: always drawn, with no bar to change
  // that. view: the view it plays in.
  let { base = false, live = false, view = "edit" } = $props();
  let Q = $derived(app.Q), job = $derived(app.job);
  let clips = $derived(Q?.seq.clips ?? []);
  let scenes = $derived(Q?.board?.scenes ?? []);
  let te = $state(0); // the playhead, in seconds of the edit
  // The rendered preview only while it is the timeline as it stands: a change made since is
  // heard and seen live until it is rendered again.
  let rendered = $derived(!live && !!Q?.preview.at && !Q.preview.stale && tlx.mode !== "live" && !tlx.try);
  let busy = $derived(job?.running && ["assistant", "fill", "preview"].includes(job.kind) ? job : null);

  /* ---- what shows at the playhead ---- */
  let layers = $derived.by(() => {
    if (!Q || rendered) return [];
    const out = [], scene = scenesTrack();
    for (const t of [...Q.seq.tracks].reverse()) {
      if (t.kind !== "video" || t.off) continue;
      const list = laid(t.id), i = list.findIndex(x => te >= x.a && te < x.b);
      // What lies in front of the lowest lane, lane over lane.
      const front = lanes(t.id).filter(x => x.lane && te >= x.a && te < x.b).sort((p, r) => p.lane - r.lane)
        .map(x => ({ ...x, key: x.c.id, role: "in", q: 1, tr: null, scene: false, p: (te - x.a) / (x.b - x.a) }));
      if (i < 0) { out.push(...front); continue; }
      const cur = list[i], tr = t.id === scene ? trans(cur.c.into) : null, prev = i > 0 && list[i - 1].b >= cur.a - 0.05 ? list[i - 1] : null;
      const q = tr && prev && te < cur.a + tr.d ? (te - cur.a) / tr.d : 1;
      const tail = t.id === scene && list[i + 1] ? trans(list[i + 1].c.into)?.d ?? 0 : 0;
      if (q < 1) out.push({ ...prev, key: prev.c.id, role: "out", q, tr, scene: true, p: (te - prev.a) / (prev.b - prev.a + tr.d) });
      out.push({ ...cur, key: cur.c.id, role: "in", q, tr, scene: t.id === scene, p: (te - cur.a) / (cur.b - cur.a + tail) }, ...front);
    }
    return out;
  });
  // How a layer looks in the middle of a transition (q from 0 to 1).
  function look(l) {
    const c = l.c, m = moved(c.move, Math.max(0, Math.min(1, l.p)));
    let tx = "", op = 1, clip = "", blur = 0;
    const t = l.tr, q = l.q, inn = l.role === "in";
    if (t && q < 1) {
      const side = { left: [100, 0], right: [-100, 0], up: [0, 100], down: [0, -100] }[t.dir] ?? [100, 0];
      const k = inn ? 1 - q : -q;
      if (["whip", "push", "cover"].includes(t.kind) && (inn || t.kind !== "cover")) tx = `translate(${side[0] * k}%, ${side[1] * k}%)`;
      else if (t.kind === "reveal" && !inn) tx = `translate(${-side[0] * q}%, ${-side[1] * q}%)`;
      if (t.kind === "whip") blur = Math.sin(q * Math.PI) * 9;
      if (t.kind === "zoom") { tx = inn ? `scale(${1.6 - 0.6 * q})` : `scale(${1 + 0.6 * q})`; op = inn ? q : 1 - q; }
      if (["flash", "dip"].includes(t.kind)) op = inn ? +(q >= 0.5) : +(q < 0.5);
      if (["dissolve", "blur", "slice", "wipe"].includes(t.kind) && inn) { op = q; blur = t.kind === "blur" ? (1 - q) * 10 : 0; }
      if (t.kind === "iris" && inn) clip = `circle(${q * 75}% at 50% 50%)`;
    }
    if (!l.scene) { // an overlay: its fades, and its opacity at this key
      const a = l.a, b = l.b, fi = c.fade_in || 0, fo = c.fade_out || 0;
      op *= keyed(c, te - a).opacity * Math.min(1, fi ? (te - a) / fi : 1, fo ? (b - te) / fo : 1);
    }
    return { outer: `${tx}`, inner: m, op, clip, blur };
  }
  let flash = $derived.by(() => { // white or black over the frame, at the middle of a flash or a dip
    const l = layers.find(x => x.tr && x.q < 1 && ["flash", "dip"].includes(x.tr.kind));
    return l ? { c: l.tr.kind === "flash" ? "#fff" : "#000", a: 1 - Math.abs(2 * l.q - 1) } : null;
  });
  // Tilted in space, seen from as far as the renderer sees it (ac-render's `tilted`).
  const tiltOf = l => {
    const t = l.c.tilt; if (!t || !stage) return "";
    const p = l.c.place ?? [0, 0, 1, 1];
    const d = 1.6 * Math.max(p[2] * stage.clientWidth, (p[3] || p[2]) * stage.clientHeight);
    return ` perspective(${d}px) rotateX(${t[0]}deg) rotateY(${t[1]}deg)`;
  };
  const place = l => { // where a layer is, at its keys
    const c = l.c; if (!c.place && !c.keys?.length && !c.rotate) return "inset:0";
    const p = c.place ?? [0, 0, 1, 0], k = keyed(c, te - l.a), h = p[3] || (l.scene || c.rotate || c.tilt ? p[2] : 0);
    return `left:${k.x * 100}%;top:${k.y * 100}%;width:${p[2] * 100}%;${h ? `height:${h * 100}%` : ""}`;
  };
  // How it comes on and goes off, as the renderer moves it (see ac-render's `animated`).
  const ANIM = 0.45;
  function anim(l) {
    const c = l.c, out = { x: 0, y: 0, k: 1, op: 1 };
    if (l.scene || !(c.anim_in || c.anim_out) || !stage) return out;
    const d = Math.max(0.05, Math.min(ANIM, (l.b - l.a) / 2)), clamp = v => Math.max(0, Math.min(1, v));
    for (const [name, leaving] of [[c.anim_in, false], [c.anim_out, true]]) {
      if (!name) continue;
      const away = leaving ? clamp((te - (l.b - d)) / d) ** 2 : (1 - clamp((te - l.a) / d)) ** 2;
      const [dx, dy] = { "slide-up": [0, 0.18], "slide-down": [0, -0.18], "slide-left": [0.18, 0], "slide-right": [-0.18, 0] }[name] ?? [0, 0];
      const way = leaving ? -1 : 1;
      out.x += dx * way * away * stage.clientWidth; out.y += dy * way * away * stage.clientHeight;
      if (name === "zoom") out.k *= 1 - 0.4 * away;
      if (name === "pop") out.k *= 1 - 0.8 * away + 0.6 * away * (1 - away);
      if (!(leaving ? c.fade_out : c.fade_in)) out.op *= clamp((leaving ? l.b - te : te - l.a) / (ANIM * 0.7));
    }
    return out;
  }
  // The part of its source that shows, and its flips.
  const viewbox = c => (c.crop ? `inset(${c.crop[1] * 100}% ${(1 - c.crop[0] - c.crop[2]) * 100}% ${(1 - c.crop[1] - c.crop[3]) * 100}% ${c.crop[0] * 100}%)` : null);
  const flip = c => (c.flip_x || c.flip_y ? ` scale(${c.flip_x ? -1 : 1}, ${c.flip_y ? -1 : 1})` : "");

  // Its filters as CSS has them, the transition's blur with them.
  function filters(c, blur) {
    const g = c.grade ?? {}, out = [];
    if ((g.brightness ?? 1) !== 1) out.push(`brightness(${g.brightness})`);
    if ((g.contrast ?? 1) !== 1) out.push(`contrast(${g.contrast})`);
    if ((g.saturation ?? 1) !== 1) out.push(`saturate(${g.saturation})`);
    if (g.blur) out.push(`blur(${g.blur / 19.2}cqw)`);
    if (blur) out.push(`blur(${blur}px)`);
    return out.join(" ") || null;
  }

  /* ---- the canvas: the picture in hand is moved, sized and turned where it shows ---- */
  let guides = $state([[], []]); // the lines a move has caught on, across and down
  let box = $state(null); // the picture in hand, where it is drawn: fractions of the frame
  function measure() {
    const el = tlx.clip && !rendered ? stage?.querySelector(`[data-clip="${tlx.clip}"]`) : null;
    const now = el ? [el.offsetLeft / stage.clientWidth, el.offsetTop / stage.clientHeight, el.offsetWidth / stage.clientWidth, el.offsetHeight / stage.clientHeight] : null;
    if (String(now) !== String(box)) box = now;
  }
  let held = $derived(box && layers.find(l => l.c.id === tlx.clip && l.role === "in"));
  function grab(e, id, what) { // what: move, size or turn
    if (e.button || base) return;
    e.stopPropagation(); e.preventDefault();
    if (what === "move" && (e.shiftKey || e.ctrlKey || e.metaKey)) return choose(id, true); // one more in hand
    if (!picked().includes(id)) choose(id); else tlx.clip = id;
    const l = layers.find(x => x.c.id === id && x.role === "in"); if (!l || trackOf(l.c)?.lock) return;
    measure(); if (!box) return;
    // Its own numbers where it has them: measured ones are whole pixels and drift.
    const at = l.c.place || l.c.keys?.length ? keyed(l.c, te - l.a) : null;
    const x = at ? at.x : box[0], y = at ? at.y : box[1], w = l.c.place ? l.c.place[2] : box[2], h = l.c.place?.[3] || box[3];
    const f = stage.getBoundingClientRect(), turn = l.c.rotate || 0;
    const mx = f.left + (x + w / 2) * f.width, my = f.top + (y + h / 2) * f.height; // its middle
    const from = Math.hypot(e.clientX - mx, e.clientY - my), x0 = e.clientX, y0 = e.clientY;
    // What a move lines up with: the frame, and the other pictures that show.
    const own = new Set(picked()), boxes = [...stage.querySelectorAll("[data-clip]")].map(el => ({ id: el.dataset.clip, box: [el.offsetLeft / stage.clientWidth, el.offsetTop / stage.clientHeight, el.offsetWidth / stage.clientWidth, el.offsetHeight / stage.clientHeight] }));
    const others = boxes.filter(o => !own.has(o.id)), along = boxes.filter(o => own.has(o.id) && o.id !== id && !trackOf(layers.find(x => x.c.id === o.id)?.c)?.lock);
    const marks = axis => [0, 0.5, 1, ...others.flatMap(o => [o.box[axis], o.box[axis] + o.box[axis + 2] / 2, o.box[axis] + o.box[axis + 2]])];
    const near = (v, size, axis, off) => { // the nearest of its edges or middle to a mark
      let best = null;
      if (!off) for (const m of marks(axis)) for (const at of [0, 0.5, 1]) { const d = m - (v + size * at); if (Math.abs(d) < 0.01 && (!best || Math.abs(d) < Math.abs(best.d))) best = { d, m }; }
      if (best) guides[axis].push(best.m);
      return v + (best?.d ?? 0);
    };
    let moved = false;
    const move = ev => {
      if (!moved && Math.hypot(ev.clientX - x0, ev.clientY - y0) < 3) return;
      moved = true;
      let p = [x, y, w, h], r = turn;
      if (what === "move") {
        guides = [[], []];
        const nx = near(x + (ev.clientX - x0) / f.width, w, 0, ev.altKey), ny = near(y + (ev.clientY - y0) / f.height, h, 1, ev.altKey);
        p = [nx, ny, w, h];
        if (along.length) return placeAll([{ id, box: p }, ...along.map(o => ({ id: o.id, box: [o.box[0] + nx - x, o.box[1] + ny - y, o.box[2], o.box[3]] }))], trySeq);
      } else if (what === "turn") {
        r = (Math.atan2(ev.clientY - my, ev.clientX - mx) * 180) / Math.PI - 90; // the handle is under it
        r = ((r + 540) % 360) - 180;
        if (!ev.altKey && Math.abs(r - Math.round(r / 15) * 15) < 3) r = Math.round(r / 15) * 15;
      } else { // about its middle: in its shape, or freely with Shift
        let nw, nh;
        if (ev.shiftKey) {
          const a = (-turn * Math.PI) / 180, dx = ev.clientX - mx, dy = ev.clientY - my;
          nw = (2 * Math.abs(dx * Math.cos(a) - dy * Math.sin(a))) / f.width; nh = (2 * Math.abs(dx * Math.sin(a) + dy * Math.cos(a))) / f.height;
        } else { const k = Math.hypot(ev.clientX - mx, ev.clientY - my) / Math.max(1, from); nw = w * k; nh = h * k; }
        nw = Math.max(0.03, nw); nh = Math.max(0.03, nh);
        p = [x + (w - nw) / 2, y + (h - nh) / 2, nw, nh];
      }
      transform(id, p, r, trySeq);
    };
    const up = () => { removeEventListener("pointermove", move); guides = [[], []]; if (moved) saveNow(); else if (what === "move") choose(id); };
    addEventListener("pointermove", move); addEventListener("pointerup", up, { once: true });
  }

  /* ---- a drawn outline's points, moved and bent afterwards ---- */
  let bent = $state(null); // { id, nodes } while one is dragged
  const nodesOf = c => (bent?.id === c.id ? bent.nodes : c.style.pen.nodes);
  // `what`: "p" the point, "a" or "b" one of its handles. Ctrl on the point pulls both
  // handles out of it, a Ctrl click makes it a corner again; Alt moves one handle alone.
  function nodeGrab(e, c, i, what) {
    if (e.button) return;
    e.stopPropagation(); e.preventDefault();
    const el = e.currentTarget.closest(".handles"), { w, h } = c.style.drawing, x0 = e.clientX, y0 = e.clientY;
    const turn = (-(c.rotate ?? 0) * Math.PI) / 180, from = c.style.pen.nodes, bend = e.ctrlKey || e.metaKey;
    let moved = false;
    const move = ev => {
      const sx = ev.clientX - x0, sy = ev.clientY - y0;
      if (!moved && Math.hypot(sx, sy) < 3) return;
      moved = true;
      const dx = ((sx * Math.cos(turn) - sy * Math.sin(turn)) * w) / el.offsetWidth * (c.flip_x ? -1 : 1);
      const dy = ((sx * Math.sin(turn) + sy * Math.cos(turn)) * h) / el.offsetHeight * (c.flip_y ? -1 : 1);
      const nodes = from.map(n => ({ ...n })), n = nodes[i];
      if (what === "p" && bend) { n.b = [dx, dy]; n.a = [-dx, -dy]; }
      else if (what === "p") n.p = [n.p[0] + dx, n.p[1] + dy];
      else {
        n[what] = [n[what][0] + dx, n[what][1] + dy];
        const other = what === "a" ? "b" : "a";
        if (!ev.altKey && n[other]) n[other] = [-n[what][0], -n[what][1]];
      }
      bent = { id: c.id, nodes };
    };
    addEventListener("pointermove", move);
    addEventListener("pointerup", async () => {
      removeEventListener("pointermove", move);
      if (bent) await reshape(c.id, bent.nodes);
      else if (bend && what === "p" && (from[i].a || from[i].b)) await reshape(c.id, from.map((n, j) => (j === i ? { p: n.p } : n)));
      bent = null;
    }, { once: true });
  }

  /* ---- the pen: an outline drawn point by point on the canvas ---- */
  let pointer = $state(null);
  const spot = e => { const r = stage.getBoundingClientRect(); return [(e.clientX - r.left) / r.width, (e.clientY - r.top) / r.height]; };
  function finishPen(closed) { const p = ui.pen; ui.pen = null; if (p) penDone(p.points, { closed, smooth: p.smooth }); }
  function penPoint(e) {
    e.stopPropagation(); e.preventDefault();
    const [x, y] = spot(e), first = ui.pen.points[0], r = stage.getBoundingClientRect();
    if (ui.pen.points.length > 2 && Math.hypot((x - first[0]) * r.width, (y - first[1]) * r.height) < 10) return finishPen(true);
    ui.pen.points.push([x, y]);
  }
  function penKey(e) {
    if (!ui.pen || view !== ui.view) return;
    if (e.key === "Escape") ui.pen = null; else if (e.key === "Enter") finishPen(false); else return;
    e.preventDefault(); e.stopImmediatePropagation();
  }

  // A press on the canvas or around it, off every element, lets go of what is in hand. The
  // panels and the timeline work on it, so a press there keeps it.
  function letDrop(e) {
    if (!e.button && e.target.closest(".cfit, .monitor") && !e.target.closest("[data-clip], .handles, .pen, .zoombar")) choose(null);
  }

  // What is dragged from the side panel, or picture files, put where they are let go.
  function drop(e) {
    if (base || rendered) return;
    e.preventDefault();
    const r = stage.getBoundingClientRect(), where = { point: [(e.clientX - r.left) / r.width, (e.clientY - r.top) / r.height] };
    const it = e.dataTransfer.getData("application/x-element");
    if (it) add(JSON.parse(it), where);
    else for (const f of e.dataTransfer.files) if (f.type.startsWith("image/")) addFile(f, where);
  }

  /* ---- keeping videos and sounds in step with the playhead ---- */
  let stage = $state(), pv = $state();
  const sounds = mixer();
  onMount(() => {
    let id; const loop = () => { id = requestAnimationFrame(loop); step(); };
    loop();
    return () => { cancelAnimationFrame(id); sounds.close(); };
  });
  function step() {
    const now = toEdit(audio.currentTime), playing = !audio.paused && ui.view === view;
    const vol = rendered ? 1 : Math.min(1, Q?.seq.voice ?? 1); if (ui.view === view && Math.abs(audio.volume - vol) > 0.001) audio.volume = vol;
    if (Math.abs(now - te) > 0.001) te = now;
    if (rendered && pv) sync(pv, now, playing);
    measure();
    for (const v of stage?.querySelectorAll("video[data-at]") ?? []) sync(v, +v.dataset.from + (now - +v.dataset.at), playing);
    sounds.play(audio.currentTime, playing, !rendered);
  }
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<svelte:window onkeydowncapture={penKey} onpointerdown={letDrop} />
<div class="stage" class:base bind:this={stage} ondragover={e => e.preventDefault()} ondrop={drop}>
  {#if rendered}
    <video class="pv" bind:this={pv} src="/media/preview?v={Q.preview.at}" muted preload="auto" disablepictureinpicture></video>
  {:else}
    <div class="pictures">
    {#each layers as l (l.key + l.role)}
      {@const s = look(l)}
      {@const an = anim(l)}
      {@const tried = tlx.try?.id === l.c.id ? tlx.try.asset : null}
      {@const m = tried ? { kind: tried.kind, from: tried.start || 0, found: true } : media(l.c)}
      {@const src = tried ? `/asset/file/${tried.id}` : clipUrl(l.c)}
      <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
      <div class="layer" data-clip={l.role === "in" ? l.c.id : null} onpointerdown={e => grab(e, l.c.id, "move")} class:over={!l.scene} class:boxed={!!l.c.place?.[3]} class:text={!!l.c.text && !l.c.file} class:passive={l.c.style?.kind === "overlay"} style={place(l)} style:rotate={l.c.rotate ? l.c.rotate + "deg" : null} style:transform={s.outer + tiltOf(l)} style:opacity={s.op * an.op} style:translate={an.x || an.y ? `${an.x}px ${an.y}px` : null} style:scale={an.k === 1 ? null : an.k} style:clip-path={s.clip || null} style:filter={filters(l.c, s.blur)} ondblclick={() => showClip(l.c.id)}>
        {#if l.c.fit === "contain" && m?.kind !== "audio"}<img class="bg" src={tried ? `/asset/thumb/${tried.id}` : src} alt="" />{/if}
        {#if l.c.text && !l.c.file}
          <div class="title">{#each l.c.text.trim().split("\n") as line}<p>{line}</p>{/each}</div>
        {:else if m?.kind === "video"}
          <video {src} data-at={l.a} data-from={(m.from || 0) + (tried ? 0 : l.c.from || 0)} muted preload="auto" style:transform={s.inner + flip(l.c)} style:object-view-box={viewbox(l.c)} class:whole={l.c.fit === "contain"} disablepictureinpicture></video>
        {:else if m}
          <img {src} alt="" style:transform={s.inner + flip(l.c)} style:object-view-box={viewbox(l.c)} class:whole={l.c.fit === "contain" || !l.scene} />
        {/if}
      </div>
    {/each}
    {#if flash}<div class="flash" style:background={flash.c} style:opacity={flash.a}></div>{/if}
    </div>
    {#if ui.pen && live}
      <!-- svelte-ignore a11y_no_static_element_interactions -->
      <div class="pen" onpointerdown={penPoint} onpointermove={e => (pointer = spot(e))}>
        <svg viewBox="0 0 1 1" preserveAspectRatio="none"><polyline points={[...ui.pen.points, ...(pointer ? [pointer] : [])].join(" ")} /></svg>
        {#each ui.pen.points as [x, y], i}<i class:first={!i} style:left="{x * 100}%" style:top="{y * 100}%"></i>{/each}
      </div>
    {/if}
    {#each guides[0] as g}<i class="guide v" style:left="{g * 100}%"></i>{/each}
    {#each guides[1] as g}<i class="guide h" style:top="{g * 100}%"></i>{/each}
    {#each tlx.sel.length > 1 && !base ? layers.filter(l => l.role === "in" && l.c.id !== tlx.clip && tlx.sel.includes(l.c.id)) : [] as l (l.c.id)}
      <div class="handles also" style={place(l)} style:rotate="{l.c.rotate || 0}deg"></div>
    {/each}
    {#if held && !base}
      <!-- svelte-ignore a11y_no_static_element_interactions -->
      <div class="handles" style:left="{box[0] * 100}%" style:top="{box[1] * 100}%" style:width="{box[2] * 100}%" style:height="{box[3] * 100}%" style:rotate="{held.c.rotate || 0}deg">
        {#each ["nw", "ne", "sw", "se"] as k}<i class={k} title="Drag to size it (Shift: any shape)" onpointerdown={e => grab(e, held.c.id, "size")}></i>{/each}
        <i class="turn" title="Drag to turn it (Alt: no snapping)" onpointerdown={e => grab(e, held.c.id, "turn")}></i>
        {#if held.c.style?.pen}
          {@const c = held.c}
          {@const d = c.style.drawing}
          {@const nodes = nodesOf(c)}
          {@const pc = (q, v) => `left:${((q[0] + (v?.[0] ?? 0)) / d.w) * 100}%;top:${((q[1] + (v?.[1] ?? 0)) / d.h) * 100}%`}
          <svg class="outline" viewBox="0 0 {d.w} {d.h}" preserveAspectRatio="none">
            <path d={pathOf(nodes, c.style.pen.closed)} />
            {#each nodes as n}{#each [n.a, n.b].filter(Boolean) as v}<line x1={n.p[0]} y1={n.p[1]} x2={n.p[0] + v[0]} y2={n.p[1] + v[1]} />{/each}{/each}
          </svg>
          {#each nodes as n, k}
            {#each ["a", "b"] as side}{#if n[side]}<b class="ctl" style={pc(n.p, n[side])} title="Drag to curve (Alt: this side alone)" onpointerdown={e => nodeGrab(e, c, k, side)}></b>{/if}{/each}
            <b class="node" style={pc(n.p)} title="Drag to move; Ctrl drag to curve; Ctrl click for a corner" onpointerdown={e => nodeGrab(e, c, k, "p")}></b>
          {/each}
        {/if}
      </div>
    {/if}
  {/if}
  {#if !clips.length && !base}
    <div class="board0">
      <div class="frames" aria-hidden="true">{#each Array(6) as _, i}<i class:on={scenes.length > i}></i>{/each}</div>
      {#if busy}
        <p>{busy.kind === "assistant" ? "Claude is planning the storyboard" : busy.kind === "fill" ? doing(busy) : "Rendering the preview"}</p>
      {:else if scenes.length}
        <button class="btn primary" onclick={() => fill()}>Find pictures for {scenes.length} scenes</button>
        <button class="tx" onclick={planBoard}>Plan again</button>
      {:else}
        <button class="btn primary" title="Claude plans a scene for every thought, with transitions, sounds and music, and lays them on the timeline" onclick={planBoard}>Plan the storyboard</button>
      {/if}
    </div>
  {/if}
</div>
{#if !live}<div class="stagebar">
  <div class="seg" aria-label="What the monitor shows">
    <button aria-pressed={!rendered} title="Drawn live from the timeline as you edit" onclick={() => setMode("live")}>Live</button>
    <button aria-pressed={rendered} disabled={!Q?.preview.at} title={!Q?.preview.at ? "Render a preview first" : Q.preview.stale ? "The preview is older than the timeline: click to render it again" : "The rendered preview"} onclick={() => { setMode("rendered"); if (Q.preview.stale && !job?.running) preview(); }}>Rendered{#if Q?.preview.stale && Q?.preview.at}<i class="dot"></i>{/if}</button>
  </div>
  <span class="grow"></span>
  {#if clips.length}
    <button class="tx" disabled={job?.running} title="Render the timeline small and quick, to watch it as it will be" onclick={preview}>{Q?.preview.at ? "Render again" : "Render preview"}</button>
  {/if}
</div>
{/if}
