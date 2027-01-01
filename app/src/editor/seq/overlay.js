// What lies over the picture: its place, size and opacity, and their keyframes.
import { app, audio, saveSeq, toEdit, toast } from "../core.svelte.js";
import { change } from "./change.js";
import { clipById, copy, picked } from "./clips.svelte.js";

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
  return how(s, "Placed the pictures");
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
  s.clips = front ? [...rest, ...mine] : [...mine, ...rest]; saveSeq(s, front ? "Brought to the front" : "Sent to the back");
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
