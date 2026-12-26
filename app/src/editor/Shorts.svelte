<script>
  // Shorts, clips and topic videos cut from the whole one. Each is a title and stretches of
  // the recording in order; it plays here straight from the recording, as it will be
  // exported, and is exported on its own or with the rest.
  import { onMount, untrack } from "svelte";
  import { app, ui, nr, C, audio, clock, api, fail, toast, start, change, sendAsk, askBusy, loadVideos, keepVideo, wantPicture, short, canAsk, typingIn, letGo, seekTo, saveSeq, stop, exporting, stepBack, show } from "./core.svelte.js";
  import { copy as seqCopy, preview, mixer } from "./seq.svelte.js";
  import { lim, r3, pts, withPts, view, moving, shaped, paintUp } from "./layers.js";
  import { fonts, loadFonts } from "./elements.svelte.js";
  import { fit, loudest } from "./wave.js";
  import { menu } from "../ui/Menu.svelte";
  import Icon from "../ui/Icon.svelte";
  import Full, { fillScreen } from "../ui/Full.svelte";
  import { innerWidth, innerHeight } from "svelte/reactivity/window";
  import { sized } from "../ui/sized.svelte.js";
  import Edge from "../ui/Edge.svelte";
  import Choose from "../ui/Choose.svelte";
  import Switch from "../ui/Switch.svelte";
  import Slide from "../ui/Slide.svelte";
  import Animator from "./Animator.svelte";
  import Burn from "./Burn.svelte";
  import Chat from "./Chat.svelte";
  import Join from "./Join.svelte";
  import Side from "../ui/Side.svelte";

  // The frames a video can be made in.
  const SIZES = [["1920x1080", "1920 by 1080"], ["1280x720", "1280 by 720"], ["3840x2160", "3840 by 2160"], ["1080x1920", "1080 by 1920"], ["1080x1080", "1080 by 1080"], ["1080x1350", "1080 by 1350"]];
  const setSeq = patch => saveSeq({ ...seqCopy(), ...patch });
  const KINDS = [["short", "Shorts"], ["clip", "Clips"], ["topic", "Topics"]];
  const STATE = { new: ["dim", "Not exported"], changed: ["next", "Changed"], exported: ["done", "Exported"] };
  // The widths of the sides and the height of what is under the player, dragged.
  let wide = $derived(innerWidth.current ?? 1440);
  const sideW = sized("shorts.side", 360, 300, () => Math.min(560, wide - 830));
  const listW = sized("shorts.list", () => (wide > 1240 ? 372 : 260), 220, () => Math.min(560, wide - 608 - sideW.now));
  const low = sized("shorts.low", 288, 180, () => (innerHeight.current ?? 778) - 290);
  let V = $derived(app.V), P = $derived(app.P), busy = $derived(!!app.job?.running);
  // An export of videos: more can be added while it runs, several are made at once.
  let batching = $derived(!!app.job?.running && app.job.kind === "videos");
  let batch = $derived(app.job?.kind === "videos" ? app.job.batch ?? [] : []);
  const inBatch = id => (batching ? batch.find(e => e.id === id && ["waiting", "preparing", "making"].includes(e.state)) : undefined);
  const EXPORT_STATES = { waiting: "Waiting", done: "Done", failed: "Failed", stopped: "Stopped" };
  const progress = e => (e.state === "making" ? "Exporting " : e.state === "preparing" ? "Preparing " : "") + (["making", "preparing"].includes(e.state) ? Math.round(e.fraction * 100) + "%" : EXPORT_STATES[e.state]);
  let items = $derived((V?.items ?? []).filter(x => x.item.kind !== "full")); // the whole one has a page of its own
  // What the list shows: the kinds and the states ticked in the filter; none ticked, all.
  const FILTERS = [["kind", KINDS], ["state", [["new", "Not exported"], ["changed", "Changed"], ["exported", "Exported"]]]];
  let only = $state(JSON.parse(localStorage.getItem("vfilter") || "[]"));
  let shown = $derived(items.filter(x => FILTERS.every(([key, list]) => {
    const on = list.filter(([k]) => only.includes(k)).map(([k]) => k);
    return !on.length || on.includes(key === "kind" ? x.item.kind : x.state);
  })));
  const filterMenu = e => menu(e, FILTERS.flatMap(([, list], i) => [...(i ? [null] : []), ...list.map(([k, name]) => [name, () => { only = only.includes(k) ? only.filter(x => x !== k) : [...only, k]; localStorage.setItem("vfilter", JSON.stringify(only)); }, { on: only.includes(k) }])]), { under: e.currentTarget });
  let sel = $derived(items.find(x => x.item.id === ui.video) ?? null);
  $effect(() => { if (!sel && items.length) ui.video = items[0].item.id; });
  $effect(() => { if (V?.ready && !items.length && ui.video !== "full") ui.video = "full"; });
  // While the video is being made an export can be asked for: it runs when that ends.
  let remaking = $derived(!!app.job?.running && ["video", "preview"].includes(app.job.kind));
  let todo = $derived(items.filter(x => x.state !== "exported" && !x.errors.length && !inBatch(x.item.id)));
  const stand = x => (x.errors.length ? ["red", "Cannot export"] : STATE[x.state]);
  const version = x => encodeURIComponent(x.item.slug + x.length + x.state);

  /* ---- the player: the recording, played through the video's stretches ---- */
  const about = () => (sel ? { id: sel.item.id, at: +pos.toFixed(1), source: +source.toFixed(2), layer: layers?.[ly]?.name || undefined } : null); // for Claude: what is open here
  let round = $state(false); // at its end the video plays again
  let sv = $state(), scrub = $state(false); // the small copy of the picture, and whether it shows
  let vids = $state([]), front = $state(0), free = $state(false), playing = $state(false), pos = $state(0), source = $state(0);
  let vid = $derived(vids[front]);
  const DOCK = [["timeline", "Timeline"], ["stretches", "Stretches"], ["animate", "Movement"], ["transcript", "Words"]];
  let mid = $state(DOCK.some(([k]) => k === localStorage.getItem("vdock")) ? localStorage.getItem("vdock") : "timeline"); // what the panel below shows
  let bottom = $derived(mid === "animate" && !(up && !up.fit) ? "timeline" : mid);
  const dock = k => { mid = k; localStorage.setItem("vdock", k); if (k === "animate" && free) seekItem(pos); };
  let at = 0, cur = $state(0); // the stretch that plays, and the same for what draws from it
  const cuts = () => sel?.cuts ?? [];
  const span = c => (c.end - c.start) / c.speed;
  const before = i => cuts().slice(0, i).reduce((s, c) => s + span(c), 0);
  function seekItem(x) { // a second of the video: where that is in the recording
    const cs = cuts(); if (!cs.length) return;
    let left = Math.max(0, x);
    for (let i = 0; i < cs.length; i++) {
      if (left < span(cs[i]) - 0.001 || i === cs.length - 1) { at = i; free = false; vid.currentTime = cs[i].start + Math.min(left, span(cs[i])) * cs[i].speed; return; }
      left -= span(cs[i]);
    }
  }
  function seekSource(t) { free = true; vid.currentTime = t; } // anywhere in the recording, to look for a start or an end
  let stopAt = null; // [stretch, time]: where the hearing of a join ends
  let loopAt = null; // [from, to, raw]: a part of the recording marked in a join, played round; raw: all of it is cut, so it is heard as it is
  function toggle() {
    stopAt = null;
    if (!vid.paused) return vid.pause();
    if (loopAt) { loopFrom(); return vid.play(); }
    if (free && cuts().length) seekItem(pos);
    vid.play();
  }
  // A stopped video takes a moment to start, and that is heard at a cut. So a second video
  // behind the first is already running, muted, up to the next stretch: at the cut they
  // change places.
  const LEAD = 0.5; // seconds it runs before the cut
  const waits = () => vids[front ^ 1];
  let rolling = null, lag = 0; // the start it runs up to; how far behind it tends to arrive
  // The sound is what Audio plays, sent to each stretch as Audio sends its player, with the
  // timeline's sounds beside it: the made picture's own sound is re-timed round the cuts and
  // hiccups there, and the two pictures changing places arrive only about on time.
  let snd = $state();
  const sounds = mixer();
  // While it plays the sound leads and is never pulled back (words would be heard twice): a
  // picture that is behind after a jump runs faster until it is level.
  let pace = 1;
  function hear() {
    if (!snd || !vid) return;
    const t = vid.currentTime;
    snd.muted = !free && (cuts()[at]?.speed > 4 || P.muted.some(r => t >= r[0] && t < r[1])); // as exported
    snd.volume = Math.min(1, app.Q?.seq.voice ?? 1);
    const speed = free ? 1 : Math.min(16, cuts()[at]?.speed ?? 1);
    if (snd.playbackRate !== speed) snd.playbackRate = speed;
    pace = 1;
    if (vid.paused) {
      if (!snd.paused) snd.pause();
      if (!snd.seeking && Math.abs(snd.currentTime - t) > 0.05) snd.currentTime = t;
    } else if (snd.paused) { snd.currentTime = t; snd.play().catch(() => {}); }
    else if (!vid.seeking && !snd.seeking) {
      const behind = snd.currentTime - t;
      if (Math.abs(behind) > 1.5) vid.currentTime = snd.currentTime;
      else if (Math.abs(behind) > 0.08) pace = behind > 0 ? 1.5 : 0.7;
    }
    sounds.play(snd.currentTime, !snd.paused, !free);
  }
  function seeked() { // a seek by hand; the one at a cut has sent the sound there already
    if (snd && Math.abs(snd.currentTime - vid.currentTime) > 0.15) snd.currentTime = vid.currentTime;
  }
  function jump(t) {
    if (Math.abs(vid.currentTime - t) < 0.05) return; // one stretch follows on the other
    const next = waits();
    if (next && rolling === t && !next.paused && !next.seeking && Math.abs(next.currentTime - t) < 0.3) {
      lag = lim(lag + (t - next.currentTime) / 2, -0.2, 0.3);
      const old = vid; front ^= 1; old.pause();
    } else vid.currentTime = t;
    if (snd) snd.currentTime = t;
    rolling = null;
  }
  function ready() {
    const cs = cuts(), c = cs[at], after = cs[at + 1] ?? (round ? cs[0] : null), next = waits();
    if (!next) return;
    const rate = Math.min(16, after?.speed ?? 1), lead = c ? Math.min(LEAD, span(c)) : 0;
    const near = !free && !!after && !!c && !vid.paused && Math.abs(after.start - c.end) >= 0.05 && (c.end - vid.currentTime) / c.speed <= lead;
    if (!near || (rolling != null && rolling !== after.start)) { if (!next.paused) next.pause(); rolling = null; }
    if (free || !after || rolling != null || next.readyState < 1 || next.seeking) return;
    const park = Math.max(0, after.start - (lead - lag) * rate);
    if (near) { if (Math.abs(next.currentTime - park) < 0.1) { next.muted = true; next.playbackRate = rate; next.play().catch(() => {}); rolling = after.start; } }
    else if (Math.abs(next.currentTime - park) >= 0.05) next.currentTime = park;
  }
  function frame() {
    hear();
    if (!vid) return;
    if (cur !== at) cur = at;
    // While the picture is still finding a place, its small copy shows it: that one is there at once.
    const lag = !!sv && sv.readyState >= 1 && vid.seeking;
    if (lag && !sv.seeking && Math.abs(sv.currentTime - vid.currentTime) > 0.04) sv.currentTime = vid.currentTime;
    if (scrub !== lag) scrub = lag;
    paint(); ready();
    const cs = cuts(), t = vid.currentTime; source = t; playing = !vid.paused;
    if (free || !cs.length) {
      if (vid.playbackRate !== pace) vid.playbackRate = pace;
      if (loopAt && !vid.paused && !vid.seeking && t >= loopAt[1]) vid.currentTime = loopAt[0];
      return;
    }
    at = Math.min(at, cs.length - 1); let c = cs[at];
    if (loopAt && !vid.paused && !vid.seeking) { // round the marked part, as the video plays it: past its end, or past the last of it that is kept
      const next = cs[at + 1];
      if (t >= loopAt[1] || (t >= c.end && !(next && next.start >= c.end - 0.001 && next.start < loopAt[1]))) { loopFrom(); return; }
    }
    const heard = snd && !snd.paused && !snd.seeking ? snd.currentTime : t;
    if (!vid.paused && !vid.seeking && heard + 0.02 >= c.end) {
      if (at + 1 < cs.length) { const end = c.end; c = cs[++at]; if (Math.abs(c.start - end) >= 0.05) jump(c.start); } // else it follows on
      else if (round) { c = cs[(at = 0)]; jump(c.start); }
      else { vid.pause(); at = 0; vid.currentTime = cs[0].start; pos = 0; return; }
    }
    if (stopAt && !vid.paused && at === stopAt[0] && vid.currentTime >= Math.min(stopAt[1], c.end)) { vid.pause(); stopAt = null; }
    const rate = Math.min(16, c.speed * pace); if (Math.abs(vid.playbackRate - rate) > 0.01) vid.playbackRate = rate;
    pos = before(at) + Math.max(0, Math.min(c.end, vid.currentTime) - c.start) / c.speed;
  }
  // The made video looks unlike the timeline now: brought up to date, only the pieces that
  // changed. A change to sounds alone waits for an export (they are played beside it here).
  onMount(() => { loadVideos().then(() => { if (app.V?.redraw && !app.job?.running) { toast("Updating the small preview. Export makes it full size."); preview(); } }); });
  onMount(() => { // on leaving, Edit is where this was looking
    let id; const loop = () => { id = requestAnimationFrame(loop); frame(); }; loop();
    return () => { cancelAnimationFrame(id); snd?.pause(); sounds.close(); if (source > 0 && app.P) seekTo(source); if (playing && ui.view !== "home") audio.play().catch(() => {}); };
  });
  $effect(() => { if (!app.job?.running) wantPicture(); });
  // The picture by when it was made: the full size one replaces the small one when it is done.
  let src = $derived(ui.pic === "ok" ? "media/video?v=" + encodeURIComponent(P.name) + "-" + (P.videos ?? "") : ui.pic === "none" ? "media/audio" : undefined);
  let making = $derived(app.job?.running && app.job.kind === "preview" ? Math.round(app.job.fraction * 100) : -1);
  function loaded() {
    const cs = cuts();
    if (ui.carry) { ui.carry = false; free = true; vid.currentTime = audio.currentTime; vid.play().catch(() => {}); }
    else { // where Edit was, when that is in this video; else the video's start
      const t = audio.currentTime, i = cs.findIndex(c => t >= c.start && t < c.end);
      if (i >= 0) { at = i; free = false; vid.currentTime = t; } else vid.currentTime = cs.length ? cs[Math.min(at, cs.length - 1)].start : t;
    }
  }

  /* ---- upright: the window that is kept of a wide picture ---- */
  let up = $derived(V?.picture && !sel?.item.vertical?.off ? sel?.item.vertical : null); // a framing switched off is kept in the file
  let win = $derived((9 / 16 / (V?.aspect ?? 16 / 9)) * 100), drag = $state(null);
  let left = $derived((100 - win) * (drag ?? up?.x ?? 0.5));
  function slide(e) { const r = e.currentTarget.parentElement.getBoundingClientRect(), w = win / 100; drag = Math.max(0, Math.min(1, ((e.clientX - r.left) / r.width - w / 2) / (1 - w))); }
  function pan(e) { // the picture dragged in the upright view: the window goes the other way
    if (!up || up.fit) return toggle();
    const el = e.currentTarget, box = el.getBoundingClientRect(), x0 = e.clientX, from = left / (100 - win);
    el.setPointerCapture(e.pointerId);
    el.onpointermove = ev => { if (drag != null || Math.abs(ev.clientX - x0) > 3) drag = Math.max(0, Math.min(1, from - ((ev.clientX - x0) / box.width) * (win / (100 - win)))); };
    el.onpointerup = () => { el.onpointermove = el.onpointerup = null; if (drag == null) toggle(); else slid(); };
  }
  const slid = () => { if (drag != null) save({ vertical: { ...up, x: +drag.toFixed(3) } }).then(() => (drag = null)); };
  /* ---- upright, as it will be: the frame drawn from the picture, layer by layer ---- */
  const W = 540, H = 960;
  let cv = $state(), work = $state(null), ly = $state(0), kp = $state(0), peek = null; // ...; the key in hand; what the middle shows // the layers while one is dragged; the layer in hand
  let ownHere = $derived(!free && !up?.plain && !!sel?.item.ranges[cur]?.layers?.length); // this stretch has its own layers
  let layers = $derived(!up || up.plain ? null : work ?? (ownHere ? sel.item.ranges[cur].layers : up.layers?.length ? up.layers : null));
  function paint() {
    if (!cv || !up || !vid.videoWidth) return;
    const pic = scrub && sv?.readyState >= 2 ? sv : vid; // the small copy while the playhead is dragged
    const c = free ? null : cuts()[cur], p = peek ?? (c ? lim((vid.currentTime - c.start) / (c.end - c.start), 0, 1) : 0);
    const shown = layers?.filter(l => here(l)); // none of them in this stretch: the plain frame
    paintUp(cv.getContext("2d"), pic, W, H, up, shown?.length ? shown : null, p, c ? (c.end - c.start) / c.speed : 0, drag ?? up.x ?? 0.5);
  }
  const meets = (r, [x, y, w, h]) => r.x < x + w && r.x + r.w > x && r.y < y + h && r.y + r.h > y;
  let mine = $derived((layers ?? []).filter(l => here(l))); // the layers in this stretch: what is said of the frame is said of them
  const fillHere = () => { const f = filled(mine); return layers.map(l => { const i = mine.indexOf(l); return i < 0 ? l : f[i]; }); };
  const keepLayers = list => (ownHere ? setRange(cur, { layers: list }) : save({ vertical: { ...up, layers: list } }));
  /* "A part" of the picture moves too: one layer that fills the frame. Until its first key it is
     only the window; the key makes it a layer, of this stretch alone. */
  const whole = l => l.to.x === 0 && l.to.y === 0 && l.to.w === 1 && l.to.h === 1;
  let single = $derived(!!layers && mine.length === 1 && whole(mine[0]));
  let shot = $derived(layers ? mine : [{ name: "screen", from: { x: +(left / 100).toFixed(3), y: 0, w: +(win / 100).toFixed(3), h: 1 }, to: { x: 0, y: 0, w: 1, h: 1 } }]);
  const merged = list => (layers ? layers.map(l => { const i = mine.indexOf(l); return i < 0 ? l : list[i]; }) : list);
  function keepShot(list) {
    if (layers && !single) return keepLayers(merged(list));
    const only = sel.item.ranges.length > 1 && !up.plain;
    return only ? setRange(cur, { layers: list }) : save({ vertical: { ...up, plain: undefined, layers: list } });
  }
  let prog = $derived.by(() => { const c = !free && sel?.cuts[cur]; return c ? lim((source - c.start) / (c.end - c.start), 0, 1) : 0; }); // how far through the stretch
  let len = $derived(!free && sel?.cuts[cur] ? span(sel.cuts[cur]) : 0);
  const same = (l, from) => withPts(l, pts(l).map((p, i) => ({ ...p, r: i ? shaped(p.r, from) : from }))); // every point of its movement in the shape of the first
  // A layer is cut from the picture freely and its place takes that shape; the place is
  // moved and scaled. A layer that moves has a second cut, `end`, of the same shape.
  const placed = (l, vw, vh) => { // every place of the layer in the shape of its cut
    const a = (l.from.w * vw) / (l.from.h * vh);
    const fit = t => {
      const to = { ...t }; to.h = (to.w * 1080) / (1920 * a);
      if (to.y + to.h > 1) { to.h = 1 - to.y; to.w = Math.min(1 - to.x, (to.h * 1920 * a) / 1080); to.h = (to.w * 1080) / (1920 * a); }
      return { x: r3(to.x), y: r3(to.y), w: r3(to.w), h: r3(to.h) };
    };
    return withPts(l, pts(l).map((p, i) => ({ ...p, r: i ? shaped(p.r, l.from) : l.from, to: fit(p.to) })));
  };
  // The layers fill the frame: each the full width, one under another, the cuts taking the
  // shapes of their places. `keep`: the layer whose cut stays as it is, the others giving way.
  const FRAME = 1080 / 1920;
  const reshape = (r, a) => { // r as wide over high as a (in fractions of the picture), about its middle, as large as it was where that fits
    let h = Math.sqrt((r.w * r.h) / a), w = h * a;
    if (w > 1) { w = 1; h = 1 / a; } if (h > 1) { h = 1; w = a; }
    return { x: r3(lim(r.x + (r.w - w) / 2, 0, 1 - w)), y: r3(lim(r.y + (r.h - h) / 2, 0, 1 - h)), w: r3(w), h: r3(h) };
  };
  function filled(list, keep = list.findIndex(l => l.only)) {
    const vw = vid.videoWidth || 16, vh = vid.videoHeight || 9, n = list.length;
    const high = list.map(l => FRAME / ((l.from.w * vw) / (l.from.h * vh))); // how high each is at the full width
    const mine = keep >= 0 && n > 1 ? Math.min(high[keep], 1 - 0.1 * (n - 1)) : 0, rest = high.reduce((s, v, i) => s + (i === keep && mine ? 0 : v), 0);
    const hs = high.map((v, i) => (i === keep && mine ? mine : ((1 - mine) * v) / rest));
    const out = [...list]; let y = 0;
    for (const i of list.map((_, i) => i).sort((a, b) => list[a].to.y - list[b].to.y)) {
      const l = list[i], from = reshape(l.from, ((FRAME / hs[i]) * vh) / vw);
      const to = { x: 0, y: r3(y), w: 1, h: r3(Math.min(hs[i], 1 - y)) }; // and it stays there: a place that moved no longer does
      out[i] = withPts(l, pts(l).map((p, n) => ({ ...p, r: n ? shaped(p.r, from) : from, to })));
      y += hs[i];
    }
    return out;
  }
  const fills = list => !!list?.length && list.every(l => l.to.w > 0.98) && Math.abs(list.reduce((s, l) => s + l.to.h, 0) - 1) < 0.03;
  let held = $state(null); // a layer's row in hand: {k, dy, slot}
  function lift(e, k) { // a row slid between the others: in front of or behind them
    if (e.button || e.target.closest("button")) return;
    const rows = [...e.currentTarget.parentElement.querySelectorAll(".layrow")], boxes = rows.map(r => r.getBoundingClientRect());
    const y0 = e.clientY, d0 = rows.indexOf(e.currentTarget), n = rows.length;
    // On the window: the pointer leaves the row at once when it is taken near its edge.
    const move = ev => {
      if (!held) { if (Math.abs(ev.clientY - y0) < 5) return; document.activeElement?.blur(); getSelection()?.removeAllRanges(); }
      ev.preventDefault();
      let slot = boxes.findIndex(b => ev.clientY < b.top + b.height / 2); if (slot < 0) slot = n;
      held = { k, dy: ev.clientY - y0, slot: slot === d0 || slot === d0 + 1 ? -1 : slot }; // beside itself is no move
    };
    const done = () => {
      removeEventListener("pointermove", move); removeEventListener("pointerup", done); removeEventListener("pointercancel", done);
      const h = held; held = null;
      if (!h || h.slot < 0) return;
      const shown = layers.map((_, i) => i).reverse(), [mine] = shown.splice(d0, 1); // the rows show the front first
      shown.splice(h.slot > d0 ? h.slot - 1 : h.slot, 0, mine);
      const order = shown.reverse(); ly = order.indexOf(k); keepLayers(order.map(i => layers[i]));
    };
    addEventListener("pointermove", move); addEventListener("pointerup", done); addEventListener("pointercancel", done);
  }
  function grab(e, k, which, corner, inside) { // inside: the picture itself is dragged, in the upright view // move a cut (a point of the layer's movement, by its number) or a place ("to"), or resize it by a corner
    e.stopPropagation(); e.preventDefault(); ly = k; if (which !== "to") kp = which;
    const el = e.currentTarget, box = el.closest(".vframe, .upframe").getBoundingClientRect();
    // A place taken in Animate is the place at the key in hand: the layer slides or grows to it.
    const base = $state.snapshot(layers), P0 = pts(base[k]), pi = which === "to" ? (bottom === "animate" ? Math.min(kp, P0.length - 1) : 0) : which;
    const slides = P0.some(p => JSON.stringify(p.to) !== JSON.stringify(P0[0].to));
    const r0 = { ...(which === "to" ? P0[pi].to : P0[which].r) }, x0 = e.clientX, y0 = e.clientY;
    const west = corner?.includes("w"), north = corner?.includes("n"), right = r0.x + r0.w, bottom = r0.y + r0.h;
    const full = fills(base), first = which === 0; // the first cut gives the layer its shape
    el.setPointerCapture(e.pointerId); work = base; peek = which === "to" && bottom !== "animate" ? null : P0[pi].at;
    const move = ev => {
      const dx = ((ev.clientX - x0) / box.width) * (inside ? -r0.w : 1), dy = ((ev.clientY - y0) / box.height) * (inside ? -r0.h : 1);
      let r;
      if (!corner) r = { ...r0, x: lim(r0.x + dx, 0, 1 - r0.w), y: lim(r0.y + dy, 0, 1 - r0.h) };
      else if (first) { // freely
        const x = west ? lim(r0.x + dx, 0, right - 0.04) : r0.x, y = north ? lim(r0.y + dy, 0, bottom - 0.04) : r0.y;
        r = { x, y, w: west ? right - x : lim(r0.w + dx, 0.04, 1 - r0.x), h: north ? bottom - y : lim(r0.h + dy, 0.04, 1 - r0.y) };
      } else { // in its shape
        const f = lim((r0.w + (west ? -dx : dx)) / r0.w, 0.04 / r0.w, Math.min((west ? right : 1 - r0.x) / r0.w, (north ? bottom : 1 - r0.y) / r0.h));
        const w = r0.w * f, h = r0.h * f;
        r = { x: west ? right - w : r0.x, y: north ? bottom - h : r0.y, w, h };
      }
      r = { x: r3(r.x), y: r3(r.y), w: r3(r.w), h: r3(r.h) };
      const put = l => withPts(l, P0.map((p, i) => (which !== "to" ? (i === which ? { ...p, r } : p) : i === pi || (!pi && !slides) ? { ...p, to: r } : p)));
      work = base.map((l, i) => (i !== k ? l : first && corner ? placed(put(l), vid.videoWidth || 16, vid.videoHeight || 9) : put(l)));
      if (full && first && corner) work = filled(work, k); // a frame that was full stays full: the others give way
    };
    el.addEventListener("pointermove", move);
    el.addEventListener("pointerup", () => { el.removeEventListener("pointermove", move); peek = null; const done = work; keepLayers(done).then(() => (work = null)); }, { once: true });
  }
  function firstLayers() { // the camera below, the screen above: a place to start from
    const a = V.aspect ?? 16 / 9, shape = (w, h) => (w * 1080) / (h * 1920); // a place's width over its height, in pixels
    const sw = Math.min(1, shape(1, 0.65) / a), cw = Math.min(0.5, (shape(1, 0.35) * 0.35) / a);
    return [{ name: "screen", from: { x: r3((1 - sw) / 2), y: 0, w: r3(sw), h: 1 }, to: { x: 0, y: 0, w: 1, h: 0.65 } },
      { name: "camera", from: { x: r3(1 - cw), y: 0.65, w: r3(cw), h: 0.35 }, to: { x: 0, y: 0.65, w: 1, h: 0.35 } }];
  }
  const setLayer = (k, change) => keepLayers(layers.map((l, i) => (i === k ? { ...l, ...change } : l)));
  const addLayer = () => { ly = layers.length; keepLayers((fills(layers) ? filled : l => l)([...layers, { name: "part", from: { x: 0.3, y: 0.3, w: 0.4, h: 0.4 }, to: { x: 0.1, y: 0.35, w: 0.8, h: 0.3 } }])); };
  // A layer shows in every stretch, or only in those picked for it: they name it in their `with`.
  const here = (l, i = cur) => ownHere || free || !l.picked || !!sel.item.ranges[i]?.with?.includes(l.id);
  function showIn(i) { // the chosen layer: in every stretch (null), or stretch i in or out of those it shows in
    const l = layers[ly], rs = sel.item.ranges, id = l.id || Math.max(0, ...up.layers.map(x => x.id ?? 0)) + 1;
    const has = r => !!l.picked && !!r.with?.includes(id);
    let on = i == null ? null : rs.map((r, n) => (n === i ? !has(r) : has(r)));
    if (on && !on.some(Boolean)) on = null; // in none: in all again
    save({ vertical: { ...up, layers: up.layers.map((x, k) => (k === ly ? { ...x, id: on ? id : x.id, picked: on ? true : undefined } : x)) },
      ranges: rs.map((r, n) => { const w = (r.with ?? []).filter(v => v !== id); if (on?.[n]) w.push(id); return { ...r, with: w.length ? w : undefined }; }) });
  }
  const ownLayers = on => setRange(cur, { layers: on ? $state.snapshot(layers) ?? firstLayers() : undefined });
  const layersOf = i => { const own = sel.item.ranges[i]?.layers; return own?.length ? own : (up?.layers ?? []).filter(l => !l.picked || !!sel.item.ranges[i]?.with?.includes(l.id)); };
  const pct = r => `left:${r.x * 100}%;top:${r.y * 100}%;width:${r.w * 100}%;height:${r.h * 100}%`;

  $effect(() => { // another video: from its start
    ui.video;
    untrack(() => { at = 0; free = false; pos = 0; join = null; loopAt = null; if (vid) { vid.pause(); if (cuts().length) vid.currentTime = cuts()[0].start; } });
  });
  let side = $state(); // the open part of the side
  const SIDES = [["layers", "layers", "Layers"], ["captions", "cc", "Captions"], ["keys", "keys", "Keys pressed"], ["about", "note", "Title and details"], ["export", "up", "Size and export"], ["chat", "spark", "Claude"]].map(([id, icon, label]) => ({ id, icon, label }));
  function goTo(t) { // a time Claude names: in the video when it is part of it, else in the recording
    const at = secondOf(t);
    if (at !== null) seekItem(at); else seekSource(Math.min(t, V.duration));
  }
  const secondOf = t => { const i = cuts().findIndex(c => t >= c.start && t < c.end); return i < 0 ? null : before(i) + (t - cuts()[i].start) / cuts()[i].speed; };
  const clocks = { // the times in the chat are this video's; past its end, or not in it, the recording's, as the player shows them
    get end() { return V.duration; }, go: goTo, show: t => clock(secondOf(t) ?? t, 0),
    source(at) { let left = at; for (const c of cuts()) { if (left < span(c)) return c.start + left * c.speed; left -= span(c); } return at; },
  };
  const about_words = () => (burn && !burn.words.length && !burn.captions.length ? "No words to caption" : "");
  const byFrame = n => { vid.pause(); vid.currentTime = Math.max(0, Math.min(V.duration, vid.currentTime + n / 30)); };
  function key(e) {
    if (typingIn(e) || e.ctrlKey || e.metaKey || e.altKey || !vid) return;
    const k = e.key.toLowerCase(), move = d => { vid.currentTime = Math.max(0, Math.min(V.duration, vid.currentTime + d)); };
    if (k === " " || k === "k") toggle();
    else if (k === "arrowleft" || k === "j") move(e.shiftKey ? -5 : -1);
    else if (k === "arrowright" || k === "l") move(e.shiftKey ? 5 : 1);
    else if (k === ",") byFrame(-1); else if (k === ".") byFrame(1);
    else if (k === "f") fillScreen();
    else if (k === "home" && sel) seekItem(0);
    else if (k === "[" && sel && !free) setRange(at, { start: +source.toFixed(2) });
    else if (k === "]" && sel && !free) setRange(at, { end: +source.toFixed(2) });
    else if (k === "s" && sel && !free) split();
    else if ((k === "delete" || k === "backspace") && pick) cutOut();
    else return;
    e.preventDefault(); letGo(e);
  }

  /* ---- changes: each is kept at once ---- */
  const save = change => keepVideo({ ...sel.item, ...change });
  const setRange = (i, change) => save({ ranges: sel.item.ranges.map((r, n) => (n === i ? { ...r, ...change } : r)) });
  const read = text => text.split(":").reduce((s, x) => s * 60 + parseFloat(x), 0); // 1:22:05.2, or 82:05.2
  function typed(i, which, e) { const t = read(e.target.value); if (Number.isFinite(t)) setRange(i, { [which]: +t.toFixed(2) }); else e.target.value = clock(sel.item.ranges[i][which]); }
  async function fresh() {
    const t = vid?.currentTime || 0;
    const got = await keepVideo({ id: "", kind: "short", vertical: { x: 0.5 }, title: "Untitled", slug: "", ranges: [{ start: +t.toFixed(2), end: +Math.min(t + 30, V.duration).toFixed(2), speed: 1 }], keys_overlay: true, captions: true });
    if (got) ui.video = got.items[got.items.length - 1].item.id;
  }
  const addRange = () => save({ ranges: [...sel.item.ranges, { start: +source.toFixed(2), end: +Math.min(source + 10, V.duration).toFixed(2), speed: 1 }] });
  async function remove() { try { app.V = await api("api/videos", { remove: sel.item.id }); toast("Taken away. Its exported files are in the trash."); } catch (e) { fail(e); } }
  // What a row shows before its first export: a frame from its middle, cut as it will be.
  let pics = $state({});
  const picKey = x => `${x.item.id} ${x.cuts[0]?.start} ${x.item.vertical?.x ?? ""}`;
  $effect(() => {
    if (ui.pic !== "ok" || !src) return;
    const todo = items.filter(x => !x.thumb && x.cuts.length && !untrack(() => pics[picKey(x)])); if (!todo.length) return;
    const v = document.createElement("video"), c = document.createElement("canvas"); let i = 0, off = false;
    const next = () => { if (off || i >= todo.length) return v.removeAttribute("src"); const r = todo[i].cuts[0]; v.currentTime = (r.start + r.end) / 2; };
    c.width = 96; c.height = 164; v.muted = true; v.preload = "auto"; v.onloadeddata = next; v.src = src;
    v.onseeked = () => {
      if (off) return;
      const w = Math.min(v.videoWidth, v.videoHeight * (96 / 164));
      c.getContext("2d").drawImage(v, (v.videoWidth - w) * (todo[i].item.vertical?.x ?? 0.5), 0, w, v.videoHeight, 0, 0, 96, 164);
      pics[picKey(todo[i])] = c.toDataURL("image/jpeg", 0.8); i++; next();
    };
    return () => { off = true; v.removeAttribute("src"); };
  });
  let mineOut = $derived(sel && inBatch(sel.item.id));
  const exportThese = ids => { if (remaking) ui.next = ids; else start("api/videos/export", { ids }); };
  const find = () => { side = "chat"; sendAsk(app.Prompts.find(p => p.id === "first0")?.text ?? "Find the shorts, clips and topic videos in this recording. Frame every short with layers."); };
  // The words these videos show as captions are written over in place, with no box to open:
  // click and type. They are kept when the words are left (or at Enter); Escape puts them
  // back. Words that stay keep their times; one written in takes its share of the time around it.
  let rev = $state(0), dirty = false; // the words are drawn afresh after each keeping
  const tidy = t => t.replace(/\s+/g, " ").trim();
  async function keepWords() {
    if (!dirty) return;
    dirty = false;
    const now = lines.map(c => [c, tidy(linesEl.querySelector(`.ln[data-n="${c.n}"]`)?.textContent ?? "")]); // a line deleted whole may take its element with it
    const changed = now.filter(([c, t]) => t !== tidy(c.t)); // a line left with no words is no longer a line: nothing was said there
    for (const [c, text] of changed) await change("api/line", { n: c.n, text });
    if (changed.length) await loadVideos(); // a video exported with the old words is now changed
    rev++;
  }
  const lineOf = node => (node?.nodeType === 1 ? node : node?.parentElement)?.closest(".ln");
  function guard(e) { // typing and deleting fix the words of a line; Cut takes them out of the video
    const s = getSelection(), kind = e.inputType ?? "";
    if (kind === "insertParagraph" || kind === "insertLineBreak") { e.preventDefault(); linesEl.blur(); return; }
    if (!lineOf(s.anchorNode) || lineOf(s.anchorNode) !== lineOf(s.focusNode)) { e.preventDefault(); return; }
    dirty = true;
  }
  let fixing = false; // the caret was moved by the keys: the words are being fixed, and Space is a space
  function wordsKey(e) {
    if (e.key === "Escape") { dirty = fixing = false; rev++; getSelection()?.removeAllRanges(); }
    else if (/^(Arrow|Home|End)/.test(e.key)) fixing = true;
    // A click on a word is to hear from it: Space plays, until something is typed or the caret is moved by the keys.
    else if (e.key === " " && !dirty && !fixing && !e.ctrlKey && !e.metaKey && !e.altKey) { e.preventDefault(); toggle(); }
  }
  // The lines of the stretches, and those in a gap of up to a minute between two of them, so
  // that what was cut out is still there to put back.
  // ponytail: a fixed minute; a wider gap is put back by dragging a stretch's edge.
  let spans = $derived(sel ? [...sel.cuts].sort((a, b) => a.start - b.start).reduce((out, k) => { const l = out.at(-1); if (l && k.start - l[1] <= 60) l[1] = Math.max(l[1], k.end); else out.push([k.start, k.end]); return out; }, []) : []);
  let lines = $derived(P.chunks.filter(c => !c.noise && spans.some(k => c.e > k[0] && c.s < k[1])));
  /* ---- the words: click one to hear from it, select some to cut them out ---- */
  const MIN = 0.3; // a stretch shorter than this is not worth keeping
  let linesEl = $state(), pick = $state(null), pickAt = $state([0, 0]), pickHas = $state([true, false]); // pickHas: some of them are in the video, some are cut out // the words selected: from when to when in the recording; where on the page
  const inVideo = (s, e) => sel.item.ranges.some(k => (s + e) / 2 >= k.start && (s + e) / 2 < k.end); // by its middle, in the stretches as they are set: the export pads them a little past their words
  function picked() {
    const s = getSelection();
    if (!s || s.isCollapsed || !linesEl?.contains(s.anchorNode)) { pick = null; return; }
    const ws = [...linesEl.querySelectorAll(".w")].filter(w => s.containsNode(w, true));
    pick = ws.length ? [+ws[0].dataset.s, +ws.at(-1).dataset.e] : null;
    pickHas = [ws.some(w => !w.classList.contains("out")), ws.some(w => w.classList.contains("out"))];
    if (pick) { const r = s.getRangeAt(0).getClientRects()[0] ?? s.getRangeAt(0).getBoundingClientRect(); pickAt = [r.left, r.top]; }
  }
  function recut(part) { // every stretch through `part`, which gives the pieces of it that stay
    const out = sel.item.ranges.flatMap(r => part(r).map(([a, b]) => ({ ...r, start: +a.toFixed(2), end: +b.toFixed(2), exact_start: a === r.start ? r.exact_start : undefined, exact_end: b === r.end ? r.exact_end : undefined })).filter(x => x.end - x.start >= MIN));
    if (!out.length) return toast("That would leave nothing of the video.", true);
    pick = null; getSelection()?.removeAllRanges(); save({ ranges: out });
    return out;
  }
  function cutOut() { // and the join it leaves is opened, to be trimmed by ear
    const [a, b] = pick, out = recut(r => (b <= r.start || a >= r.end ? [[r.start, r.end]] : [[r.start, a], [b, r.end]]));
    const i = out?.findIndex((r, n) => Math.abs(r.end - a) < 0.011 && out[n + 1] && Math.abs(out[n + 1].start - b) < 0.011) ?? -1;
    join = i >= 0 ? i : null;
  }
  /* ---- a join, close up: the two edges of a cut, trimmed while it is heard ---- */
  let join = $state(null); // the stretch before the join that is open
  let joint = $derived.by(() => {
    const cs = sel?.cuts, rs = sel?.item.ranges; if (join == null || !cs?.[join + 1] || cs[join + 1].start < cs[join].end - 0.001) return null;
    const a = cs[join].end, b = cs[join + 1].start;
    const joins = cs.slice(0, -1).map((c, i) => ({ i, a: c.end, b: cs[i + 1].start, lo: rs[i].start + MIN, hi: rs[i + 1].end - MIN })).filter(j => j.b - j.a > 0.005); // every cut between two stretches that follow each other in the recording
    return { a, b, hand: join, joins, kept: cs.map(c => [c.start, c.end]), said: rs.map(r => [r.start, r.end]), lo: rs[join].start + MIN, hi: rs[join + 1].end - MIN, words: P.chunks.filter(c => !c.noise && c.e > a - 120 && c.s < b + 120).flatMap(c => c.w ?? []) };
  });
  const joinOf = t => sel.item.ranges.findIndex((r, n, all) => all[n + 1] && r.end <= t + 0.011 && all[n + 1].start >= t - 0.011); // the join a cut-out moment lies in
  function joinSeek(t) { // a click in the join: from there, as the video plays it, or what was cut as it is
    
    loopAt = stopAt = null;
    const i = cuts().findIndex(c => t >= c.start && t < c.end);
    if (i >= 0) { at = i; free = false; } else free = true;
    vid.currentTime = t; vid.play().catch(() => {});
  }
  function joinLoop(part) { // a part marked there: heard as the video plays it, what is cut left out; all of it cut: heard as it is
    loopAt = part && [...part, !cuts().some(c => c.end > part[0] + 0.005 && c.start < part[1] - 0.005)]; stopAt = null;
    if (part) { loopFrom(); vid.play().catch(() => {}); }
  }
  function loopFrom() { // to the start of the marked part, or to the first of it that is kept
    const [a, b, raw] = loopAt, cs = cuts(), i = cs.findIndex(c => c.end > a + 0.005 && c.start < b - 0.005);
    if (raw || i < 0) { free = true; vid.currentTime = a; return; }
    at = i; free = false; vid.currentTime = Math.max(a, cs[i].start);
  }
  function hearJoin() {
    loopAt = null;
    const cs = cuts(), i = join; if (!cs[i + 1]) return;
    at = i; free = false; vid.currentTime = Math.max(cs[i].start, cs[i].end - 1.2); stopAt = [i + 1, cs[i + 1].start + 1.2]; vid.play().catch(() => {});
  }
  async function trimJoin(a, b, i) { // the edges as they were dragged: kept as they are, and heard
    const was = joint.joins.find(j => j.i === i); // only the edge that was moved is set by ear
    join = i;
    if (a === was.a && b === was.b) return; // only taken in hand
    await save({ ranges: sel.item.ranges.map((r, n) => (n === i && a !== was.a ? { ...r, end: a, exact_end: true } : n === i + 1 && b !== was.b ? { ...r, start: b, exact_start: true } : r)) });
    hearJoin();
  }
  function putBack() { // the words selected are in the video again: the stretches they touch become one with them
    let piece = { start: pick[0], end: pick[1], speed: 1 }, rest = sel.item.ranges, at = -1;
    for (let again = true; again;) { // until no stretch touches it
      again = false;
      rest = rest.filter((r, i) => {
        if (r.start > piece.end + 0.05 || r.end < piece.start - 0.05) return true;
        piece = { ...(at < 0 ? r : piece), start: Math.min(r.start, piece.start), end: Math.max(r.end, piece.end), // an edge set by ear stays so where it is still the edge
          exact_start: r.start <= piece.start ? r.exact_start : piece.exact_start, exact_end: r.end >= piece.end ? r.exact_end : piece.exact_end };
        if (at < 0) at = i;
        return !(again = true);
      });
    }
    if (at < 0) { at = rest.findIndex(r => r.start > piece.start); if (at < 0) at = rest.length; } // on its own: where it falls in time
    pick = null; join = null; getSelection()?.removeAllRanges();
    save({ ranges: [...rest.slice(0, at), { ...piece, start: +piece.start.toFixed(2), end: +piece.end.toFixed(2) }, ...rest.slice(at)] });
  }
  const keepOnly = () => { const [a, b] = pick; recut(r => [[Math.max(r.start, a), Math.min(r.end, b)]]); };
  function split() { // the stretch at the playhead becomes two
    const t = +source.toFixed(2), i = at, r = sel.item.ranges[i];
    if (!r || t - r.start < MIN || r.end - t < MIN) return;
    save({ ranges: sel.item.ranges.flatMap((x, n) => (n === i ? [{ ...x, end: t }, { ...x, start: t }] : [x])) });
  }
  async function copy() {
    const got = await keepVideo({ ...sel.item, id: "", slug: "", title: sel.item.title + " copy", }); // a copy of the full video is a work of its own
    if (got) ui.video = got.items[got.items.length - 1].item.id;
  }
  /* ---- what is burned in: captions and the keys pressed, shown over the preview ---- */
  let burn = $state.raw(null);
  $effect(() => {
    const id = sel?.item.id; JSON.stringify(sel?.cuts); P.chunks;
    if (!id) { burn = null; return; }
    let live = true;
    api("api/videos/burned?id=" + encodeURIComponent(id)).then(b => { if (live) burn = b; }, () => {});
    return () => { live = false; };
  });
  // An edge of a stretch dragged on the timeline: the picture shows where it is, and it is kept when let go.
  let trimmed = $state(null);
  let track = $state(), head = $state(0), scrubbing = false;
  $effect(() => {
    const b = track?.children[cur], c = sel?.cuts[cur]; if (!b || !c || free) return;
    head = b.offsetLeft + lim((pos - before(cur)) / span(c), 0, 1) * b.offsetWidth;
    const box = track.parentElement;
    if (!scrubbing && (head < box.scrollLeft || head > box.scrollLeft + box.clientWidth - 20)) box.scrollLeft = head - box.clientWidth * 0.2;
  });
  function scrubTrack(e) { // the stretches as a seeker: a press goes there, a drag moves through the video
    if (e.button || trimmed) return;
    const row = e.currentTarget, was = !vid.paused; vid.pause(); stopAt = loopAt = null;
    scrubbing = true;
    const to = ev => { // by the stretch under the pointer: a very short one is drawn wider than its time
      const kids = [...row.children].map(b => b.getBoundingClientRect());
      let i = kids.findIndex(r => ev.clientX < r.right); if (i < 0) i = kids.length - 1;
      seekItem(before(i) + lim((ev.clientX - kids[i].left) / kids[i].width, 0, 0.999) * span(sel.cuts[i]));
    };
    const done = () => { removeEventListener("pointermove", to); removeEventListener("pointerup", done); scrubbing = false; if (was) vid.play().catch(() => {}); };
    to(e); addEventListener("pointermove", to); addEventListener("pointerup", done);
  }
  function trim(e, i, which) {
    e.stopPropagation(); e.preventDefault(); if (e.button) return;
    const r = sel.item.ranges[i], x0 = e.clientX, per = (sel.length / e.currentTarget.closest(".track").scrollWidth) * r.speed;
    const move = ev => {
      const t = r[which] + (ev.clientX - x0) * per;
      trimmed = { i, which, t: +(which === "start" ? lim(t, 0, r.end - MIN) : lim(t, r.start + MIN, V.duration)).toFixed(2) }; seekSource(trimmed.t);
    };
    const done = () => {
      removeEventListener("pointermove", move); removeEventListener("pointerup", done);
      const h = trimmed; trimmed = null;
      if (h) setRange(i, { [which]: h.t }).then(() => seekItem(before(i) + (which === "end" ? Math.max(0, span(cuts()[i]) - 0.05) : 0)));
    };
    addEventListener("pointermove", move); addEventListener("pointerup", done);
  }
  // How captions look: a skin, how the word being said stands out, and where they sit.
  const SKINS = ["plain", "box", "big", "yellow"];
  const LIGHTS = [["", "Like the rest"], ["colour", "Coloured"], ["box", "In a box"], ["pop", "Larger"], ["underline", "Underlined"]];
  const KSKINS = [["boxed", "In a box"], ["plain", "Plain"], ["big", "Big"]];
  const CORNERS = ["top-left", "top", "top-right", "left", "middle", "right", "bottom-left", "bottom", "bottom-right"];
  const skinOf = it => (it.caption_skin === "words" ? "big" : it.caption_skin ?? "plain"); // "words" is the old name of big with a highlight
  const lightOf = it => it.caption_highlight ?? (it.caption_skin === "words" ? "colour" : "");
  const capLook = change => { const it = sel.item, k = change.skin ?? skinOf(it), h = change.light ?? lightOf(it); return save({ caption_skin: k === "plain" ? undefined : k, caption_highlight: h || undefined }); };
  onMount(() => { loadFonts().catch(() => {}); });
  // Captions and keys moved, sized and set in another face by hand (see ac-render's `Tune`).
  const FACES = ["Segoe UI", "Arial", "Arial Black", "Bahnschrift", "Calibri", "Comic Sans MS", "Consolas", "Georgia", "Impact", "Nirmala UI", "Trebuchet MS", "Verdana"];
  function setTune(key, patch) {
    const t = { ...sel.item[key], ...patch };
    for (const k of Object.keys(t)) if (t[k] === undefined || t[k] === "" || (k === "scale" && t[k] === 1)) delete t[k];
    return save({ [key]: Object.keys(t).length ? t : undefined });
  }
  const PLACE = { top: 88, middle: 50, bottom: 12 };
  let sample = $derived.by(() => { // two words said in it that fit a tile, the second one lit
    const said = (burn?.words ?? []).slice(0, 60).map(w => w[1].trim().replace(/^[^\p{L}\p{N}]+|[^\p{L}\p{M}\p{N}]+$/gu, ""));
    const i = said.findIndex((w, i) => w.length > 2 && said[i + 1]?.length > 3 && w.length + said[i + 1].length < 13);
    return i < 0 ? ["your", "words"] : [said[i], said[i + 1]];
  });
  const wave = (cv, get) => { $effect(() => { // a stretch's sound
    ui.rev; bottom; const c = get(); if (!nr.peaks || !cv.clientWidth) return;
    const g = fit(cv), d = devicePixelRatio || 1, n = Math.floor(cv.width / (5 * d)), len = c.end - c.start; g.fillStyle = C.dim;
    for (let i = 0; i < n; i++) { const h = Math.max(3 * d, loudest(nr.peaks, c.start + (i / n) * len, c.start + ((i + 1) / n) * len) * cv.height); g.beginPath(); g.roundRect(i * 5 * d, (cv.height - h) / 2, 2.5 * d, h, 1.2 * d); g.fill(); }
  }); };
  const out = how => api("api/out", { what: sel.item.id, open: how }).catch(fail);
  const step = d => seekItem(Math.max(0, Math.min(sel.length, pos + d)));
  function more(e) {
    menu(e, [["Make a copy", copy], ...(sel.file ? [["Show the file", () => out("folder")]] : []), ...(canAsk() ? [["Ask Claude about it", () => (side = "chat")]] : []), null, ["Take it away", remove, { bad: true }]], { under: e.currentTarget });
  }
  function toLine(c) { const i = cuts().findIndex(k => c.e > k.start && c.s < k.end); at = Math.max(0, i); free = false; vid.currentTime = Math.max(c.s, cuts()[at].start); }
