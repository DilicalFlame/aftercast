// The timeline over the edit, as the page works it: which clip is in hand, the clips at a
// moment, moving, trimming, splitting and adding them, and the boxes and menus for that.
// Clips keep recording seconds (they stay with their words through cuts); the page draws
// and plays them at the edit's own seconds.
import { app, ui, api, fail, toast, start, audio, ax, un, total, view, toEdit, clock, saveSeq, load, loadVideos, sendAsk, openPanel, canAsk, lineAt } from "./core.svelte.js";
import { menu } from "./pop.js";

export const tlx = $state({
  clip: null, // the clip in hand, by id
  try: null, // { id, asset }: a replacement tried in a clip's place, not kept yet
  sel: [], // every clip picked (Ctrl or Shift click adds), the one in hand among them
  mode: "live", // the picture: drawn live, or the rendered preview
  snap: localStorage.getItem("snap") !== "off", // what is dragged lines up with what is near
  height: +localStorage.getItem("tlh") || 304, // the timeline's height
});
export const setHeight = h => { tlx.height = Math.round(Math.max(170, Math.min(innerHeight - 440, h))); localStorage.setItem("tlh", tlx.height); };
export const setMode = m => { tlx.mode = m; };
export const setSnap = on => { tlx.snap = on; localStorage.setItem("snap", on ? "on" : "off"); };

/* ---- transitions and moves, as the render makes them ---- */
const LEN = { whip: 0.3, push: 0.6, cover: 0.6, reveal: 0.6, wipe: 0.5, zoom: 0.5, flash: 0.4, dip: 0.6, iris: 0.6, blur: 0.5, slice: 0.5, dissolve: 0.6 };
export function trans(name) { // { kind, dir, d } or null for a cut
  if (!name) return null;
  const [k, l] = name.trim().split(/\s+/), [kind, dir] = k.split("-");
  if (!(kind in LEN)) return null;
  return { name: k, kind, dir: dir || "", d: Math.max(0.05, Math.min(3, parseFloat(l) || LEN[kind])) };
}
export const MOVES = ["none", "in", "out", "left", "right", "up", "down"];
export const ZOOM = 0.12;
// The view over a picture `p` (0 to 1) through its time on screen: CSS for the picture.
export function moved(m, p) {
  const Z = 1 + ZOOM, c = (0.5 - p) * (1 - 1 / Z) * 100;
  switch (m) {
    case "in": return `scale(${1 + ZOOM * p})`;
    case "out": return `scale(${1 + ZOOM * (1 - p)})`;
    case "left": return `scale(${Z}) translateX(${-c}%)`;
    case "right": return `scale(${Z}) translateX(${c}%)`;
    case "up": return `scale(${Z}) translateY(${-c}%)`;
    case "down": return `scale(${Z}) translateY(${c}%)`;
    default: return "";
  }
}

/* ---- levels, in decibels to the eye, as gains in the file ---- */
export const dB = g => (g > 0.001 ? Math.round(20 * Math.log10(g) * 10) / 10 : -60);
export const gainOf = d => (d <= -59.9 ? 0 : +Math.pow(10, d / 20).toFixed(4));
export function setVoice(d, how = saveSeq) { const s = copy(); s.voice = gainOf(d); if (s.voice === 1) delete s.voice; how(s); }
// A value on its way under a dragger: the page hears and shows it, nothing is kept yet. (The
// rendered preview is of the old value, so the monitor goes live.)
export function trySeq(seq) { app.Q = { ...app.Q, seq, preview: { ...app.Q.preview, stale: true } }; }
export const live = set => ({ ontry: v => set(v, trySeq), onchange: v => set(v, saveSeq) }); // for a Num

/* ---- the timeline as it stands ---- */
export const seq = () => app.Q?.seq;
export const clipsOn = id => (app.Q?.seq.clips ?? []).filter(c => c.track === id);
export const clipById = id => app.Q?.seq.clips.find(c => c.id === id);
export const trackOf = c => app.Q?.seq.tracks.find(t => t.id === c.track);
export const media = c => app.Q?.media[c.id];
// What a clip plays. The address says which, so a replaced clip (or one put back) is loaded anew.
// A library file by its own address: a clip swapped a moment ago is not saved yet, and the
// server would still give the old picture.
export const clipUrl = c => c.asset != null ? `asset/file/${c.asset}` : `media/clip/${encodeURIComponent(c.id)}?v=${encodeURIComponent(c.file ?? "")}`;
export const scenesTrack = () => [...(app.Q?.seq.tracks ?? [])].reverse().find(t => t.kind === "video" && !t.off)?.id;
export const copy = () => JSON.parse(JSON.stringify(app.Q.seq));
const newId = p => p + Date.now().toString(36) + Math.floor(Math.random() * 36).toString(36);
// A track's clips at the edit's seconds, each with its lane: one that overlaps others goes
// in the first lane free of them, in the order they are listed, and a higher lane lies in
// front. As the render has it (`lanes` in seq.rs).
export function lanes(track, sec = toEdit) {
  const taken = [];
  return clipsOn(track).map(c => {
    const a = sec(c.start), b = sec(c.end);
    let lane = taken.findIndex(l => l.every(([x, y]) => b <= x + 0.01 || a >= y - 0.01));
    if (lane < 0) lane = taken.push([]) - 1;
    taken[lane].push([a, b]);
    return { c, a, b, lane };
  });
}
// The lowest lane in order: on the scenes track, the scenes one after another.
export const laid = (track, sec = toEdit) => lanes(track, sec).filter(x => !x.lane && x.b - x.a > 0.02).sort((p, r) => p.a - r.a);

