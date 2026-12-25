<script>
  import Animator from "./Animator.svelte";
  import Chat from "./Chat.svelte";
  import Icon from "./Icon.svelte";
  import Script from "./Words.svelte";
  import { fonts, loadFonts } from "./elements.svelte.js";
  import Num from "./Num.svelte";
  import Transport from "./Transport.svelte";
  import Join from "./Join.svelte";
  import Stage from "./Stage.svelte";
  import Add from "./Add.svelte";
  import Canvas from "./Canvas.svelte";
  import Layers from "./Layers.svelte";
  import ClipPanel from "./ClipPanel.svelte";
  import { exportVideo, sync, tlx, copy as seqCopy } from "./seq.svelte.js";
  import { float } from "./pop.js";
  import { preview, mixer } from "./seq.svelte.js";
  import { lim, r3, pts, withPts, view, moving, shaped, paintUp, hidden } from "./layers.js";
  // Videos: the shorts, clips and topic videos cut from the recording. Each is a title and
  // stretches of the recording in order; it plays here straight from the recording, as it
  // will be exported, and is exported on its own or with the rest.
  import { onMount, untrack } from "svelte";
  import { app, ui, audio, clock, api, fail, toast, start, show, change, sendAsk, loadVideos, keepVideo, wantPicture, short, canAsk, typingIn, letGo, seekTo, doing, saveSeq, stop, exporting } from "./core.svelte.js";

  // The frames a video can be made in.
  const SIZES = [["1920x1080", "1920 × 1080, wide"], ["1280x720", "1280 × 720, wide"], ["3840x2160", "3840 × 2160, 4K"], ["1080x1920", "1080 × 1920, upright"], ["1080x1080", "1080 × 1080, square"], ["1080x1350", "1080 × 1350, portrait"]];
  const setSeq = patch => saveSeq({ ...seqCopy(), ...patch });
  const KINDS = [["short", "Shorts"], ["clip", "Clips"], ["topic", "Topics"]];
  const STATE = { new: ["stale", "not exported"], changed: ["stale", "changed"], exported: ["done", "exported"] };
  let V = $derived(app.V), P = $derived(app.P), busy = $derived(!!app.job?.running);
  // An export of videos: more can be added while it runs, several are made at once.
  let batching = $derived(!!app.job?.running && app.job.kind === "videos");
  let batch = $derived(app.job?.kind === "videos" ? app.job.batch ?? [] : []);
  const inBatch = id => (batching ? batch.find(e => e.id === id && ["waiting", "preparing", "making"].includes(e.state)) : undefined);
  const EXPORT_STATES = { waiting: "Waiting", done: "Done", failed: "Failed", stopped: "Stopped" };
  const progress = e => (e.state === "making" ? "Exporting " : e.state === "preparing" ? "Preparing " : "") + (["making", "preparing"].includes(e.state) ? Math.round(e.fraction * 100) + "%" : EXPORT_STATES[e.state]);
  let hidden_batch = $state(0); // the job whose finished list was put away
  let items = $derived(V?.items ?? []);
  // What the list shows: the kinds and the states ticked in the filter; none ticked, all.
  const FILTERS = [["kind", KINDS], ["state", [["new", "Not exported"], ["changed", "Changed"], ["exported", "Exported"]]]];
  let only = $state(JSON.parse(localStorage.getItem("vfilter") || "[]"));
  let shown = $derived(items.filter(x => x.item.kind === "full" || FILTERS.every(([key, list]) => {
    const on = list.filter(([k]) => only.includes(k)).map(([k]) => k);
    return !on.length || on.includes(key === "kind" ? x.item.kind : x.state);
  })));
  function filterBox(e) {
    const r = e.currentTarget.getBoundingClientRect();
    float(FILTERS.map(([key, list]) => `<h5>${key === "kind" ? "Kind" : "State"}</h5>` + list.map(([k, name]) => `<label><input type="checkbox" value="${k}" ${only.includes(k) ? "checked" : ""}> ${name}</label>`).join("")).join(""), "filters", () => [r.left, r.bottom + 4], el =>
      el.addEventListener("change", () => { only = [...el.querySelectorAll("input:checked")].map(i => i.value); localStorage.setItem("vfilter", JSON.stringify(only)); }));
  }
  let sel = $derived(items.find(x => x.item.id === ui.video) ?? null);
  $effect(() => { if (!sel && items.length) ui.video = items[0].item.id; });
  // While the video is being made an export can be asked for: it runs when that ends.
  let remaking = $derived(!!app.job?.running && ["video", "preview"].includes(app.job.kind));
  let made = $derived(remaking ? Math.round(app.job.fraction * 100) : 0);
  let todo = $derived(items.filter(x => x.state !== "exported" && !x.errors.length && !inBatch(x.item.id)));
  const stand = x => (x.errors.length ? ["failed", "cannot export"] : STATE[x.state]);
  const version = x => encodeURIComponent(x.item.slug + x.length + x.state);

  /* ---- the player: the recording, played through the video's stretches ---- */
  const about = () => (sel ? { id: sel.item.id, at: +pos.toFixed(1), layer: layers?.[ly]?.name || undefined } : null); // for Claude: what is open here
  let round = $state(false); // at its end the video plays again
  let sv = $state(), scrub = $state(false); // the small copy of the picture, and whether it shows
  let vids = $state([]), front = $state(0), free = $state(false), playing = $state(false), pos = $state(0), source = $state(0);
  // The full video of a recording of sound alone is a canvas: its timeline, drawn live as in
  // Audio and played by the same player, with nothing to render.
  // Every video is worked on over a canvas. Beside it, the preview: the video as it will be,
  // switched off when not wanted. The full video of sound alone has none: its canvas is it.
  let under = $state();
  let board = $derived(!!sel && (!!P?.picture || !!app.Q?.seq.clips.length));
  let previewable = $derived(!!sel && !!up && (sel.item.kind !== "full" || !!P?.picture));
  let beside = $state(localStorage.getItem("vpreview") !== "off");
  const showBeside = on => { beside = on; localStorage.setItem("vpreview", on ? "on" : "off"); };
  // Whether the canvas is what plays (the recording's sound), else the preview's player does
  // and the canvas goes where it is.
  let canvas = $derived(board && sel.item.kind === "full" && !(previewable && beside));
  $effect(() => { // the recording under the canvas, in step with the player
    if (!board || !under) return;
    let id; const step = () => { id = requestAnimationFrame(step); sync(under, audio.currentTime, canvas ? !audio.paused : playing); };
    step(); return () => cancelAnimationFrame(id);
  });
  let mirrored = null; // where the canvas was last put by the preview
  function mirror(t) {
    if (!board) return;
    if (mirrored != null && Math.abs(audio.currentTime - mirrored) > 0.1) seekSource(audio.currentTime); // moved on the timeline
    else if (Math.abs(audio.currentTime - t) > 0.02) audio.currentTime = t;
    mirrored = audio.currentTime;
  }
  let vid = $derived(canvas ? audio : vids[front]);
  $effect(() => { ui.board = board; return () => (ui.board = false); });
  $effect(() => { ui.canvas = canvas; if (canvas) for (const v of vids) v?.pause(); return () => { if (ui.canvas) audio.pause(); ui.canvas = false; }; });
  let slot = $state();
  let shelf = $state("videos"); // the left column: the videos, or what can be put on the canvas
  const SHELF = [["videos", "Videos"], ["text", "Text"], ["shapes", "Shapes"], ["stickers", "Stickers"], ["overlays", "Overlays"], ["media", "Media"], ["saved", "Library"], ["layers", "Layers"]];
  // Under the canvas: the timeline, the video's stretches, or its words.
  const DOCK = [["timeline", "Timeline"], ["stretches", "Stretches"], ["transcript", "Transcript"]];
  let under_tab = $state(DOCK.some(([k]) => k === localStorage.getItem("vdock")) ? localStorage.getItem("vdock") : "timeline");
  let bottom = $derived(board || under_tab !== "timeline" ? under_tab : "stretches");
  // The words as running text to cut and fix, or line by line as in Audio.
  let reading = $state(localStorage.getItem("vreading") || "paragraph");
  let byLine = $derived(bottom === "transcript" && reading === "lines");
  $effect(() => { ui.scriptInVideo = byLine; return () => (ui.scriptInVideo = false); });
  const toShelf = k => (shelf = k);
  function dockSize(e) {
    const y0 = e.clientY, h0 = tlx.dock;
    const move = ev => { tlx.dock = Math.round(Math.max(150, Math.min(innerHeight - 300, h0 - (ev.clientY - y0)))); };
    addEventListener("pointermove", move);
    addEventListener("pointerup", () => { removeEventListener("pointermove", move); localStorage.setItem("vdock-h", tlx.dock); }, { once: true });
  }
  $effect(() => { ui.tlSlot = slot ?? null; return () => (ui.tlSlot = null); });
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
    if (canvas) { // the player skips what is cut by itself: only where it is is followed here
      if (!snd?.paused) snd?.pause();
      const t = audio.currentTime, cs = cuts(), i = cs.findIndex(c => t < c.end);
      source = t; playing = !audio.paused; free = false;
      at = cur = Math.max(0, i < 0 ? cs.length - 1 : i);
      pos = cs.length ? before(at) + Math.max(0, Math.min(cs[at].end, t) - cs[at].start) / cs[at].speed : 0;
      return;
    }
    hear();
    if (!vid) return;
    if (cur !== at) cur = at;
    // While the picture is still finding a place, its small copy shows it: that one is there at once.
    const lag = !!sv && sv.readyState >= 1 && vid.seeking;
    if (lag && !sv.seeking && Math.abs(sv.currentTime - vid.currentTime) > 0.04) sv.currentTime = vid.currentTime;
    if (scrub !== lag) scrub = lag;
    paint(); ready();
    const cs = cuts(), t = vid.currentTime; source = t; playing = !vid.paused;
    mirror(t);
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
  let cv = $state(), work = $state(null), ly = $state(0), kp = $state(0), mid = $state("stretches"), peek = null; // ...; the key in hand; what the middle shows // the layers while one is dragged; the layer in hand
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
  function animate() { under_tab = "stretches"; localStorage.setItem("vdock", under_tab); mid = "animate"; if (free) seekItem(pos); }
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
    const base = $state.snapshot(layers), P0 = pts(base[k]), pi = which === "to" ? (mid === "animate" ? Math.min(kp, P0.length - 1) : 0) : which;
    const slides = P0.some(p => JSON.stringify(p.to) !== JSON.stringify(P0[0].to));
    const r0 = { ...(which === "to" ? P0[pi].to : P0[which].r) }, x0 = e.clientX, y0 = e.clientY;
    const west = corner?.includes("w"), north = corner?.includes("n"), right = r0.x + r0.w, bottom = r0.y + r0.h;
    const full = fills(base), first = which === 0; // the first cut gives the layer its shape
    el.setPointerCapture(e.pointerId); work = base; peek = which === "to" && mid !== "animate" ? null : P0[pi].at;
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
  let side = $state(localStorage.getItem("vside") || "video"); // which tab of the right pane
  const PROPS = [["clip", "Clip"], ["video", "Video"], ["captions", "Captions"], ["keys", "Keys"], ["upright", "Upright"], ["details", "Details"], ["chat", "Chat"]];
  let last = "video"; // the tab to go back to when the clip is let go
  function pickSide(k) { side = k; if (k !== "clip") { last = k; localStorage.setItem("vside", k); } }
  $effect(() => { if (tlx.clip && board) side = "clip"; else if (untrack(() => side) === "clip") side = last; });
  function off(k) { // why a tab has nothing to offer, when it has not
    if (k === "clip") return board && tlx.clip ? "" : "Pick something on the canvas or the timeline first";
    if (k === "keys") return !V?.picture || (burn && !burn.keys.length) ? "No key presses were recorded in this video" : "";
    if (k === "captions") return burn && !burn.words.length && !burn.captions.length ? "No words to caption" : "";
    if (k === "upright") return V?.picture ? "" : "There is no camera or screen picture to frame";
    return "";
  }
  let tabNow = $derived(!sel ? "chat" : off(side) ? "video" : side);
  function key(e) {
    if (typingIn(e) || e.ctrlKey || e.metaKey || e.altKey || !vid || canvas) return; // on the canvas the keys are Audio's
    const k = e.key.toLowerCase(), move = d => { vid.currentTime = Math.max(0, Math.min(V.duration, vid.currentTime + d)); };
    if (k === " " || k === "k") toggle();
    else if (k === "arrowleft" || k === "j") move(e.shiftKey ? -5 : -1);
    else if (k === "arrowright" || k === "l") move(e.shiftKey ? 5 : 1);
    else if (k === ",") { vid.pause(); move(-1 / 30); } else if (k === ".") { vid.pause(); move(1 / 30); }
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
    const got = await keepVideo({ id: "", kind: "clip", title: "Untitled", slug: "", ranges: [{ start: +t.toFixed(2), end: +Math.min(t + 30, V.duration).toFixed(2), speed: 1 }], keys_overlay: true, captions: true });
    if (got) ui.video = got.items[got.items.length - 1].item.id;
  }
  const addRange = () => save({ ranges: [...sel.item.ranges, { start: +source.toFixed(2), end: +Math.min(source + 10, V.duration).toFixed(2), speed: 1 }] });
  async function remove() { try { app.V = await api("api/videos", { remove: sel.item.id }); } catch (e) { fail(e); } }
  const exportThese = ids => { if (remaking) ui.next = ids; else start("api/videos/export", { ids }); };
  const find = () => sendAsk(app.Prompts.find(p => p.id === "first0")?.text ?? "Find the shorts, clips and topic videos in this recording. Frame every short with layers.");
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
    const got = await keepVideo({ ...sel.item, id: "", slug: "", title: sel.item.title + " copy", kind: sel.item.kind === "full" ? "topic" : sel.item.kind }); // a copy of the full video is a work of its own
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
  let cap = $derived(burn?.captions.find(c => pos >= c[0] && pos < c[1]));
  let capWords = $derived(cap ? burn.words.filter(w => w[0] >= cap[0] - 0.0005 && w[0] < cap[1]) : []); // the caption word by word
  let saying = $derived(Math.max(0, capWords.findLastIndex(w => w[0] <= pos)));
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
  let pressed = $derived(burn?.keys.filter(l => pos >= l.start && pos < l.end) ?? []);
  // How captions look: a skin, how the word being said stands out, and where they sit.
  const SKINS = [["plain", "Plain"], ["box", "Boxed"], ["big", "Big"], ["yellow", "Yellow"]];
  const LIGHTS = [["", "Off"], ["colour", "Colour"], ["box", "Back"], ["pop", "Pop"], ["underline", "Line"]];
  const PLACES = [["top", "Top"], ["middle", "Middle"], ["bottom", "Bottom"]];
  const KSKINS = [["boxed", "Boxed"], ["plain", "Plain"], ["big", "Big"]];
  const CORNERS = ["top-left", "top", "top-right", "left", "middle", "right", "bottom-left", "bottom", "bottom-right"];
  const skinOf = it => (it.caption_skin === "words" ? "big" : it.caption_skin ?? "plain"); // "words" is the old name of big with a highlight
  const lightOf = it => it.caption_highlight ?? (it.caption_skin === "words" ? "colour" : "");
  const capLook = change => { const it = sel.item, k = change.skin ?? skinOf(it), h = change.light ?? lightOf(it); return save({ caption_skin: k === "plain" ? undefined : k, caption_highlight: h || undefined }); };
  onMount(() => { loadFonts().catch(() => {}); });
  // Captions and keys moved, sized and set in another face by hand (see ac-render's `Tune`).
  const FACES = ["Segoe UI", "Arial", "Arial Black", "Bahnschrift", "Calibri", "Comic Sans MS", "Consolas", "Georgia", "Impact", "Nirmala UI", "Trebuchet MS", "Verdana"];
  let held_tune = $state(null); // { key, t } while it is dragged
  const tuneOf = key => (held_tune?.key === key ? held_tune.t : sel?.item[key]) ?? {};
  const tuneStyle = t => `${t.at ? `left:${t.at[0] * 100}%;top:${t.at[1] * 100}%;` : ""}--k:${t.scale ?? 1};${t.font ? `font-family:'${t.font}'` : ""}`;
  function setTune(key, patch) {
    const t = { ...sel.item[key], ...patch };
    for (const k of Object.keys(t)) if (t[k] === undefined || t[k] === "" || (k === "scale" && t[k] === 1)) delete t[k];
    return save({ [key]: Object.keys(t).length ? t : undefined });
  }
  function dragText(e, key) {
    if (e.button) return; e.preventDefault(); e.stopPropagation();
    const el = e.target.closest(".key, .cap"), frame = el.closest(".burn").getBoundingClientRect(), r = (key === "keys_tune" ? e.currentTarget.classList.contains("tuned") ? e.currentTarget : el : el).getBoundingClientRect();
    const mx = r.left + r.width / 2, my = r.top + r.height / 2, x0 = e.clientX, y0 = e.clientY;
    const near = v => (Math.abs(v - 0.5) < 0.012 ? 0.5 : +Math.max(0, Math.min(1, v)).toFixed(3));
    const move = ev => { held_tune = { key, t: { ...sel.item[key], at: [near((mx + ev.clientX - x0 - frame.left) / frame.width), near((my + ev.clientY - y0 - frame.top) / frame.height)] } }; };
    addEventListener("pointermove", move);
    addEventListener("pointerup", () => { removeEventListener("pointermove", move); if (held_tune) setTune(key, held_tune.t).then(() => (held_tune = null)); }, { once: true });
  }
  function sizeText(e, key) { e.preventDefault(); setTune(key, { scale: +Math.max(0.4, Math.min(3, (sel.item[key]?.scale ?? 1) * (e.deltaY < 0 ? 1.08 : 1 / 1.08))).toFixed(2) }); }
  function toLine(c) { const i = cuts().findIndex(k => c.e > k.start && c.s < k.end); at = Math.max(0, i); free = false; vid.currentTime = Math.max(c.s, cuts()[at].start); }