</script>

<svelte:document onkeydown={key} onselectionchange={picked} />

{#snippet corners(k, which)}{#each ["nw", "ne", "sw", "se"] as c}<!-- svelte-ignore a11y_no_static_element_interactions --><i class={c} onpointerdown={e => grab(e, k, which, c)}></i>{/each}{/snippet}

<section class:none={!sel} style:--left="{listW.now}px" style:--right="{sideW.now}px" style:--low="{low.now}px">
  <Edge size={listW} label="The list's width" style="left: {listW.now + 11}px; top: 12px; bottom: 12px" />
  {#if sel}<Edge size={sideW} way={-1} label="The right side's width" style="right: {sideW.now + 11}px; top: 12px; bottom: 12px" />
    <Edge size={low} way={-1} flat label="The height of what is under the player" style="left: {listW.now + 24}px; right: {sideW.now + 24}px; bottom: {low.now + 10}px" />{/if}
  <div class="list">
    <header><h1>Shorts</h1>
      <button class="tool" class:on={only.length} aria-label="Show only some" title="Show only some" onclick={filterMenu}><Icon name="filter" size={18} /></button>
      <button class="tool" aria-label="A new one from where you are" title="A new one from where you are" disabled={!V?.ready} onclick={fresh}><Icon name="plus" size={18} /></button></header>
    <div class="rows">
      {#each shown as x (x.item.id)}{@const [cls, text] = stand(x)}{@const e = inBatch(x.item.id)}
        <button class="one" data-video={x.item.id} aria-current={x.item.id === ui.video} title={x.item.title} onclick={() => (ui.video = x.item.id)}>
          {#if x.thumb}<img src="media/thumb/{x.item.id}?v={version(x)}" alt="">{:else if pics[picKey(x)]}<img src={pics[picKey(x)]} alt="">{:else}<span class="ph"><Icon name={x.item.vertical && !x.item.vertical.off ? "phone" : "film"} /></span>{/if}
          <span><b class="say">{x.item.title}</b><small>{clock(x.length, 0)} <em class={e ? "next" : cls}>{e ? progress(e) : text}</em></small></span>
          {#if e}<i style:width="{e.fraction * 100}%"></i>{/if}</button>
      {:else}<p class="none">{items.length ? "None of this kind." : "No shorts yet."}</p>{/each}
    </div>
    <footer>{#if canAsk()}<button class="btn bare" disabled={askBusy() || !V?.ready} title="Claude looks through the recording for good ones" onclick={find}><Icon name="spark" size={18} />{items.length ? "Find more" : "Find some"}</button>{/if}
      {#if exporting()}<button class="btn raised bare" onclick={stop}>Stop</button>{:else if todo.length}<button class="btn next bare" disabled={(busy && !remaking) || !!ui.next} onclick={() => exportThese(todo.map(x => x.item.id))}>Export {todo.length}</button>{/if}</footer>
  </div>

  {#if sel}
  <div class="mid" class:lower={listW.now < 336}>
    <div class="shown" class:two={!!up}>
      <div class="from">
        {#if V.picture}<div class="chips dark">
          <button aria-pressed={!!up && !up.fit && !(layers && !single)} onclick={() => { if (!up) save({ vertical: { ...(sel.item.vertical ?? { x: 0.5 }), off: undefined, fit: undefined, plain: sel.item.vertical?.layers?.length ? true : undefined } }); else if (!single || up.fit) save({ vertical: { ...up, fit: undefined, plain: up.layers?.length ? true : undefined } }); }}>A part</button>
          <button aria-pressed={!!up?.fit && !(layers && !single)} title="The whole picture, small, over a blur of itself" onclick={() => save({ vertical: { ...(sel.item.vertical ?? { x: 0.5 }), off: undefined, fit: true, plain: sel.item.vertical?.layers?.length ? true : undefined } })}>All of it</button>
          <button aria-pressed={!!layers && !single} title="Parts of the picture placed in the frame: the screen above and you below, say" onclick={() => { if (layers && !single) return; const v = sel.item.vertical ?? { x: 0.5 }; save({ vertical: { ...v, off: undefined, fit: undefined, plain: undefined, layers: v.layers?.length > 1 ? v.layers : firstLayers() } }); }}>Layers</button>
          <button aria-pressed={!up} title="As wide as the recording" onclick={() => up && save({ vertical: { ...sel.item.vertical, off: true } })}>Wide</button>
        </div>{/if}
        {#if up && !up.fit}<p class="tip">{layers && !single ? "Drag what is taken from the picture" : "Drag the frame onto what matters"}</p>{/if}
        <div class="fitted">
        <!-- svelte-ignore a11y_media_has_caption -->
        <div class="vframe" style:--aspect={V.picture ? (V.aspect ?? 16 / 9) : 16 / 9}>
          {#each [0, 1] as i}<video muted class:waits={i !== front} disablepictureinpicture disableremoteplayback bind:this={vids[i]} {src} preload="auto" onclick={toggle} onloadedmetadata={() => i === front && loaded()} onseeking={() => i === front && seeked()}></video>{/each}
          <audio bind:this={snd} src={audio.src} preload="auto"></audio>
          {#if ui.scrub && ui.pic === "ok"}<video class="scrubpic" bind:this={sv} src="media/scrub?v={encodeURIComponent(P.name)}" muted preload="auto" disablepictureinpicture disableremoteplayback hidden={!scrub}></video>{/if}
          {#if !up && !free}<Burn video={sel} {save} at={pos} />{/if}
          {#if layers && ui.pic === "ok"}
            {#each layers as l, k}{@const Q = pts(l)}
              {#each k === ly ? Q : Q.slice(0, 1) as p, i}
                <!-- svelte-ignore a11y_no_static_element_interactions -->
                <div class="lay" class:away={!here(l)} class:on={k === ly && i === Math.min(kp, Q.length - 1)} class:end={i > 0} style={pct(p.r)} title="What is taken from the picture{Q.length > 1 ? (i ? " at " + clock(p.at * len, 1) : " as the stretch begins") : ""}" onpointerdown={e => grab(e, k, i)}>
                  {#if !single}<small>{l.name || "part"}</small>{@render corners(k, i)}{/if}</div>
              {/each}
              {#if k === ly && moving(l)}<i class="lay ghost" style={pct(view(l, prog).r)}></i>{/if}
            {/each}
          {:else if up && !up.fit && ui.pic === "ok"}
            <i class="shade" style:left="0" style:width="{left}%"></i><i class="shade" style:left="{left + win}%" style:right="0"></i>
            <!-- svelte-ignore a11y_no_static_element_interactions -->
            <div class="window" title="What the upright video shows" style:left="{left}%" style:width="{win}%" onpointerdown={e => { e.currentTarget.setPointerCapture(e.pointerId); slide(e); }} onpointermove={e => e.buttons && slide(e)} onpointerup={slid}></div>
          {/if}
          {#if ui.pic === "making"}<div class="wait">Getting the picture ready{app.job?.kind === "picture" && app.job.fraction ? " " + Math.round(app.job.fraction * 100) + "%" : ""}</div>{/if}
        </div></div>
        {#if P.videos_draft}<p class="tip">{making >= 0 ? `Updating the small preview, ${making}%` : "A small preview. An export is full size."}</p>{/if}
      </div>
      {#if up}
        <div class="upframe">
          <canvas bind:this={cv} width={W} height={H} onpointerdown={pan}></canvas>
          {#if !free}<Burn video={sel} {save} at={pos} upright />{/if}
          {#each layers ?? [] as l, k}
            <!-- svelte-ignore a11y_no_static_element_interactions -->
            <div class="lay" class:whole={single} class:away={!here(l)} class:on={k === ly && !single} style={pct(k === ly && bottom === "animate" ? pts(l)[Math.min(kp, pts(l).length - 1)].to : view(l, prog).to)} title={single ? "Drag the picture to choose what shows" : `${l.name || "part"}: its place in the video`} onpointerdown={e => (single ? grab(e, k, bottom === "animate" ? Math.min(kp, pts(l).length - 1) : 0, undefined, true) : grab(e, k, "to"))}>{#if !single}{@render corners(k, "to")}{/if}</div>
          {/each}
        </div>
      {/if}
    </div>
    <div class="play">
      <div class="time"><b>{clock(free ? source : pos, 0)}</b><small>{free ? "in the recording" : "of " + clock(sel.length, 0)}</small></div>
      <div role="group" aria-label="Playback"><button class="tool five" title="Back five seconds (Shift and the left arrow)" aria-label="Back five seconds" onclick={() => step(-5)}><Icon name="b10" /></button><button class="tool" title="One frame back (the comma)" aria-label="One frame back" onclick={() => byFrame(-1)}><Icon name="stepb" /></button><button class="go" title="Play or pause (Space)" aria-label={playing ? "Pause" : "Play"} onclick={toggle}><Icon name={playing ? "pause" : "play"} size={22} /></button><button class="tool" title="One frame on (the full stop)" aria-label="One frame on" onclick={() => byFrame(1)}><Icon name="stepf" /></button><button class="tool five" title="On five seconds (Shift and the right arrow)" aria-label="On five seconds" onclick={() => step(5)}><Icon name="f10" /></button><button class="tool" class:lit={round} aria-pressed={round} title="Play it round and round" aria-label="Round and round" onclick={() => (round = !round)}><Icon name="loop" size={18} /></button></div>
      <div class="end"><Full /><button class="tool" title="Undo (Ctrl Z)" aria-label="Undo" onclick={() => stepBack().then(loadVideos)}><Icon name="undo" /></button><button class="tool" title="Redo (Ctrl Y)" aria-label="Redo" onclick={() => stepBack(true).then(loadVideos)}><Icon name="redo" /></button></div>
    </div>

    <div class="dock">
      <div class="chips">{#each DOCK as [k, name]}<button aria-pressed={bottom === k} disabled={k === "animate" && !(up && !up.fit)} title={k === "animate" && !(up && !up.fit) ? "Only a part of the picture, or layers, can move" : null} onclick={() => dock(k)}>{name}</button>{/each}</div>
      {#if bottom === "timeline"}<div class="acts"><button class="tx" disabled={free} title="The stretch here becomes two (S)" onclick={split}><Icon name="split" size={16} />Split</button><button class="btn small raised" title="A stretch from where you are" onclick={addRange}><Icon name="plus" size={16} />Add a stretch</button></div>{/if}
      <!-- svelte-ignore a11y_no_static_element_interactions -->
      <div class="scroll" class:tall={bottom === "timeline"}><div class="track" bind:this={track} onpointerdown={scrubTrack}>{#each sel.cuts as c, i}<button class:on={i === cur && !free} style:flex-grow={span(c)} aria-label="Stretch {i + 1}" onclick={e => { if (!e.detail && !trimmed) seekItem(before(i)); }}><b>{i + 1}</b><small>{trimmed?.i === i ? clock(trimmed.t) : clock(span(c), 0) + (c.speed !== 1 ? ", " + c.speed + "x" : "")}</small>
        {#if bottom === "timeline"}<canvas use:wave={() => sel.cuts[i] ?? c}></canvas><em class="say">{P.chunks.filter(l => !l.noise && l.e > c.start && l.s < c.end).map(l => l.t).join(" ")}</em>{/if}
        <!-- svelte-ignore a11y_no_static_element_interactions --><i class="edge l" title="Drag to move where it starts" onpointerdown={e => trim(e, i, "start")}></i><!-- svelte-ignore a11y_no_static_element_interactions --><i class="edge r" title="Drag to move where it ends" onpointerdown={e => trim(e, i, "end")}></i></button>{/each}</div>
        {#if !free && sel.length}<b class="head" style:left="{head}px"></b>{/if}</div>
      {#each sel.errors as e}<p class="red">{e}</p>{/each}
      {#if bottom === "timeline"}
        <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
        <div class="all" title="The whole recording: click to look anywhere in it" onclick={e => { const r = e.currentTarget.getBoundingClientRect(); seekSource(((e.clientX - r.left) / r.width) * V.duration); }}>
          <canvas use:wave={() => ({ start: 0, end: V.duration })}></canvas>
          {#each items as x}{#each x.cuts as c}<i class:on={x === sel} style:left="{(c.start / V.duration) * 100}%" style:width="{((c.end - c.start) / V.duration) * 100}%"></i>{/each}{/each}<b style:left="{(source / V.duration) * 100}%"></b></div>
        {#each sel.warnings as w}<p class="tip">{w}</p>{/each}
      {:else if bottom === "animate"}
        <div class="work">{#if free}<p class="tip">Go back into the short to move the picture.</p>{:else if shot.length}
          <Animator layers={shot} bind:ly={() => Math.max(0, shot.indexOf(layers?.[ly])), v => (ly = Math.max(0, (layers ?? shot).indexOf(shot[v])))} bind:kp {prog} length={len} onseek={f => seekItem(before(cur) + lim(f, 0, 0.995) * len)} onkeep={list => keepShot(list).then(() => (work = null))} ontry={list => (work = merged(list))} />{/if}</div>
      {:else if bottom === "stretches"}
        <div class="work">
          {#each sel.item.ranges as r, i}{@const c = sel.cuts[i]}
            <div class="range" class:on={i === cur && !free}><button class="num" title="Hear it" onclick={() => { seekItem(before(i)); vid.play(); }}>{i + 1}</button>
              <input class="txt" type="text" value={clock(r.start)} aria-label="Starts at" onchange={e => typed(i, "start", e)}><button class="tx" title="Start where you are ([)" onclick={() => setRange(i, { start: +source.toFixed(2) })}>Here</button>
              <span class="dim">to</span><input class="txt" type="text" value={clock(r.end)} aria-label="Ends at" onchange={e => typed(i, "end", e)}><button class="tx" title="End where you are (])" onclick={() => setRange(i, { end: +source.toFixed(2) })}>Here</button>
              <Choose label="Speed" value={r.speed} options={[...new Set([1, 1.5, 2, 4, 8, r.speed])].sort((a, b) => a - b).map(s => [s, s + "x"])} pick={v => setRange(i, { speed: v })} />
              <span class="grow"></span><small>{c ? clock(span(c)) : ""}</small>
              <button class="tool" aria-label="Take this stretch out" title="Take it out" disabled={sel.item.ranges.length < 2} onclick={() => save({ ranges: sel.item.ranges.filter((_, n) => n !== i) })}><Icon name="trash" size={16} /></button></div>
          {/each}
        </div>
      {:else}
        <div class="work words">
          {#if joint}<Join {...joint} {source} label="Between {join + 1} and {join + 2}" onchange={trimJoin} onplay={hearJoin} onseek={joinSeek} onloop={joinLoop} onclose={() => { join = null; loopAt = null; }} />{/if}
          {#key rev}
          <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
          <div class="lines say" bind:this={linesEl} contenteditable="plaintext-only" spellcheck="false" role="textbox" tabindex="0" aria-multiline="true" aria-label="What is said in it" title="Click a word to hear from it. Choose words to cut them. Type to correct them." onbeforeinput={guard} onkeydown={wordsKey} onpointerdown={() => (fixing = false)} ondblclick={e => { const w = e.target.closest(".w"); if (w) getSelection().selectAllChildren(w); }} onblur={() => { fixing = false; keepWords(); }}>
            {#each lines as c (c.n)}<span class="ln" data-n={c.n} class:now={source >= c.s && source < c.e}>{#each c.w?.length ? c.w : [[c.t, c.s, c.e]] as w}<span class="w" class:out={!inVideo(w[1], w[2])} data-s={w[1]} data-e={w[2]} onclick={() => { if (!getSelection().isCollapsed) return; const j = inVideo(w[1], w[2]) ? -1 : joinOf((w[1] + w[2]) / 2); if (j >= 0) join = j; else toLine({ s: w[1], e: w[2] }); }}>{w[0]}</span>{" "}{/each}</span>{/each}
          </div>
          {/key}
          {#if pick}<!-- svelte-ignore a11y_no_static_element_interactions --><div class="pick" style:left="{pickAt[0]}px" style:top="{pickAt[1]}px" onmousedown={e => e.preventDefault()}>
            {#if pickHas[1]}<button onclick={putBack}>Put back</button>{/if}{#if pickHas[0]}<button onclick={cutOut}><Icon name="cut" size={16} />Cut</button><button title="The short becomes these words alone" onclick={keepOnly}>Keep only these</button>{/if}</div>{/if}
        </div>
      {/if}
    </div>
  </div>

  <Side name="shorts" label="What this one is made of" bind:at={side} tabs={SIDES.map(t => (t.id === "chat" ? { ...t, dot: app.claude?.running } : t))}>
    {#snippet part(id)}
      {@const it = sel.item}
      {#if id === "chat"}<Chat {about} how={clocks} />
      {:else}<div class="box">
        {#if id === "layers"}
        {#if layers && !single}
          <header><h2>Layers</h2><button class="tool" aria-label="Add a layer" title="Add a layer" onclick={addLayer}><Icon name="plus" size={18} /></button></header>
          <div class="layers">
            {#each layers.map((l, k) => [l, k]).reverse() as [l, k], d (k)}
              {#if held?.slot === d}<i class="drop"></i>{/if}
              <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
              <div class="layrow" class:away={!here(l)} class:on={k === ly} class:lifted={held?.k === k} style:transform={held?.k === k ? `translateY(${held.dy}px)` : null} title="Slide it up to bring it to the front" onclick={() => { ly = k; kp = 0; }} onpointerdown={e => lift(e, k)}>
                <input type="text" aria-label="Its name" value={l.name ?? ""} onchange={e => setLayer(k, { name: e.target.value })}>
                <button class="tool" class:lit={l.only} aria-pressed={!!l.only} aria-label="Hide it in the other layers" title="Hide it in the other layers, so it is not seen twice" onclick={() => setLayer(k, { only: !l.only || undefined })}><Icon name="eyeoff" size={16} /></button>
                <button class="tool" aria-label="Take this layer out" title="Take it out" disabled={layers.length < 2} onclick={() => keepLayers((fills(layers) ? filled : x => x)(layers.filter((_, i) => i !== k)))}><Icon name="trash" size={16} /></button></div>
            {/each}
            {#if held?.slot === layers.length}<i class="drop"></i>{/if}
          </div>
          {#if !fills(mine)}<button class="quiet" title="Some of the frame is black now" onclick={() => keepLayers(fillHere())}><Icon name="fit" size={16} />Fill the frame</button>{/if}
          {#if it.ranges.length > 1 && layers[ly]}{@const l = layers[ly]}<div class="set"><span title="The stretches it shows in">Shows in</span><div class="chips small"><button aria-pressed={!l.picked} onclick={() => showIn(null)}>All</button>{#each it.ranges as r, i}<button aria-pressed={!!l.picked && !!r.with?.includes(l.id)} aria-label="Stretch {i + 1}" onclick={() => showIn(i)}>{i + 1}</button>{/each}</div></div>{/if}
        {:else}
          <header><h2>Frame</h2></header>
          <p class="note">{up ? "One picture fills the frame. Choose Layers over the picture to put parts of it in places of their own: the screen above and you below, say." : "The whole picture shows, lying down."}</p>
        {/if}
        {:else if id === "captions"}
        <header><h2>Captions</h2><Switch hidden label="Captions" title={about_words()} disabled={!!about_words()} on={!!it.captions} set={v => save({ captions: v })} /></header>
        {#if it.captions}{@const t = it.caption_tune ?? {}}{@const high = t.at ? Math.round((1 - t.at[1]) * 100) : 100 - (it.caption_place === "top" ? 12 : it.caption_place === "middle" ? 50 : ["big", "yellow"].includes(skinOf(it)) && up ? 77 : 92)}
          <div class="looks">{#each SKINS as s}<button aria-pressed={skinOf(it) === s} aria-label={s} style:font-family={t.font ? `'${t.font}'` : null} onclick={() => capLook({ skin: s })}><span class="{s} {lightOf(it)}">{sample[0]} <i>{sample[1]}</i></span></button>{/each}</div>
          <div class="set"><span>The word said</span><Choose label="The word said" value={lightOf(it)} options={LIGHTS} pick={v => capLook({ light: v })} /></div>
          <div class="set"><span>Letters</span><Choose label="Letters" value={t.font ?? ""} options={[["", "The theme's"], ...[...new Set([...fonts.burnable, ...FACES])].map(f => [f, f])]} pick={v => setTune("caption_tune", { font: v })} /></div>
          <div class="set"><span>Words at once</span><Choose label="Words at once" value={it.caption_words ?? 0} options={[[0, "As many as fit"], ...[1, 2, 3, 4, 5, 6].map(n => [n, String(n)])]} pick={v => save({ caption_words: v || undefined })} /></div>
          <Slide label="Size" value={Math.round((t.scale ?? 1) * 100)} min={40} max={300} step={5} say={v => v + "%"} onchange={v => setTune("caption_tune", { scale: v / 100 })} />
          <Slide label="Height" value={high} min={4} max={96} say={v => v + "%"} onchange={v => setTune("caption_tune", { at: [t.at?.[0] ?? 0.5, +(1 - v / 100).toFixed(3)] })} />
          {#if t.at || t.scale || t.font}<button class="quiet" onclick={() => save({ caption_tune: undefined })}>As it was</button>{/if}
        {/if}
        {:else if id === "keys"}
        {#if burn?.keys.length}
          <header><h2>Keys pressed</h2><Switch hidden label="Keys pressed" on={!!it.keys_overlay} set={v => save({ keys_overlay: v })} /></header>
          {#if it.keys_overlay}
            <div class="set"><span>Look</span><Choose label="Look" value={it.keys_skin ?? "boxed"} options={KSKINS} pick={v => save({ keys_skin: v === "boxed" ? undefined : v })} /></div>
            <div class="set"><span>Place</span><div class="corners">{#each CORNERS as c}<button aria-pressed={(it.keys_place ?? "bottom-left") === c} aria-label={c} title={c.replace("-", " ")} onclick={() => save({ keys_place: c === "bottom-left" ? undefined : c, keys_tune: it.keys_tune && { ...it.keys_tune, at: undefined } })}></button>{/each}</div></div>
          {/if}
        {:else}<header><h2>Keys pressed</h2></header><p class="note">No keys were pressed in this one, or none were kept.</p>{/if}
        {:else if id === "about"}
        <header><h2>About this {it.kind === "topic" ? "video" : it.kind}</h2><button class="tool" aria-label="More to do with it" aria-haspopup="menu" onclick={more}><Icon name="more" size={18} /></button></header>
        <input class="txt say" type="text" aria-label="Title" value={it.title} maxlength="100" onchange={e => save({ title: e.target.value })}>
        <textarea class="txt say" rows="3" aria-label="Text under it" placeholder="Hashtags and text under it" value={it.description ?? ""} onchange={e => save({ description: e.target.value || undefined })}></textarea>
        <input class="txt say" type="text" aria-label="Tags" placeholder="Tags, with commas between" value={it.tags?.join(", ") ?? ""} onchange={e => save({ tags: e.target.value.split(",").map(t => t.trim()).filter(Boolean) })}>
        <input class="txt say" type="text" aria-label="Note" placeholder="A note for yourself" value={it.notes ?? ""} onchange={e => save({ notes: e.target.value || undefined })}>
        <div class="set"><span>It is a</span><Choose label="It is a" value={it.kind} options={[["short", "Short"], ["clip", "Clip"], ["topic", "Video on a topic"]]} pick={k => save(short({ ...it, kind: k }))} /></div>
        {#if it.evidence?.length}<details><summary>Why it was picked</summary><ul>{#each it.evidence as e}<li>{e}</li>{/each}</ul></details>{/if}
        {:else}
        <header><h2>Export</h2></header>
        <div class="set"><span>Size</span>{#if up}<b>1080 by 1920</b>{:else}<Choose label="Size" value={app.Q.seq.size.join("x")} options={SIZES.some(([v]) => v === app.Q.seq.size.join("x")) ? SIZES : [[app.Q.seq.size.join("x"), app.Q.seq.size.join(" by ")], ...SIZES]} pick={v => setSeq({ size: v.split("x").map(Number) })} />{/if}</div>
        <div class="set"><span title="For every export of this project">Frames a second</span><Choose label="Frames a second" value={app.Q.seq.fps} options={[...new Set([24, 25, 30, 50, 60, app.Q.seq.fps])].sort((a, b) => a - b).map(f => [f, String(f)])} pick={v => setSeq({ fps: v })} /></div>
        {#if sel.file}<div class="made"><b>{sel.state === "exported" ? "It is exported" : "An older one is exported"}</b><button class="btn small" onclick={() => out("play")}><Icon name="play" size={16} />Play it</button><button class="btn small" onclick={() => out("folder")}>Show the file</button></div>{/if}
        {/if}
      </div>{/if}
    {/snippet}
    {#snippet foot(id)}{#if id !== "chat"}<footer class="foot"><button class="btn next bare" disabled={(busy && !remaking && !batching) || !!mineOut || !!sel.errors.length || !!ui.next} title={sel.errors[0] ?? null} onclick={() => exportThese([sel.item.id])}>{mineOut ? progress(mineOut) : "Export"}</button></footer>{/if}{/snippet}
  </Side>
  {:else}
    <div class="first"><Icon name="phone" size={56} />{#if V?.ready}<h1>Cut your first short</h1><p>{canAsk() ? "Claude looks through what you said for moments that stand on their own." : "Start one from anywhere in the recording."}</p>
      <div>{#if canAsk()}<button class="btn big next bare" disabled={askBusy()} onclick={find}>Find some</button>{/if}<button class="btn big raised" onclick={fresh}>Start one yourself</button></div>
      {:else if V?.why}<h1>Not prepared yet</h1><p>Shorts need the recording listened to first.</p><div><button class="btn big raised" onclick={() => show("prepare")}>Prepare it</button></div>
      {:else}<h1>Getting it ready</h1>{/if}</div>
  {/if}
</section>

<style>
  section { position: absolute; inset: 0; display: grid; grid: minmax(0, 1fr) / var(--left) minmax(0, 1fr) var(--right); gap: 12px; padding: 12px; } section.none { grid-template-columns: var(--left) minmax(0, 1fr); }
  h1 { font: 700 25px var(--head); } h2 { font: 700 20px var(--head); } small { color: var(--dim); font-size: 14.5px; } em { font-style: normal; } header { display: flex; align-items: center; background: none; height: auto; padding: 0; } header h1, header h2 { flex: 1; } .lit { color: var(--marigold-text) !important; }
  .list { margin-top: 50px; min-height: 0; border-radius: 24px; background: var(--panel); display: flex; flex-direction: column; } .list header { padding: 12px 12px 8px 18px; } .list header .on { color: var(--marigold-text); }
  .rows { flex: 1; min-height: 0; overflow-y: auto; padding: 0 8px; } .one { position: relative; overflow: hidden; display: flex; gap: 14px; width: 100%; padding: 8px; border-radius: 16px; text-align: left; margin-bottom: 4px; } .one:hover { background: color-mix(in srgb, var(--raised) 60%, transparent); } .one[aria-current="true"] { background: var(--raised); }
  .one img, .ph { width: 48px; height: 82px; border-radius: 10px; object-fit: cover; background: var(--hover); flex: none; display: grid; place-items: center; color: var(--dim); } .one > span:not(.ph) { display: flex; flex-direction: column; justify-content: space-between; min-width: 0; flex: 1; padding: 1px 0 3px; } .one b { font-weight: 500; font-size: 16px; line-height: 1.35; display: -webkit-box; -webkit-line-clamp: 2; line-clamp: 2; -webkit-box-orient: vertical; overflow: hidden; } .one[aria-current="true"] b { font-weight: 600; } .one em { font-weight: 500; margin-left: 8px; } .one > i { position: absolute; left: 0; bottom: 0; height: 3px; background: var(--marigold); }
  .list footer { display: flex; gap: 6px; padding: 10px 12px 14px; } .list footer .btn { height: 42px; font-size: 16px; } .rows .none { padding: 14px 10px; color: var(--dim); }
  .mid { min-width: 0; min-height: 0; display: grid; grid: minmax(0, 1fr) 66px var(--low) / minmax(0, 1fr); }
  :global(:root:fullscreen) .mid { position: fixed; inset: 0; z-index: 30; padding: 12px; background: var(--page); grid-template-rows: minmax(0, 1fr) 66px; } :global(:root:fullscreen) .dock { display: none; }
  .shown { border-radius: 24px; background: #101011; color: #f6f5f2; padding: 14px 18px; display: grid; min-height: 0; grid: minmax(0, 1fr) / minmax(0, 1fr); gap: 32px; } .shown.two { grid-template-columns: minmax(0, 1fr) auto; padding-right: 32px; }
  .from { display: flex; flex-direction: column; min-height: 0; min-width: 0; } .chips.dark button { color: #b5b4b0; } .chips.dark [aria-pressed="true"] { background: #f6f5f2; color: #101011; } .tip { color: var(--dim); font-size: 14.5px; margin: 8px 2px; } .shown .tip { color: #a3a29e; }
  .fitted { flex: 1; min-height: 0; display: grid; place-items: start; container-type: size; } .shown:not(.two) .fitted { place-items: center; margin-top: 10px; } .vframe { position: relative; width: min(100cqw, 100cqh * var(--aspect)); aspect-ratio: var(--aspect); } .vframe video { width: 100%; height: 100%; display: block; border-radius: 14px; } .vframe .waits { position: absolute; inset: 0; opacity: 0; pointer-events: none; } .vframe .scrubpic { position: absolute; inset: 0; pointer-events: none; } .vframe [hidden] { display: none; }
  .shade { position: absolute; top: 0; bottom: 0; background: rgb(0 0 0 / .6); pointer-events: none; } .window { position: absolute; top: 0; bottom: 0; border: 4px solid var(--marigold); border-radius: 8px; cursor: ew-resize; touch-action: none; } .wait { position: absolute; inset: 0; display: grid; place-items: center; color: #a3a29e; }
  .upframe { position: relative; height: 100%; min-height: 0; aspect-ratio: 9/16; border-radius: 22px; overflow: hidden; background: #000; } .upframe canvas { width: 100%; height: 100%; display: block; cursor: grab; }
  .lay { position: absolute; border: 2px solid rgb(255 255 255 / .6); border-radius: 6px; cursor: move; touch-action: none; } .lay.on { border: 3px solid var(--marigold); z-index: 1; } .lay.whole { border-color: transparent; cursor: grab; } .lay.end { border-style: dashed; } .lay.ghost { border: 2px dotted #fff; pointer-events: none; } .lay.away { display: none; } .lay small { position: absolute; left: 7px; top: 4px; color: #fff; text-shadow: 0 0 4px #000; font-size: 13px; pointer-events: none; }
  .lay i { position: absolute; width: 14px; height: 14px; border-radius: 50%; background: #fff; border: 3px solid var(--marigold); display: none; } .lay.on i { display: block; } .nw { left: -8px; top: -8px; cursor: nwse-resize; } .se { right: -8px; bottom: -8px; cursor: nwse-resize; } .ne { right: -8px; top: -8px; cursor: nesw-resize; } .sw { left: -8px; bottom: -8px; cursor: nesw-resize; }
  .lower { padding-top: 50px; } /* a narrow list: the tabs reach over the player */
  @container (max-width: 470px) { .time small { display: none; } } @container (max-width: 420px) { .five, .play [aria-pressed] { display: none; } }
  .play { container-type: inline-size; display: grid; grid-template-columns: 1fr auto 1fr; align-items: center; padding: 0 2px; } .play > div { display: flex; align-items: center; gap: 4px; } .play .time { align-items: baseline; gap: 10px; } .time b { font: 800 28px var(--head); font-variant-numeric: tabular-nums; } .end { justify-content: flex-end; } .go { width: 44px; height: 44px; border-radius: 50%; background: var(--text); color: var(--page); display: grid; place-items: center; margin: 0 2px; } .go:hover { background: var(--dim); }
  @container (max-width: 510px) { .dock .acts .tx { display: none; } }
  .dock { container-type: inline-size; position: relative; border-radius: 24px; background: var(--panel); padding: 12px; display: flex; flex-direction: column; min-height: 0; } .acts { position: absolute; right: 12px; top: 13px; display: flex; gap: 6px; align-items: center; } .acts .tx { display: flex; align-items: center; gap: 6px; padding: 0 10px; height: 34px; color: var(--dim); font-weight: 500; }
  .scroll { position: relative; overflow-x: auto; overflow-y: hidden; margin-top: 12px; flex: none; scrollbar-width: none; } .track { display: flex; gap: 4px; } .track button { position: relative; overflow: hidden; flex-basis: 0; min-width: 58px; height: 34px; border-radius: 9px; background: var(--raised); text-align: left; padding: 0 10px; white-space: nowrap; color: var(--dim); display: flex; align-items: center; gap: 8px; touch-action: none; } .track b { font-weight: 600; } .track small { font-size: 13px; } .track .on { background: var(--text); color: var(--page); } .track .on small { color: inherit; opacity: .7; }
  .tall .track button { height: 122px; border-radius: 14px; background: var(--raised); color: var(--text); flex-direction: row; flex-wrap: wrap; align-content: flex-start; padding: 8px 12px; } .tall .track .on { box-shadow: inset 0 0 0 3px var(--text); } .tall canvas { width: 100%; height: 50px; flex: none; } .tall em { width: 100%; overflow: hidden; text-overflow: ellipsis; color: var(--dim); font-size: 14.5px; } .tall .track .on small { color: var(--dim); opacity: 1; }
  .edge { position: absolute; top: 0; bottom: 0; width: 9px; cursor: ew-resize; touch-action: none; } .edge.l { left: 0; } .edge.r { right: 0; } .edge:hover { background: var(--marigold); } .head { position: absolute; top: 0; bottom: 0; width: 2px; margin-left: -1px; background: var(--marigold); pointer-events: none; }
  .all { position: relative; height: 44px; margin-top: 12px; border-radius: 12px; background: var(--page); cursor: pointer; overflow: hidden; } .all canvas { position: absolute; inset: 8px 0; width: 100%; height: 28px; opacity: .5; } .all i { position: absolute; top: 0; bottom: 0; min-width: 3px; border-radius: 5px; background: color-mix(in srgb, var(--dim) 30%, transparent); } .all .on { background: color-mix(in srgb, var(--marigold) 42%, transparent); } .all b { position: absolute; top: 0; bottom: 0; width: 2px; background: var(--marigold); }
  .work { flex: 1; min-height: 0; overflow: hidden auto; margin-top: 10px; } .range { display: flex; align-items: center; gap: 6px; padding: 5px 4px 5px 6px; border-radius: 12px; } .range.on { background: var(--raised); } .range .txt { width: 104px; height: 34px; padding: 0 10px; font-size: 15px; font-variant-numeric: tabular-nums; } .range.on .txt { background: var(--hover); } .range .tx { color: var(--dim); padding: 0 8px; height: 30px; font-weight: 500; } .num { width: 30px; height: 30px; min-height: 0; border-radius: 50%; font-weight: 600; background: var(--hover); }
  .lines { outline: none; font-size: 18px; line-height: 1.65; color: var(--dim); padding: 2px 8px 10px; caret-color: var(--marigold); } .w { cursor: pointer; border-radius: 4px; } .w:hover { color: var(--text); } .w.out { color: var(--faint); text-decoration: line-through; } .now .w:not(.out) { color: var(--text); } .lines::selection, .lines :global(*)::selection { background: var(--marigold); color: var(--on-marigold); }
  .pick { position: fixed; z-index: 20; translate: 0 calc(-100% - 8px); display: flex; padding: 4px; border-radius: 14px; background: var(--text); color: var(--page); box-shadow: 0 8px 24px rgb(0 0 0 / .35); } .pick button { display: flex; align-items: center; gap: 7px; height: 34px; padding: 0 12px; border-radius: 10px; font-weight: 600; } .pick button:hover { background: color-mix(in srgb, var(--page) 15%, transparent); }
  .foot { flex: none; padding: 10px 14px 14px; } .foot .btn { width: 100%; justify-content: center; } .note { color: var(--dim); font-size: 15px; } .box { flex: 1; min-height: 0; overflow-y: auto; padding: 14px 16px 18px; display: flex; flex-direction: column; gap: 4px; } .box > * { flex: none; } .box header { min-height: 40px; } .box header:not(:first-child) { margin-top: 14px; } .box .txt { margin-bottom: 6px; } .box > :global(.set) { min-height: 38px; }
  .looks { display: grid; grid-template-columns: 1fr 1fr; gap: 10px; margin-bottom: 8px; } .looks button { height: 78px; border-radius: 16px; background: #14151a; color: #fff; font: 700 19px Figtree, var(--hindi), sans-serif; overflow: hidden; } .looks [aria-pressed="true"] { box-shadow: 0 0 0 3px var(--marigold); } .looks span { padding: 1px 9px; border-radius: 8px; } .looks .plain { font-weight: 500; font-size: 16px; } .looks .box { display: inline; height: auto; background: rgb(255 255 255 / .16); font-size: 16px; font-weight: 500; } .looks i { font-style: normal; } .looks .yellow, .looks .colour i { color: #ffe600; } .looks .yellow.colour i { color: #fff; } .looks .underline i { text-decoration: underline; } .looks .pop i { font-size: 1.18em; }
  .corners { display: grid; grid-template-columns: repeat(3, 20px); gap: 4px; } .corners button { height: 15px; min-height: 0; border-radius: 4px; background: var(--hover); } .corners [aria-pressed="true"] { background: var(--marigold); }
  .layers { display: grid; gap: 4px; } .layrow { position: relative; display: flex; align-items: center; height: 42px; padding: 0 4px 0 6px; border-radius: 12px; background: var(--raised); cursor: grab; touch-action: none; } .layrow input { flex: 1; min-width: 0; border: 0; background: none; outline: none; font-weight: 500; padding: 0 8px; } .layrow.on { box-shadow: inset 0 0 0 2px var(--marigold); } .layrow.away { opacity: .5; } .layrow.lifted { z-index: 5; pointer-events: none; box-shadow: 0 8px 22px rgb(0 0 0 / .45); } .drop { height: 3px; border-radius: 2px; background: var(--marigold); }
  .set .chips { gap: 0; } .quiet { align-self: flex-start; margin-left: -8px; } details { color: var(--dim); margin-top: 6px; } summary { cursor: pointer; font-weight: 500; } details ul { margin: 6px 0; padding-left: 18px; }
  .made { display: flex; flex-wrap: wrap; gap: 6px; margin-top: 12px; padding: 14px; border-radius: 18px; background: var(--moss); color: var(--on-moss); } .made b { width: 100%; font: 700 17px var(--head); } .made .btn { background: var(--on-moss); color: var(--moss); }
  .first { border-radius: 24px; background: var(--sky); color: var(--on-sky); display: grid; place-content: center; justify-items: center; gap: 10px; text-align: center; } .first h1 { font: 800 44px var(--head); margin-top: 10px; } .first p { font-size: 18px; max-width: 34ch; } .first div { display: flex; gap: 8px; margin-top: 16px; } .first .raised { background: var(--on-sky); color: var(--sky); }
</style>