/* ---- the sound tracks, heard live ---- */
export function sync(el, t, playing) {
  if (el.readyState < 1) return;
  if (playing) { if (el.paused) { el.currentTime = Math.max(0, t); el.play().catch(() => {}); } else if (Math.abs(el.currentTime - t) > 0.3) el.currentTime = Math.max(0, t); }
  else { if (!el.paused) el.pause(); if (Math.abs(el.currentTime - t) > 0.04 && !el.seeking) el.currentTime = Math.max(0, t); }
}
// The sounds under the playhead, played beside the voice. Through Web Audio, so a level above 1
// and a place between the speakers are heard as exported.
export function mixer() {
  const sounds = new Map(); // what a clip plays: its player, level and place
  let out;
  function player(url) {
    out ??= new AudioContext();
    const a = new Audio(url), pan = out.createStereoPanner(), gain = out.createGain();
    a.preload = "auto"; out.createMediaElementSource(a).connect(pan).connect(gain).connect(out.destination);
    return { a, pan: pan.pan, gain: gain.gain };
  }
  return {
    // `t`: the second of the recording; `live` false: none of them (the render has them in it).
    // ponytail: with a short open, toEdit is that short's, so music begun before it starts over.
    play(t, playing, live = true) {
      const Q = app.Q, now = toEdit(t), on = new Set();
      if (Q && live) for (const track of Q.seq.tracks) {
        if (track.kind !== "audio" || track.off) continue;
        for (const x of lanes(track.id)) {
          if (now < x.a || now >= x.b) continue;
          const url = clipUrl(x.c) + "#" + x.c.id; // two of one sound at once are two players
          on.add(url);
          let p = sounds.get(url);
          if (!p) sounds.set(url, (p = player(url)));
          const a = p.a;
          if (playing && out.state === "suspended") out.resume();
          // Its level, its track's, against the voice's (a voice above 1 is heard as the rest lower).
          const line = app.P.chunks[lineAt(t) - 1], speaking = line && !line.cut && t < line.e + 0.5;
          const k = now - x.a, len = x.b - x.a, ease = (f, min) => Math.max(min, Math.min(f ?? 0, len / 2));
          const fade = Math.max(0, Math.min(1, k / ease(x.c.fade_in, 0.01), (len - k) / ease(x.c.fade_out, 0.02)));
          a.loop = !!x.c.loop; p.pan.value = Math.max(-1, Math.min(1, x.c.pan ?? 0));
          p.gain.value = Math.max(0, ((x.c.gain ?? 1) * (track.gain ?? 1) * (x.c.duck && speaking ? 0.55 : 1) * fade) / Math.max(1, Q.seq.voice ?? 1));
          let want = (x.c.from || 0) + (now - x.a); if (a.loop && a.duration) want %= a.duration;
          sync(a, want, playing);
        }
      }
      for (const [url, p] of sounds) if (!on.has(url) && !p.a.paused) p.a.pause();
    },
    close() { for (const p of sounds.values()) p.a.pause(); sounds.clear(); out?.close(); out = null; },
  };
}