</script>

<svelte:document onkeydown={key} onselectionchange={picked} />

{#snippet burnt(upright)}
  {#if burn && sel && !free}
    {@const it = sel.item}
    {@const hl = lightOf(it)}
    <div class="burn k-{it.keys_place ?? 'bottom-left'}" class:up={upright}>
      {#if it.keys_overlay && pressed.length}
        {@const t = tuneOf("keys_tune")}
        <!-- svelte-ignore a11y_no_static_element_interactions -->
        <div class="keysbox" class:tuned={!!t.at} style={tuneStyle(t)} title="Drag to move; the wheel sizes it" onpointerdown={e => dragText(e, "keys_tune")} onwheel={e => sizeText(e, "keys_tune")}>
          {#each pressed as l}<span class="key {it.keys_skin ?? 'boxed'}" class:chip={l.style === "Chip"} style:--slot={l.slot}>{l.text}</span>{/each}
        </div>
      {/if}
      {#if it.captions && cap}
        {@const t = tuneOf("caption_tune")}
        <!-- svelte-ignore a11y_no_static_element_interactions -->
        <span class="cap {skinOf(it)} at-{it.caption_place ?? 'bottom'} hl-{hl}" class:tuned={!!t.at} style={tuneStyle(t)} title="Drag to move; the wheel sizes it" onpointerdown={e => dragText(e, "caption_tune")} onwheel={e => sizeText(e, "caption_tune")}>{#if hl}{#each capWords as w, i}<i class:on={i === saying}>{w[1]}</i>{" "}{/each}{:else}{cap[2]}{/if}</span>{/if}
    </div>
  {/if}
{/snippet}

{#snippet halt(cls)}{#if exporting()}<button class={cls} title="Stop the export here. What is done is kept." onclick={stop}>Stop{batching ? "" : ` ${Math.round(app.job.fraction * 100)}%`}</button>{/if}{/snippet}
{#snippet corners(k, which)}{#each ["nw", "ne", "sw", "se"] as c}<!-- svelte-ignore a11y_no_static_element_interactions --><i class={c} onpointerdown={e => grab(e, k, which, c)}></i>{/each}{/snippet}

<section class="old" id="videos">
  <nav class="vrail" aria-label="Tools">
    {#each SHELF as [k, name]}<button aria-current={shelf === k} disabled={k !== "videos" && !board} onclick={() => toShelf(k)}><Icon name={k === "saved" ? "library" : k} size={20} /><span>{name}</span></button>{/each}
  </nav>
  <div class="vlist">
    {#if board && shelf !== "videos"}<h3 class="shelfname">{SHELF.find(x => x[0] === shelf)[1]}</h3>{#if shelf === "layers"}<Layers />{:else}<Add tab={shelf} />{/if}{:else}
    <div class="vhead"><h3>Videos <small>{shown.length}{shown.length < items.length ? ` of ${items.length}` : ""}</small></h3>
      <button class="ib" class:on={only.length} aria-label="Filter" title="Filter the videos" onclick={filterBox}><Icon name="filter" size={16} /></button></div>
    <div class="vrows">
      {#each shown as x (x.item.id)}
        {@const [cls, text] = stand(x)}
        <button class="vrow" data-video={x.item.id} aria-current={x.item.id === ui.video} onclick={() => (ui.video = x.item.id)}>
          {#if x.thumb}<img src="media/thumb/{x.item.id}?v={version(x)}" alt="">{:else}<span class="ph"></span>{/if}
          <span><b>{x.item.title}</b><small>{x.item.kind === "full" ? "full video" : x.item.kind} · {clock(x.length, 0)}</small><span class="state {cls}">{text}</span></span>
        </button>
      {:else}
        <div class="empty">{items.length ? "None of this kind." : "No videos yet."}</div>
      {/each}
    </div>
    {#if batch.length && (batching || (hidden_batch !== app.job.id && batch.some(e => e.state === "failed")))}
      <div class="vbatch">
        <div class="vbatchhead"><b>{batching ? "Exporting" : "Export finished"}</b><small>{batch.filter(e => e.state === "done").length} of {batch.length} done</small><span class="grow"></span>
          {#if !batching}<button class="tx" onclick={() => (hidden_batch = app.job.id)}>Clear</button>{/if}</div>
        {#each batch as e (e.id)}
          <button class="vjob {e.state}" title={e.error ?? "Open this video"} onclick={() => (ui.video = e.id)}>
            <span>{items.find(x => x.item.id === e.id)?.item.title ?? e.id}</span><small class="mono">{progress(e)}</small>
            <i style:width="{["stopped", "failed"].includes(e.state) ? 0 : e.fraction * 100}%"></i>
          </button>
        {/each}
      </div>
    {/if}
    <div class="vfoot">
      <button class="btn small" disabled={!V?.ready} onclick={fresh}>New</button>
      <button class="btn small" disabled={busy || !canAsk() || !V?.ready} title="Finds shorts, clips and topic videos in the recording" onclick={find}>Find</button>
      <span class="grow"></span>
      {@render halt("btn small")}
      <button class="btn small" class:primary={todo.length} disabled={(busy && !remaking && !batching) || !todo.length || !!ui.next} title={remaking ? "Exports when the video is made" : batching ? "Adds them to the export that is running" : null} onclick={() => exportThese(todo.map(x => x.item.id))}>{ui.next ? `Queued ${made}%` : `Export ${todo.length || ""}`}</button>
    </div>
    {/if}
  </div>

  {#if V && !V.ready}
    <div class="vstage"><div class="empty"><p>The recording has to be prepared before videos can be cut from it.</p><button class="btn" onclick={() => show("prepare")}>Prepare</button></div></div>
  {:else if V}
    <div class="vstage" class:oncanvas={board}>
      <div class="vscreen" class:two={!!up && !board} class:both={board && previewable && beside}>
        {#if board}
          <div class="canvas">
            <Canvas size={app.Q.seq.size}>{#if P.picture}<video class="under" bind:this={under} src="media/video?v={encodeURIComponent(P.name)}" muted preload="auto" disablepictureinpicture></video>{/if}<Stage live view="videos" />{@render burnt(false)}</Canvas>
          </div>
        {/if}
        <!-- svelte-ignore a11y_media_has_caption -->
        <div class="preview" hidden={board && !(previewable && beside)}>
        <!-- Beside the canvas the picture is there already; it shows here only to cut layers from. -->
        <div class="vframe" hidden={board && !(layers && !single)} style:--aspect={V.picture ? (V.aspect ?? 16 / 9) : 16 / 9}>
          {#each [0, 1] as i}<video muted class:waits={i !== front} disablepictureinpicture disableremoteplayback controlslist="nodownload noremoteplayback noplaybackrate" bind:this={vids[i]} {src} preload="auto" onclick={toggle} onloadedmetadata={() => i === front && loaded()} onseeking={() => i === front && seeked()}></video>{/each}
          <audio bind:this={snd} src={audio.src} preload="auto"></audio>
          {#if ui.scrub && ui.pic === "ok"}<video class="scrubpic" bind:this={sv} src="media/scrub?v={encodeURIComponent(P.name)}" muted preload="auto" disablepictureinpicture disableremoteplayback hidden={!scrub}></video>{/if}
          {#if !up}{@render burnt(false)}{/if}
          {#if layers && ui.pic === "ok"}
            {#each layers as l, k}
              {@const P = pts(l)}
              {#each k === ly ? P : P.slice(0, 1) as p, i}
                <!-- svelte-ignore a11y_no_static_element_interactions -->
                <div class="lay" class:away={!here(l)} class:on={k === ly && i === Math.min(kp, P.length - 1)} class:end={i > 0} style={pct(p.r)} title="{l.name || "part"}: what is cut from the picture{P.length > 1 ? (i ? " at " + clock(p.at * len, 1) : " as the stretch begins") : ""}. Drag it; drag a corner to resize." onpointerdown={e => grab(e, k, i)}>
                  <small>{single ? "" : `${k + 1} `}{single ? "" : l.name}{k === ly && P.length > 1 ? " · " + (i ? clock(p.at * len, 1) : "start") : ""}</small>{#if !single}{@render corners(k, i)}{/if}</div>
              {/each}
              {#if k === ly && moving(l)}<i class="lay ghost" style={pct(view(l, prog).r)}></i>{/if}
            {/each}
          {:else if up && !up.fit && ui.pic === "ok"}
            <i class="shade" style:left="0" style:width="{left}%"></i><i class="shade" style:left="{left + win}%" style:right="0"></i>
            <!-- svelte-ignore a11y_no_static_element_interactions -->
            <div class="window" title="What the upright video shows. Drag it." style:left="{left}%" style:width="{win}%"
              onpointerdown={e => { e.currentTarget.setPointerCapture(e.pointerId); slide(e); }} onpointermove={e => e.buttons && slide(e)} onpointerup={slid}></div>
          {/if}
          {#if P.videos_draft}<div class="small" title="An export makes what it uses at full size">{making >= 0 ? `Updating the small preview, ${making}%` : "Small preview"}</div>{/if}
          {#if ui.pic === "making"}<div class="wait">Getting the picture ready{app.job?.kind === "picture" && app.job.fraction ? " " + Math.round(app.job.fraction * 100) + "%" : ""}. This happens once for a recording.</div>{/if}
        </div>
        {#if up}
          <div class="upframe" title="The video as it will be">
            <canvas bind:this={cv} width={W} height={H} onpointerdown={pan}></canvas>
            {@render burnt(true)}
            {#each layers ?? [] as l, k}
              <!-- svelte-ignore a11y_no_static_element_interactions -->
              <div class="lay" class:away={!here(l)} class:on={k === ly} style={pct(k === ly && mid === "animate" ? pts(l)[Math.min(kp, pts(l).length - 1)].to : view(l, prog).to)} title={single ? "Drag the picture to choose what shows" : `${l.name || "part"}: its place in the video${mid === "animate" ? " at the key in hand" : ""}. Drag it; drag a corner to resize.`} onpointerdown={e => (single ? grab(e, k, mid === "animate" ? Math.min(kp, pts(l).length - 1) : 0, undefined, true) : grab(e, k, "to"))}>
                {#if !single}{@render corners(k, "to")}{/if}</div>
            {/each}
          </div>
        {/if}
        </div>
      </div>
      <div class="vbar">
        {#if canvas}<Transport />{:else}<button class="play" aria-label={playing ? "Pause" : "Play"} title="Play or pause (Space)" onclick={toggle}><svg width="14" height="14" viewBox="0 0 18 18"><path d={playing ? "M3 2h4v14H3zM11 2h4v14h-4z" : "M4 2l12 7-12 7z"} /></svg></button>{/if}
        <div class="clock"><b class="mono">{clock(sel && !free ? pos : source)}</b><small>{sel && !free ? "of " + clock(sel.length) : "in the recording"}</small></div>
        {#if sel}<input type="range" class="grow" min="0" max={sel.length} step="0.05" value={free ? 0 : pos} aria-label="Where in the video" oninput={e => seekItem(+e.target.value)}>{:else}<span class="grow"></span>{/if}
        <button class="tx" aria-pressed={round} title="At its end the video plays again" onclick={() => (round = !round)}>Loop</button>
        {#if board && previewable}<button class="tx" aria-pressed={beside} title="The video as it will be, beside the canvas" onclick={() => showBeside(!beside)}>Preview</button>{/if}
        {#if P.picture && board && sel?.item.kind === "full"}<button class="tx" disabled={app.job?.running} title="The whole edit with what is on the canvas, at full size. The Export on the right leaves the canvas out of a camera recording." onclick={exportVideo}>Export with canvas</button>{/if}
      </div>
      <div class="vdock" style:height="{tlx.dock}px">
        <!-- svelte-ignore a11y_no_static_element_interactions -->
        <div class="vdockgrip" title="Drag to resize" onpointerdown={dockSize}></div>
        <div class="vdocktabs" role="tablist">
          {#each DOCK as [k, name]}
            <button role="tab" aria-selected={bottom === k} disabled={k === "timeline" && !board} onclick={() => { under_tab = k; localStorage.setItem("vdock", k); }}>{name}</button>
          {/each}
          <span class="grow"></span>
          {#if bottom === "transcript"}<div class="seg">{#each [["paragraph", "Paragraph"], ["lines", "Lines"]] as [k, name]}<button aria-pressed={reading === k} onclick={() => { reading = k; localStorage.setItem("vreading", k); }}>{name}</button>{/each}</div>{/if}
        </div>
      <div class="vtimeline" bind:this={slot} hidden={bottom !== "timeline"}></div>
      <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
      <div class="vstrip" hidden={bottom !== "stretches"} title="The whole recording. Click to look anywhere in it." onclick={e => { const r = e.currentTarget.getBoundingClientRect(); seekSource(((e.clientX - r.left) / r.width) * V.duration); }}>
        {#each items as x}{#each x.cuts as c}<i class:on={x === sel} style:left="{(c.start / V.duration) * 100}%" style:width="{((c.end - c.start) / V.duration) * 100}%"></i>{/each}{/each}
        <b style:left="{(source / V.duration) * 100}%"></b>
      </div>
      {#if byLine}<Script head={false} />{/if}
      <div class="vwork" hidden={bottom === "timeline" || byLine}>
        {#if sel}
          {#each sel.errors as e}<p class="note bad">{e}</p>{/each}
          {#if bottom === "stretches"}
          <div class="vtl" title="The video's stretches in order">
            <!-- svelte-ignore a11y_no_static_element_interactions -->
            <div class="track" bind:this={track} title="Press or drag along the stretches to move through the video" onpointerdown={scrubTrack}>{#each sel.cuts as c, i}<button class:on={i === cur && !free} style:flex-grow={span(c)} onclick={e => { if (!e.detail && !trimmed) seekItem(before(i)); }}>{i + 1}<small>{trimmed?.i === i ? clock(trimmed.t) : clock(span(c), 0) + (c.speed !== 1 ? " · " + c.speed + "x" : "")}</small>
              <!-- svelte-ignore a11y_no_static_element_interactions -->
              <i class="edge l" title="Drag to move where it starts" onpointerdown={e => trim(e, i, "start")}></i><!-- svelte-ignore a11y_no_static_element_interactions --><i class="edge r" title="Drag to move where it ends" onpointerdown={e => trim(e, i, "end")}></i></button>{/each}</div>
            {#if !free && sel.length}<b style:left="{head}px"></b>{/if}
          </div>
          {#if up && !up.fit && !free}<div class="seg vmid"><button aria-pressed={mid === "stretches"} onclick={() => (mid = "stretches")}>Stretches</button><button aria-pressed={mid === "animate"} title="How the layers move while a stretch plays: zoom, pan, hold" onclick={() => (mid = "animate")}>Animate</button></div>{/if}
          {#if mid === "animate" && up && !up.fit && !free && shot.length}
          <Animator layers={shot} bind:ly={() => Math.max(0, shot.indexOf(layers?.[ly])), v => (ly = Math.max(0, (layers ?? shot).indexOf(shot[v])))} bind:kp {prog} length={len} stretch={cur + 1} own={false} canOwn={false} onown={() => ownLayers(!ownHere)} onseek={f => seekItem(before(cur) + lim(f, 0, 0.995) * len)} onkeep={list => keepShot(list).then(() => (work = null))} ontry={list => (work = merged(list))} />
          {:else}
          {#each sel.item.ranges as r, i}
            {@const c = sel.cuts[i]}
            <div class="vrange">
              <span class="mono n">{i + 1}</span>
              <input type="text" value={clock(r.start)} aria-label="Start" onchange={e => typed(i, "start", e)}>
              <button class="tx" title="Start at the playhead" onclick={() => setRange(i, { start: +source.toFixed(2) })}>In</button>
              <input type="text" value={clock(r.end)} aria-label="End" onchange={e => typed(i, "end", e)}>
              <button class="tx" title="End at the playhead" onclick={() => setRange(i, { end: +source.toFixed(2) })}>Out</button>
              <select aria-label="Speed" value={r.speed} onchange={e => setRange(i, { speed: +e.target.value })}>{#each [...new Set([1, 1.5, 2, 4, 8, r.speed])].sort((a, b) => a - b) as s}<option value={s}>{s}x</option>{/each}</select>
              <span class="grow mono len">{c ? clock(span(c)) : ""}</span>
              <button class="tx" disabled={!c} onclick={() => { seekItem(before(i)); vid.play(); }}>Play</button>
              <button class="tx" aria-label="Take this stretch out" disabled={sel.item.ranges.length < 2} onclick={() => save({ ranges: sel.item.ranges.filter((_, n) => n !== i) })}>×</button>
            </div>
          {/each}
          <div class="vrange"><button class="btn small" title="A stretch that starts at the playhead" onclick={addRange}>Add</button>
            <button class="btn small" title="The stretch at the playhead becomes two (S)" disabled={free} onclick={split}>Split</button>
            <span class="grow"></span>{#each sel.warnings as w}<small class="warn">{w}</small>{/each}</div>
          {/if}
          {:else}
          {#if pick}<!-- svelte-ignore a11y_no_static_element_interactions --><div class="vpick" style:left="{pickAt[0]}px" style:top="{pickAt[1]}px" onmousedown={e => e.preventDefault()}>
            {#if pickHas[1]}<button class="btn small" title="These words are in the video again. {clock(pick[0])} to {clock(pick[1])}" onclick={putBack}>Put back</button>{/if}
            {#if pickHas[0]}<button class="btn small" title="These words go out of the video: the stretch is split around them. {clock(pick[0])} to {clock(pick[1])}" onclick={cutOut}>Cut</button>
            <button class="tx" title="The video becomes these words alone" onclick={keepOnly}>Keep only</button>{/if}</div>{/if}
          {#if joint}<Join {...joint} {source} label="{join + 1} | {join + 2}" onchange={trimJoin} onplay={hearJoin} onseek={joinSeek} onloop={joinLoop} onclose={() => { join = null; loopAt = null; }} />{/if}
          {#key rev}
          <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
          <div class="vlines" bind:this={linesEl} contenteditable="plaintext-only" spellcheck="false" role="textbox" tabindex="0" aria-multiline="true" aria-label="The words of the video"
            title="Click a word to hear from it, a cut one to trim its cut. Type or delete to fix the words. Select words to cut them from the video." onbeforeinput={guard} onkeydown={wordsKey} onpointerdown={() => (fixing = false)} ondblclick={e => { const w = e.target.closest(".w"); if (w) getSelection().selectAllChildren(w); }} onblur={() => { fixing = false; keepWords(); }}>
            {#each lines as c (c.n)}<span class="ln" data-n={c.n} class:now={source >= c.s && source < c.e}>{#each c.w?.length ? c.w : [[c.t, c.s, c.e]] as w}<span class="w" class:out={!inVideo(w[1], w[2])} data-s={w[1]} data-e={w[2]} onclick={() => { if (!getSelection().isCollapsed) return; const j = inVideo(w[1], w[2]) ? -1 : joinOf((w[1] + w[2]) / 2); if (j >= 0) join = j; else toLine({ s: w[1], e: w[2] }); }}>{w[0]}</span>{" "}{/each}</span>{/each}
          </div>
          {/key}
          {/if}
        {:else}
          <div class="empty">No video open.</div>
        {/if}
      </div>
      </div>
    </div>

    {#snippet pick1(list, now, set)}<div class="seg s">{#each list as [k, t]}<button class="grow" aria-pressed={now === k} onclick={() => set(k)}>{t}</button>{/each}</div>{/snippet}
    {#snippet pVideo()}
      {@const it = sel.item}
      {@const [cls, text] = stand(sel)}
      {@const mine = inBatch(it.id)}
      <input type="text" aria-label="Title" value={it.title} maxlength="100" onchange={e => save({ title: e.target.value })}>
      {#if it.kind !== "full"}{@render pick1(KINDS.map(([k]) => [k, k]), it.kind, k => save(short({ ...it, kind: k, vertical: it.vertical && { ...it.vertical, off: k === "short" ? undefined : true } })))}{/if}
      <div class="row">
      <button class="btn wide" class:primary={sel.state !== "exported"} class:going={!!mine} style:--p="{(mine?.fraction ?? 0) * 100}%" disabled={(busy && !remaking && !batching) || !!mine || !!sel.errors.length || !!ui.next} title={remaking ? "Exports when the video is made" : batching ? "Adds it to the export that is running" : sel.file ? sel.folder : "This video alone"} onclick={() => exportThese([it.id])}>{mine ? progress(mine) : ui.next ? `Queued, video ${made}%` : "Export"}</button>
      {@render halt("btn")}
      </div>
      {#if sel.file}<a class="tx" href="media/video/{it.id}?v={version(sel)}" target="_blank" rel="noreferrer">Play the exported file</a>{/if}
      {#if app.Q}
        {@const q = app.Q.seq}
        <h4 title="How every export is made. A camera recording's shorts and clips keep its own size and frame rate.">Export as</h4>
        {#if it.vertical && !it.vertical.off}<div class="fv" title="What the upright preview shows is what is exported, whatever size the canvas is."><span>Size</span><span>Upright, 1080 × 1920</span></div>
        {:else}<label class="fv"><span>Size</span><select value={q.size.join("x")} onchange={e => setSeq({ size: e.target.value.split("x").map(Number) })}>
          {#if !SIZES.some(([v]) => v === q.size.join("x"))}<option value={q.size.join("x")}>{q.size.join(" × ")}</option>{/if}
          {#each SIZES as [v, name]}<option value={v}>{name}</option>{/each}</select></label>{/if}
        <label class="fv"><span>Frames a second</span><select value={q.fps} onchange={e => setSeq({ fps: +e.target.value })}>{#each [...new Set([24, 25, 30, 50, 60, q.fps])].sort((a, b) => a - b) as f}<option value={f}>{f}</option>{/each}</select></label>
        <label class="fv"><span>Format</span><select value={q.format ?? "mp4"} onchange={e => setSeq({ format: e.target.value === "mp4" ? undefined : e.target.value })}>
          <option value="mp4">MP4</option><option value="mov">MOV, and an MP4</option><option value="mkv">MKV, and an MP4</option><option value="webm">WebM, and an MP4</option><option value="gif">GIF, and an MP4</option></select></label>
      {/if}
      <div class="row"><span class="state {cls}" style="margin:0">{text}</span><span class="grow"></span><button class="tx" title="The same video once more, to try another cut of it" onclick={copy}>Duplicate</button>{#if sel.item.kind !== "full"}<button class="tx" onclick={remove}>Delete</button>{/if}</div>
    {/snippet}
    {#snippet tuneRows(key)}
      {@const t = sel.item[key] ?? {}}
      <label class="fv"><span>Typeface</span><select value={t.font ?? ""} onchange={e => setTune(key, { font: e.target.value })}><option value="">The theme's</option>{#each [...new Set([...fonts.burnable, ...FACES])] as f}<option value={f} style:font-family="'{f}'">{f}</option>{/each}</select></label>
      <div class="f"><span>Size</span><Num value={Math.round((t.scale ?? 1) * 100)} min={40} max={300} step={5} unit="%" base={100} onchange={v => setTune(key, { scale: v / 100 })} /></div>
      <p class="hint">Drag it on the picture to put it anywhere; the wheel over it sizes it.</p>
      {#if t.at || t.scale || t.font}<button class="tx" onclick={() => save({ [key]: undefined })}>Back to how it was</button>{/if}
    {/snippet}
    {#snippet pCaptions()}
      {@const it = sel.item}
      <div class="f"><span>Look</span>{@render pick1(SKINS, skinOf(it), k => capLook({ skin: k }))}</div>
      <div class="f"><span title="How the word being said stands out">Word</span>{@render pick1(LIGHTS, lightOf(it), k => capLook({ light: k }))}</div>
      <div class="f"><span>Place</span>{@render pick1(PLACES, it.caption_place ?? "bottom", k => save({ caption_place: k === "bottom" ? undefined : k, caption_tune: it.caption_tune && { ...it.caption_tune, at: undefined } }))}</div>
      {@render tuneRows("caption_tune")}
    {/snippet}
    {#snippet pKeys()}
      {@const it = sel.item}
      <div class="f"><span>Look</span>{@render pick1(KSKINS, it.keys_skin ?? "boxed", k => save({ keys_skin: k === "boxed" ? undefined : k }))}</div>
      <div class="f"><span>Place</span><div class="corners" role="group" aria-label="Where the keys sit">{#each CORNERS as c}<button aria-pressed={(it.keys_place ?? "bottom-left") === c} aria-label={c} title={c} onclick={() => save({ keys_place: c === "bottom-left" ? undefined : c, keys_tune: it.keys_tune && { ...it.keys_tune, at: undefined } })}></button>{/each}</div></div>
      {@render tuneRows("keys_tune")}
    {/snippet}
    {#snippet pFrame()}
      {@const it = sel.item}
      {@const kept = it.vertical.layers?.length ? true : undefined}
      {@const many = !!kept && !up.plain && !single}
      <div class="seg s" style="display:flex">
        <button class="grow" aria-pressed={!many && !it.vertical.fit} title="A window of the picture, full height. Drag it on the picture." onclick={() => single || save({ vertical: { ...it.vertical, fit: undefined, plain: kept } })}>A part</button>
        <button class="grow" aria-pressed={!many && !!it.vertical.fit} title="The whole picture, small, over a blur of itself" onclick={() => save({ vertical: { ...it.vertical, fit: true, plain: kept } })}>All of it</button>
        <button class="grow" aria-pressed={many} title="Parts of the picture, each placed in the frame: the screen above and the camera below, say" onclick={() => many || save({ vertical: { ...it.vertical, plain: undefined, layers: kept && !single ? it.vertical.layers : firstLayers() } })}>Layers</button>
      </div>
      {#if !up.fit}<button class="btn small" title="Move the framing while it plays: zoom, pan, hold" onclick={animate}>Animate</button>{/if}
      {#if layers && !single}
        <div class="layers" title={ownHere ? `The layers of stretch ${cur + 1}` : "The layers of the whole video"}>
        {#each layers.map((l, k) => [l, k]).reverse() as [l, k], d (k)}
          {#if held?.slot === d}<i class="dropline"></i>{/if}
          <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
          <div class="layrow" class:away={!here(l)} class:on={k === ly} class:lifted={held?.k === k} style:transform={held?.k === k ? `translateY(${held.dy}px) rotate(-1.5deg)` : null} data-k={k} title="{here(l) ? "" : "Not in this stretch. "}Slide it up to bring it in front of the others, down to send it behind" onclick={() => { ly = k; kp = 0; }} onpointerdown={e => lift(e, k)}>
            <span class="mono grip">{k + 1}</span><input type="text" aria-label="Layer name" value={l.name ?? ""} onchange={e => setLayer(k, { name: e.target.value })}>
            {#if l.picked}<small class="mono instr" title="The stretches it shows in">{sel.item.ranges.map((r, i) => (r.with?.includes(l.id) ? i + 1 : 0)).filter(Boolean).join(" ")}</small>{/if}
            <button class="tx icon" aria-pressed={!!l.only} aria-label="Hide in the other layers" title="Hide in the other layers: where another layer's cut covers this one's, it is painted over there. For the camera, so it is not seen twice." onclick={() => setLayer(k, { only: !l.only || undefined })}><svg width="14" height="14" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.3"><path d="M1.5 8s2.4-4.2 6.5-4.2S14.5 8 14.5 8s-2.4 4.2-6.5 4.2S1.5 8 1.5 8z" /><circle cx="8" cy="8" r="1.9" /><path d="M2.5 13.5l11-11" /></svg></button>
            <button class="tx icon" aria-label="Take this layer out" title="Take it out" disabled={layers.length < 2} onclick={() => keepLayers((fills(layers) ? filled : x => x)(layers.filter((_, i) => i !== k)))}>×</button>
          </div>
        {/each}
        {#if held?.slot === layers.length}<i class="dropline"></i>{/if}
        </div>
        <div class="row"><button class="btn small" title="Add a layer" onclick={addLayer}>+ Layer</button>
          {#if !fills(mine)}<button class="tx go" title="The layers leave some of the frame black. Each layer the full width, one under another; the cuts take the shapes of their places{layers.some(l => l.only) ? ', the hidden one keeping its own' : ''}" onclick={() => keepLayers(fillHere())}>Fill</button>{/if}
          </div>
        {#if sel.item.ranges.length > 1}
          {#if layers[ly]}{@const l = layers[ly]}<div class="f"><span title="The stretches {l.name || 'the chosen layer'} shows in. In the others it is hidden.">Stretch</span><div class="seg s wrap">
            <button aria-pressed={!l.picked} title="Every stretch, and any added later" onclick={() => showIn(null)}>A</button>
            {#each sel.item.ranges as r, i}<button aria-pressed={!!l.picked && !!r.with?.includes(l.id)} class:at={i === cur && !free} title="Stretch {i + 1}" onclick={() => showIn(i)}>{i + 1}</button>{/each}</div></div>{/if}
        {/if}
      {/if}
    {/snippet}
    {#snippet pText()}
      {@const it = sel.item}
      <label class="fv"><span title="What it opens on">Hook</span><input type="text" value={it.hook ?? ""} onchange={e => save({ hook: e.target.value || undefined })}></label>
      <label class="fv"><span>Description</span><textarea rows="3" value={it.description ?? ""} onchange={e => save({ description: e.target.value || undefined })}></textarea></label>
      <label class="fv"><span title="With commas between them">Tags</span><input type="text" value={it.tags?.join(", ") ?? ""} onchange={e => save({ tags: e.target.value.split(",").map(t => t.trim()).filter(Boolean) })}></label>
      <label class="fv"><span title="For yourself: not sent anywhere">Notes</span><textarea rows="2" value={it.notes ?? ""} onchange={e => save({ notes: e.target.value || undefined })}></textarea></label>
      {#if it.evidence?.length}<details class="why"><summary title="What it was picked for">Why{it.confidence != null ? ` · ${Math.round(it.confidence * 100)}%` : ""}</summary><ul>{#each it.evidence as e}<li>{e}</li>{/each}</ul></details>{/if}
    {/snippet}
    <div class="vright">
      <nav class="ptabs" role="tablist" aria-label="Properties">
        {#each PROPS as [k, name]}<button role="tab" aria-selected={tabNow === k} disabled={!!off(k)} title={off(k) || name} aria-label={name} onclick={() => pickSide(k)}><Icon name={k} size={18} /></button>{/each}
      </nav>
      <div class="pbody">
        <header><h3>{PROPS.find(x => x[0] === tabNow)[1]}</h3>
          {#if tabNow === "captions" && sel}<button class="switch" role="switch" aria-checked={!!sel.item.captions} aria-label="Captions" onclick={() => save({ captions: !sel.item.captions })}></button>{/if}
          {#if tabNow === "keys" && sel}<button class="switch" role="switch" aria-checked={!!sel.item.keys_overlay} aria-label="Keys" onclick={() => save({ keys_overlay: !sel.item.keys_overlay })}></button>{/if}
          {#if tabNow === "upright" && sel}<button class="switch" role="switch" aria-checked={!!up} aria-label="Upright" onclick={() => save({ vertical: sel.item.vertical ? { ...sel.item.vertical, off: up ? true : undefined } : { x: 0.5 } })}></button>{/if}
        </header>
        <div class="pane chat" class:away={tabNow !== "chat"}><Chat about={about} /></div>
        {#if tabNow === "clip"}<div class="insp"><ClipPanel /></div>
        {:else if tabNow !== "chat" && sel}
          <div class="pnbody">
            {#if tabNow === "video"}{@render pVideo()}
            {:else if tabNow === "captions"}{#if sel.item.captions}{@render pCaptions()}{:else}<p class="hint">Captions are off for this video. Switch them on above to set how they look.</p>{/if}
            {:else if tabNow === "keys"}{#if sel.item.keys_overlay}{@render pKeys()}{:else}<p class="hint">Pressed keys are not shown on this video. Switch them on above.</p>{/if}
            {:else if tabNow === "upright"}{#if up}{@render pFrame()}{:else}<p class="hint">Switch on to frame this video 9:16 for Shorts and Reels.</p>{/if}
            {:else}{@render pText()}{/if}
          </div>
        {/if}
      </div>
    </div>
  {:else}
    <div class="vstage"></div>
  {/if}
</section>