/* ---- changing it ---- */
// The clips picked: those added with Ctrl or Shift, else the one in hand.
// (A selection holds while the clip in hand is in it: a clip made or split is in hand alone.)
export const picked = () => (tlx.sel.includes(tlx.clip) ? tlx.sel : tlx.clip ? [tlx.clip] : []).filter(id => clipById(id));
export function choose(id, more) {
  ui.join = ""; if (!id) ui.moving = false;
  const g = id && clipById(id)?.group, all = g ? app.Q.seq.clips.filter(c => c.group === g).map(c => c.id) : id ? [id] : [];
  if (!more) { tlx.clip = id; tlx.sel = all; return; }
  const have = picked();
  tlx.sel = have.includes(id) ? have.filter(x => !all.includes(x)) : [...have, ...all.filter(x => !have.includes(x))];
  tlx.clip = tlx.sel.at(-1) ?? null;
}
export function change(id, fn, how = saveSeq) { const s = copy(), c = s.clips.find(x => x.id === id); if (!c) return; fn(c, s); return how(s); }
// Delete clips; `ripple`: what follows each on its track closes the gap it leaves.
export function removeClip(ids = picked(), ripple = false) {
  ids = [].concat(ids ?? []); if (!ids.length) return;
  const s = copy(), gone = s.clips.filter(c => ids.includes(c.id)).sort((p, r) => r.start - p.start);
  s.clips = s.clips.filter(c => !ids.includes(c.id));
  if (ripple) for (const g of gone) {
    const len = ax(g.end) - ax(g.start);
    for (const x of s.clips) if (x.track === g.track && x.start >= g.end - 0.01) { x.start = +un(ax(x.start) - len).toFixed(3); x.end = +un(ax(x.end) - len).toFixed(3); }
  }
  tlx.sel = tlx.sel.filter(id => !ids.includes(id)); if (ids.includes(tlx.clip)) tlx.clip = null;
  saveSeq(s);
}
// A title over the frame, at `at` on an overlay track (one is made when there is none).
export function addTitle(at = audio.currentTime, track) {
  const s = copy(), scene = scenesTrack();
  let t = track ?? s.tracks.find(x => x.kind === "video" && x.id !== scene && !x.lock)?.id;
  if (!t) { t = "v" + (s.tracks.filter(x => x.kind === "video").length + 1); s.tracks.unshift({ id: t, kind: "video", name: "Titles" }); }
  const c = { id: newId("t"), track: t, start: +at.toFixed(3), end: +un(Math.min(toEdit(app.P.duration), ax(at) + 4)).toFixed(3), text: "Title", place: [0, 0.72, 1, 0], fade_in: 0.3, fade_out: 0.3, label: "Title" };
  s.clips.push(c); tlx.clip = c.id; tlx.sel = [c.id]; saveSeq(s); showClip(c.id);
}
/* ---- keyframes: an overlay's place and opacity at seconds into it ---- */
// Its x, y and opacity at `k` seconds into it: even between keys, held outside them.
export function keyed(c, k) {
  const base = { x: c.place?.[0] ?? 0, y: c.place?.[1] ?? 0, opacity: c.opacity ?? 1 }, ks = [...(c.keys ?? [])].sort((p, r) => p.at - r.at);
  if (!ks.length) return base;
  if (k <= ks[0].at) return { opacity: 1, ...ks[0] };
  for (let i = 1; i < ks.length; i++) if (k < ks[i].at) {
    const p = ks[i - 1], r = ks[i], f = (k - p.at) / Math.max(0.001, r.at - p.at), o = (a, b) => (a ?? 1) + ((b ?? 1) - (a ?? 1)) * f;
    return { x: p.x + (r.x - p.x) * f, y: p.y + (r.y - p.y) * f, opacity: o(p.opacity, r.opacity) };
  }
  return { opacity: 1, ...ks.at(-1) };
}
export const into = c => toEdit(audio.currentTime) - toEdit(c.start); // the playhead, in seconds into the clip
// Sets x, y or opacity: of the key at the playhead (made when the clip is animated), or of the clip.
export function setKeyed(c, field, v, how) {
  change(c.id, x => {
    if (!x.keys?.length) { if (field === "opacity") { if (v === 1) delete x.opacity; else x.opacity = v; } else { x.place = [...(x.place ?? [0, 0, 1, 0])]; x.place[field === "x" ? 0 : 1] = v; } return; }
    const k = +into(x).toFixed(2), now = keyed(x, k);
    let key = x.keys.find(y => Math.abs(y.at - k) < 0.05);
    if (!key) { key = { at: k, x: +now.x.toFixed(4), y: +now.y.toFixed(4), opacity: +now.opacity.toFixed(3) }; x.keys.push(key); }
    key[field] = +v.toFixed(4); if (key.opacity === 1) delete key.opacity;
    x.keys.sort((p, r) => p.at - r.at);
  }, how);
}
// A picture's box [x, y, w, h], in fractions of the frame, written on its clip. With keys,
// where it is belongs to the key at the playhead.
function boxed(x, box) {
  const p = box.map(v => +v.toFixed(4));
  if (x.keys?.length) {
    const k = +into(x).toFixed(2);
    let key = x.keys.find(y => Math.abs(y.at - k) < 0.05);
    if (!key) { const now = keyed(x, k); key = { at: Math.max(0, k), x: 0, y: 0, opacity: +now.opacity.toFixed(3) }; if (key.opacity === 1) delete key.opacity; x.keys.push(key); x.keys.sort((a, b) => a.at - b.at); }
    [key.x, key.y] = p;
  }
  if (!x.keys?.length && p.join() === "0,0,1,1") delete x.place; else x.place = p;
}
// A picture as the canvas left it: its box and its turn.
export function transform(id, box, rotate, how) {
  change(id, x => { boxed(x, box); if (rotate) x.rotate = +rotate.toFixed(1); else delete x.rotate; }, how);
}
// Several pictures moved at once: [{ id, box }].
export function place(list, how = saveSeq) {
  const s = copy();
  for (const { id, box } of list) { const x = s.clips.find(c => c.id === id); if (x) boxed(x, box); }
  return how(s);
}
// The boxes of the pictures in hand, as the monitor that shows draws them.
function shown() {
  const stage = [...document.querySelectorAll(".stage:not(.base)")].find(e => e.offsetParent);
  const all = picked().flatMap(id => {
    const el = stage?.querySelector(`[data-clip="${id}"]`), p = clipById(id)?.place;
    return el ? [{ id, box: [el.offsetLeft / stage.clientWidth, el.offsetTop / stage.clientHeight, p?.[2] ?? el.offsetWidth / stage.clientWidth, p?.[3] || el.offsetHeight / stage.clientHeight] }] : [];
  });
  // Among several, one that fills the frame is the background: it is not moved about.
  const some = all.filter(x => x.box[2] < 0.999 || x.box[3] < 0.999);
  return all.length > 1 && some.length ? some : all;
}
// Lines the pictures in hand up: one against the frame, several against the box round them.
// `axis` 0 across, 1 down; `at` 0 the start, 0.5 the middle, 1 the end.
export function align(axis, at) {
  const list = shown(); if (!list.length) return toast("Show the picture at the playhead first.");
  const lo = list.length > 1 ? Math.min(...list.map(x => x.box[axis])) : 0;
  const hi = list.length > 1 ? Math.max(...list.map(x => x.box[axis] + x.box[axis + 2])) : 1;
  for (const x of list) x.box[axis] = lo + (hi - lo - x.box[axis + 2]) * at;
  place(list);
}
// The same gap between each of three or more, the outer two staying where they are.
export function spread(axis) {
  const list = shown().sort((a, b) => a.box[axis] - b.box[axis]); if (list.length < 3) return toast("Pick three or more that show (Shift click).");
  const lo = list[0].box[axis], hi = Math.max(...list.map(x => x.box[axis] + x.box[axis + 2]));
  const gap = (hi - lo - list.reduce((s, x) => s + x.box[axis + 2], 0)) / (list.length - 1);
  let at = lo; for (const x of list) { x.box[axis] = at; at += x.box[axis + 2] + gap; }
  place(list);
}
// To the front or the back of what it overlaps: its place in the list is its lane.
export function order(front) {
  const s = copy(), ids = picked(), mine = s.clips.filter(c => ids.includes(c.id)), rest = s.clips.filter(c => !ids.includes(c.id));
  s.clips = front ? [...rest, ...mine] : [...mine, ...rest]; saveSeq(s);
}
export const saveNow = () => saveSeq(app.Q.seq); // after a drag that was tried
export function toggleKey(c) { // a key at the playhead: made, or taken away
  change(c.id, x => {
    const k = +into(x).toFixed(2), now = keyed(x, k);
    x.keys = x.keys ?? [];
    const i = x.keys.findIndex(y => Math.abs(y.at - k) < 0.05);
    if (i >= 0) x.keys.splice(i, 1);
    else { const key = { at: Math.max(0, k), x: +now.x.toFixed(4), y: +now.y.toFixed(4) }; if (now.opacity !== 1) key.opacity = +now.opacity.toFixed(3); x.keys.push(key); x.keys.sort((p, r) => p.at - r.at); }
    if (!x.keys.length) delete x.keys;
  });
}
export function duplicate(id = tlx.clip) {
  const c = clipById(id); if (!c) return;
  const many = picked().length > 1 && picked().includes(id) ? picked().map(clipById) : [c];
  paste(many, Math.max(...many.map(x => ax(x.end))));
}
// A second of the video as one of the recording, past its end too.
export const recAt = t => (t <= total() ? un(t) : app.P.duration + t - total());
// Saved with the video made longer for what now ends at `end` seconds of it, if past its end.
export async function saveGrown(s, end) {
  const more = end - total();
  if (more <= 0.02) return saveSeq(s);
  s.tail = +((s.tail ?? 0) + more).toFixed(2);
  await saveSeq(s); await load(); await loadVideos();
}
// Copies of `list`, the first coming on at `at` (seconds of the video), grouped as they were.
export function paste(list, at) {
  if (!list.length) return;
  const s = copy(), groups = new Map(), from = c => c.on ?? ax(c.start), to = c => c.off ?? ax(c.end), base = Math.min(...list.map(from));
  let end = 0;
  const made = list.map(c => {
    if (c.group && !groups.has(c.group)) groups.set(c.group, newId("g"));
    // Its own track, or one of the same kind: another project may not have it.
    const track = (s.tracks.find(t => t.id === c.track) ?? s.tracks.find(t => t.kind === (c.kind ?? "video")) ?? s.tracks[0]).id;
    const a = from(c) - base + at, b = to(c) - base + at; end = Math.max(end, b);
    const d = { ...JSON.parse(JSON.stringify(c)), id: newId("c"), track, start: +recAt(a).toFixed(3), end: +recAt(b).toFixed(3), into: null, scene: null };
    delete d.on; delete d.off; delete d.kind;
    if (c.group) d.group = groups.get(c.group);
    s.clips.push(d); return d.id;
  });
  tlx.clip = made.at(-1); tlx.sel = made; saveGrown(s, end);
}
/* ---- copy and paste, within a project and from one to another ---- */
// What Ctrl C took, kept where another project finds it: clips (with where they stood, in
// seconds of their video), or stretches of the recording itself.
const board = () => { try { return JSON.parse(localStorage.getItem("clipboard")); } catch { return null; } };
export const canPaste = () => !!board();
const took = what => { localStorage.setItem("clipboard", JSON.stringify({ project: app.P.name, ...what })); };
export function copyClips(ids = picked()) {
  if (!ids.length) return;
  took({ clips: ids.map(clipById).map(c => ({ ...JSON.parse(JSON.stringify(c)), kind: trackOf(c)?.kind, on: ax(c.start), off: ax(c.end) })) });
  toast(`Copied ${ids.length} ${ids.length > 1 ? "clips" : "clip"}`);
}
export function copyPart() { // the selection: its picture and sound, without what is cut from it
  if (!ui.pick) return;
  const [a, b] = ui.pick;
  const ranges = (ui.original ? [{ start: a, end: b }] : app.P.plan).map(s => [Math.max(a, s.start), Math.min(b, s.end)]).filter(([x, y]) => y - x > 0.05);
  if (!ranges.length) return;
  took({ ranges });
  toast(`Copied ${clock(ranges.reduce((t, [x, y]) => t + y - x, 0), 1)} of the recording. Paste it here or in another project.`);
}
export async function pasteClip(at = ax(audio.currentTime)) {
  const got = board(); if (!got) return;
  try {
    if (got.ranges) {
      const end = at >= total() - 0.2;
      toast("Pasting…");
      app.Q = await api("api/paste/part", { source: got.project, ranges: got.ranges, at: end ? null : +recAt(at).toFixed(3) });
      await load(); await loadVideos(); view(0, Infinity);
      return toast("Pasted", false, 1200);
    }
    const files = got.clips.map(c => c.file).filter(Boolean);
    if (got.project !== app.P.name && files.length) await api("api/paste/files", { source: got.project, files });
    paste(got.clips, at);
  } catch (e) { fail(e); }
}
/* ---- a file brought into the project, put on the timeline ---- */
// At `at` seconds of the video (past its end: the video goes on for it). A video brings its
// picture and, on a sound track, its sound; the two move as one.
export function addImport(f, at = ax(audio.currentTime), track) {
  const s = copy();
  if (track === "a1") at = Math.max(at, ax(app.P.duration)); // over the recording, it is the voice
  if (at >= total() - 0.2) at = total();
  const len = f.len ?? 5, start = +recAt(at).toFixed(3), end = +recAt(at + len).toFixed(3);
  const on = s.tracks.find(t => t.id === track), label = f.name.slice(0, 80);
  const made = [], lay = (t, more) => { const c = { id: newId("c"), track: t, start, end, file: f.file, label, ...more }; s.clips.push(c); made.push(c); };
  const sounds = () => {
    if (on?.kind === "audio") return on.id;
    if (!s.tracks.some(t => t.id === "a4")) s.tracks.push({ id: "a4", kind: "audio", name: "Audio" });
    return "a4";
  };
  if (f.kind !== "audio" && on?.kind !== "audio") {
    const v = on?.id ?? (s.tracks.find(t => t.kind === "video" && t.id !== scenesTrack() && !t.lock) ?? s.tracks.find(t => t.kind === "video")).id;
    lay(v, f.kind === "video" ? { fit: "contain" } : { place: [0.2, 0.2, 0.6, 0] });
  }
  if (f.kind === "audio" || (f.kind === "video" && f.sound)) lay(sounds(), {});
  if (!made.length) return toast("It has no sound for a sound track.");
  if (made.length > 1) { const g = newId("g"); for (const c of made) c.group = g; }
  tlx.clip = made[0].id; tlx.sel = made.map(c => c.id); saveGrown(s, at + len);
}
export const hearClip = id => { toast("Listening to it. Its words join the transcript."); start("api/clip/hear", { id }); };
export const canHear = c => ["audio", "video"].includes(media(c)?.kind);
export function group(on) { // the clips in hand, picked and moved as one from here on
  const ids = picked(); if (on && ids.length < 2) return toast("Pick two or more first (Shift click).");
  const s = copy(), g = on ? newId("g") : undefined;
  for (const c of s.clips) if (ids.includes(c.id)) { if (g) c.group = g; else delete c.group; }
  saveSeq(s);
}
export function clipCtrl(k) { // Ctrl with a key, for the clips in hand; true when one was used
  const ids = picked();
  if (k === "c" && ids.length && !String(getSelection())) copyClips(ids);
  else if (k === "v" && canPaste()) pasteClip();
  else if (k === "d" && ids.length) duplicate();
  else if (k === "g" && ids.length) group(true);
  else return false;
  return true;
}
// Cut to a part of its source: left, right, top and bottom are what is cut away, 0 to 1.
// A boxed one keeps what stays where it was.
export function setCrop(id, sides, how = saveSeq) {
  change(id, c => {
    const [ox, oy, ow, oh] = c.crop ?? [0, 0, 1, 1];
    const now = { left: ox, top: oy, right: 1 - ox - ow, bottom: 1 - oy - oh, ...sides };
    const x = now.left, y = now.top, w = Math.max(0.05, 1 - now.left - now.right), h = Math.max(0.05, 1 - now.top - now.bottom);
    if (c.place?.[3]) { const [px, py, pw, ph] = c.place, fw = pw / ow, fh = ph / oh; c.place = [px + (x - ox) * fw, py + (y - oy) * fh, w * fw, h * fh].map(v => +v.toFixed(4)); }
    if (x || y || w < 1 || h < 1) c.crop = [x, y, w, h].map(v => +v.toFixed(4)); else delete c.crop;
  }, how);
}
// Cut in two at the playhead: what follows plays on from where it was.
export function split(id = tlx.clip) {
  const t = audio.currentTime, s = copy(), c = s.clips.find(x => x.id === id);
  if (!c || !(t > c.start + 0.05 && t < c.end - 0.05)) return toast("Put the playhead inside the clip.");
  const k = media(c)?.kind, d = { ...c, id: newId("c"), start: t, into: null, scene: null };
  if (k === "video" || k === "audio") d.from = +((c.from || 0) + (toEdit(t) - toEdit(c.start))).toFixed(3);
  c.end = t; d.out = c.out; c.out = null;
  s.clips.push(d); tlx.clip = d.id; saveSeq(s);
}
// A new clip from an asset, at `at` (seconds of the recording) on a track.
export function addClip(track, at, a) {
  const P = app.P, s = copy(), kind = s.tracks.find(t => t.id === track)?.kind;
  const len = kind === "audio" ? (track === "a3" ? Math.min(a.len || 60, toEdit(P.duration) - toEdit(at)) : Math.min(a.len || 4, 6))
    : a.kind === "video" ? Math.min(a.len || 6, 10) : a.kind === "gif" ? 4 : 5;
  const c = { id: newId(kind === "audio" ? "s" : "c"), track, start: +at.toFixed(3), end: +un(Math.min(toEdit(P.duration), ax(at) + len)).toFixed(3), asset: a.id, label: (a.caption || a.title || "").slice(0, 80) };
  if (a.kind === "image") c.move = "in";
  if (a.h > a.w && kind === "video") c.fit = "contain";
  if (track === "a3") Object.assign(c, { gain: 0.35, duck: true, loop: true, fade_in: 1, fade_out: 2 });
  if (kind === "video" && track !== scenesTrack()) Object.assign(c, { place: [0.62, 0.06, 0.33, 0], fade_in: 0.25, fade_out: 0.25 });
  s.clips.push(c); tlx.clip = c.id; saveSeq(s);
}
// One from the library's own page: a sound under the voice, a picture as the scene where there
// is none, else over it.
export function putAsset(a) {
  if (!app.Q?.seq) return toast("Prepare this project first.", true);
  const sound = a.kind === "audio", ts = app.Q.seq.tracks.filter(t => t.kind === (sound ? "audio" : "video") && !t.lock);
  const at = audio.currentTime, bare = !app.P.picture && !app.Q.seq.clips.some(c => c.track === scenesTrack() && c.start <= at && c.end > at);
  const t = sound ? ts.filter(t => t.id !== "a1").at(-1) : ts.find(t => (t.id === scenesTrack()) === bare) ?? ts[0];
  if (t) { addClip(t.id, at, a); toast("It is at the playhead."); }
  else if (sound) toast("There is no free sound track in this project.", true);
  else saveScene({ asset: a.id, label: (a.caption || a.title || "").slice(0, 80) });
}
// Sound alone: no picture of its own, and none laid over it yet.
export const soundOnly = () => !!app.P && !app.P.picture && !app.Q?.seq.clips.some(c => trackOf(c)?.kind === "video");
export function saveScene(what) { // one picture from beginning to end
  const s = copy(); let t = scenesTrack();
  if (!t) { t = "v1"; s.tracks.unshift({ id: t, kind: "video", name: "Pictures" }); }
  s.clips.push({ id: newId("c"), track: t, start: 0, end: +recAt(total()).toFixed(3), ...what });
  return saveSeq(s);
}
export function replaceAsset(id, a) { change(id, c => { c.asset = a.id; delete c.file; c.from = 0; c.label = (a.caption || a.title || c.label || "").slice(0, 80); }); }
export function setTrack(id, change, how = saveSeq) { const s = copy(), t = s.tracks.find(x => x.id === id); if (!t) return; Object.assign(t, change); how(s); }
// The video goes on this many seconds after the recording: the edit is longer by them.
export async function setTail(seconds) {
  const s = copy(), tail = Math.max(0, +seconds.toFixed(2));
  if (tail) s.tail = tail; else delete s.tail;
  await saveSeq(s); await load(); await loadVideos();
}
export function addTrack(kind) {
  const s = copy(), n = s.tracks.filter(t => t.kind === kind).length + (kind === "audio" ? 2 : 1), id = (kind === "audio" ? "a" : "v") + n;
  if (s.tracks.some(t => t.id === id)) return;
  const t = { id, kind, name: kind === "audio" ? "Sounds " + n : "Overlays " + n };
  if (kind === "video") s.tracks.unshift(t); else s.tracks.push(t);
  saveSeq(s);
}

/* ---- the storyboard ---- */
export function planBoard() {
  if (!canAsk()) return toast("Claude Code was not found on this computer.", true);
  const voice = !app.P.picture;
  sendAsk(voice
    ? "Plan the storyboard and soundboard for this recording and fill the timeline: a picture for every thought, moving transitions, a few sounds and a music bed."
    : "Add cutaways, memes, overlays and sounds where they make this video better to watch, and fill the timeline. The speaker stays on screen most of the time.", { board: true });
  openPanel("assistant");
}
export const fill = again => start("api/board/fill", { again: !!again });
export const preview = () => start("api/seq/render", { draft: true });
export const exportVideo = () => start("api/seq/render", { draft: false });

/* ---- choosing from the library: a page of its own (Swap.svelte) ---- */
let all = null; // the library, by id, once asked for
export const forgetLibrary = () => (all = null); // something was put in it
export async function library() { if (!all) { const got = await api("api/assets"); all = new Map(got.assets.map(a => [a.id, a])); } return all; }
// `done` is told what was chosen; `first` are the words looked for at once, `at` the second it is for.
export const pick = (sounds, done, { first = "", at = audio.currentTime } = {}) => (ui.swap = { sounds, done, first, at });
export const swap = c => (ui.swap = { clip: c.id, sounds: trackOf(c)?.kind === "audio", done: a => replaceAsset(c.id, a), first: "", at: c.start });
// What the words find: sounds by their names, pictures by what is in them.
export async function findIn(words, sounds) {
  const lib = await library();
  if (!words.trim()) { // the project's own, the newest first
    const mine = new Set(app.Q?.branches ?? []), all = [...lib.values()].filter(a => (sounds ? a.kind === "audio" : a.kind !== "audio"));
    const own = all.filter(a => [...mine].some(b => a.branch === b || a.branch.startsWith(b + "/")));
    return (own.length ? own : all).slice(-90).reverse();
  }
  if (!sounds) return (await api("api/assets/find?q=" + encodeURIComponent(words))).ids.slice(0, 90).map(id => lib.get(id)).filter(a => a && a.kind !== "audio");
  const ws = words.toLowerCase().split(/\s+/);
  return [...lib.values()].filter(a => a.kind === "audio").map(a => [a, ws.filter(w => `${a.title} ${a.caption} ${a.tags} ${a.branch}`.toLowerCase().includes(w)).length]).filter(x => x[1]).sort((p, r) => r[1] - p[1]).slice(0, 60).map(x => x[0]);
}

// What could stand in for a clip, many of them: pictures that look like it and that match its
// words (or `words` typed), sounds named like it. Those of the project's branches come first.
// `got` hears the list each time it grows: what looks like it is there at once, the words'
// matches later (their model loads first).
export async function alternatives(c, words = "", got = () => {}) {
  const lib = await library(), m = media(c), sound = m?.kind === "audio" || trackOf(c)?.kind === "audio";
  const said = words.trim() || c.label || lib.get(c.asset)?.caption || lib.get(c.asset)?.title || "";
  if (sound) {
    const ws = said.toLowerCase().split(/[^\p{L}\p{N}]+/u).filter(w => w.length > 2);
    const scored = [...lib.values()].filter(a => a.kind === "audio" && a.id !== c.asset)
      .map(a => [a, ws.filter(w => `${a.title} ${a.caption} ${a.tags} ${a.branch}`.toLowerCase().includes(w)).length]);
    const hit = scored.filter(x => x[1]).sort((p, r) => r[1] - p[1]).map(x => x[0]);
    const out = (hit.length ? hit : scored.map(x => x[0])).slice(0, 80); got(out); return out;
  }
  const ask = q => api("api/assets/find?" + q).then(r => r.ids, () => []);
  let like = [], said2 = [];
  // Taken in turns from the two lists: what looks like it, what its words say.
  const merge = () => {
    const seen = new Set([c.asset]), out = [];
    for (let i = 0; out.length < 96 && (i < like.length || i < said2.length); i++)
      for (const id of [like[i], said2[i]]) if (id != null && !seen.has(id) && lib.get(id) && lib.get(id).kind !== "audio") { seen.add(id); out.push(lib.get(id)); }
    got(out); return out;
  };
  const a = c.asset && !words.trim() ? ask("like=" + c.asset).then(l => { like = l; merge(); }) : null;
  const b = said ? ask("q=" + encodeURIComponent(said)).then(l => { said2 = l; merge(); }) : null;
  await Promise.all([a, b]);
  return merge();
}
// A replacement tried before it is kept: the monitor shows it in the clip's place, a sound plays.
let tryPlayer = null;
export function tryAsset(c, a) {
  tlx.try = a ? { id: c.id, asset: a } : null;
  if (tryPlayer) { tryPlayer.pause(); tryPlayer = null; }
  if (!a) return;
  if (a.kind === "audio") { tryPlayer = new Audio("asset/file/" + a.id); tryPlayer.currentTime = a.start || 0; tryPlayer.volume = Math.min(1, (c.gain ?? 1)); tryPlayer.play().catch(() => {}); return; }
  if (audio.currentTime < c.start || audio.currentTime >= c.end) audio.currentTime = c.start + Math.min(0.6, (c.end - c.start) / 2); // the monitor at the clip
}
export function keepTry() { const t = tlx.try; if (!t) return; replaceAsset(t.id, t.asset); tryAsset(null, null); }
/* ---- names people use for what the renderer calls otherwise ---- */
export const WAYS = { cut: "Cut", dissolve: "Dissolve", dip: "Dip", flash: "Flash", push: "Slide", whip: "Whip", zoom: "Zoom", match: "Match", blur: "Blur", cover: "Cover", reveal: "Uncover", wipe: "Wipe", iris: "Circle", slice: "Slices" };
export const wayOf = into => WAYS[trans(into)?.kind ?? (into || "cut").split(/[- ]/)[0]] ?? into;
export const MOVED = { none: "Stays still", in: "Slowly closer", out: "Slowly away", left: "To the left", right: "To the right", up: "Upwards", down: "Downwards" };
export const LOOKS = [["As it is", null], ["Bright", { brightness: 1.12, saturation: 1.05 }], ["Strong", { contrast: 1.15, saturation: 1.25 }], ["Faded", { contrast: 0.85, saturation: 0.75, brightness: 1.05 }], ["Dark", { brightness: 0.75, contrast: 1.1 }], ["Black and white", { saturation: 0 }], ["Soft", { blur: 4 }]];
export const lookOf = g => LOOKS.find(([, x]) => JSON.stringify(Object.entries(x ?? {}).sort()) === JSON.stringify(Object.entries(g ?? {}).sort()))?.[0] ?? "Your own";
export const nameOf = c => (c.text ? c.text.split("\n")[0] : c.label || (media(c)?.name ?? c.id).split("/").pop());

/* ---- menus ---- */
export function clipMenu(e, c) {
  if (!picked().includes(c.id)) choose(c.id);
  const n = picked().length;
  const k = trackOf(c)?.kind, scene = trackOf(c)?.id === scenesTrack(), set = f => () => change(c.id, f);
  
  return [
    ["Play from its start", () => { audio.currentTime = c.start; audio.play(); }],
    !c.text && !c.style && ["Swap it", () => swap(c)], "-",
    scene && [`Comes in: ${wayOf(c.into)}`, () => { choose(c.id); ui.join = c.id; }],
    k === "video" && [`Moves: ${MOVED[c.move ?? "none"]}`, () => menu(e, MOVES.map(m => [MOVED[m], set(x => { x.move = m === "none" ? undefined : m; }), null, (c.move ?? "none") === m]))],
    k === "video" && [c.fit === "contain" ? "Fill the frame" : "Show it whole", set(x => { x.fit = x.fit === "contain" ? undefined : "contain"; })],
    k === "audio" && [c.duck ? "Stay as loud when you speak" : "Go down when you speak", set(x => { x.duck = !x.duck; })],
    k === "audio" && [c.loop ? "Play once" : "Start again at its end", set(x => { x.loop = !x.loop; })],
    k === "video" && !scene && ["A movement point here", () => toggleKey(c), "G"], "-",
    ["Split here", () => split(c.id), "B"],
    canHear(c) && ["Add its words to the lines", () => hearClip(c.id)],
    ["Copy", () => copyClips(), "Ctrl C"],
    ["Duplicate", () => duplicate(c.id)],
    ["Save to the library", () => import("./elements.svelte.js").then(m => m.saveFavorite())],
    ["video", "audio"].includes(media(c)?.kind) && [c.unreversed ? "Play it forwards" : "Play it backwards", () => reverseClip(c.id)], "-",
    [n > 1 ? `Remove all ${n}` : "Remove", () => removeClip(), "Del"],
    ["Remove and close the gap", () => removeClip(picked(), true), "Shift Del"],
  ];
}
export function laneMenu(e, track, at) {
  const t = app.Q.seq.tracks.find(x => x.id === track);
  return [
    [t.kind === "audio" ? "Add a sound here" : "Add a picture here", () => pick(t.kind === "audio", a => addClip(track, at, a), { at })],
    t.kind === "video" && ["Add a title here", () => addTitle(at, t.id === scenesTrack() ? undefined : track)],
    canPaste() && ["Paste here", () => pasteClip(ax(at)), "Ctrl V"],
    "-", [t.off ? (t.kind === "audio" ? "Sound back on" : "Show it") : t.kind === "audio" ? "Silence it" : "Hide it", () => setTrack(track, { off: !t.off })],
    [t.lock ? "Unlock it" : "Lock it", () => setTrack(track, { lock: !t.lock })],
    ["One more row of pictures", () => addTrack("video")], ["One more row of sound", () => addTrack("audio")],
  ];
}
export function clipKey(e) { // the keys for the clip in hand; true when one was used
  const k = e.key.toLowerCase();
  if (!picked().length) return false;
  if (k === "delete" || k === "backspace") removeClip(picked(), e.shiftKey);
  else if (k === "b") split();
  else if (k === "g" && clipById(tlx.clip)) toggleKey(clipById(tlx.clip));
  else if (k === "escape") { tlx.clip = null; tlx.sel = []; }
  else return false;
  return true;
}
export async function reverseClip(id) { // a video or sound clip plays backwards, or forwards again
  if (clipById(id)?.unreversed == null) toast("Turning it backwards…");
  try { await api("api/clip/reverse", { id }); await load(); } catch (e) { fail(e); }
}
export const showClip = id => { if (!picked().includes(id)) choose(id); openPanel("clip"); };
export { clock };
