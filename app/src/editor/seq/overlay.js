// What lies over the picture: its place, size and opacity, and their keyframes.
import { app, audio, saveSeq, toEdit, toast } from "../core.svelte.js";
import { change } from "./change.js";
import { clipById, copy, picked } from "./clips.svelte.js";
import { nearest, put, value, withLine } from "./keys.js";

/* ---- keyframes: an overlay's place and opacity at seconds into it ---- */
// Its x, y and opacity at `k` seconds into it.
export function keyed(c, k) {
  const base = { x: c.place?.[0] ?? 0, y: c.place?.[1] ?? 0, opacity: c.opacity ?? 1 };
  return Object.fromEntries(Object.entries(base).map(([name, v]) => [name, value(c.keys?.[name], k) ?? v]));
}
export const moves = c => !!(c.keys?.x || c.keys?.y || c.keys?.opacity);
export const into = c => toEdit(audio.currentTime) - toEdit(c.start); // the playhead, in seconds into the clip
// A point at `k` in all that moves of it, as it is then.
function hold(x, k) {
  const now = keyed(x, k), old = x.keys ?? {};
  x.keys = { ...old, x: put(old.x, k, now.x), y: put(old.y, k, now.y), ...(old.opacity || now.opacity !== 1 ? { opacity: put(old.opacity ?? old.x?.map(p => [p[0], now.opacity]), k, now.opacity) } : {}) };
}
// Sets x, y or opacity: of the point at the playhead (made when the clip moves), or of the clip.
export function setKeyed(c, field, v, how) {
  change(c.id, x => {
    if (!moves(x)) { if (field === "opacity") { if (v === 1) delete x.opacity; else x.opacity = v; } else { x.place = [...(x.place ?? [0, 0, 1, 0])]; x.place[field === "x" ? 0 : 1] = v; } return; }
    const k = into(x), was = keyed(x, k); hold(x, k);
    x.keys[field] = put(x.keys[field] ?? x.keys.x.map(p => [p[0], was[field]]), k, v);
  }, how);
}
// A picture's box [x, y, w, h], in fractions of the frame, written on its clip. Where it moves,
// where it is belongs to the point at the playhead.
function boxed(x, box) {
  const p = box.map(v => +v.toFixed(4));
  if (moves(x)) { const k = into(x); hold(x, k); x.keys.x = put(x.keys.x, k, p[0]); x.keys.y = put(x.keys.y, k, p[1]); }
  if (!moves(x) && p.join() === "0,0,1,1") delete x.place; else x.place = p;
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
export const pointHere = c => ["x", "y", "opacity"].some(n => nearest(c.keys?.[n], into(c)) >= 0);
export const standStill = x => { let keys = x.keys; for (const n of ["x", "y", "opacity"]) keys = withLine(keys, n); if (keys) x.keys = keys; else delete x.keys; };
export function toggleKey(c) { // a point at the playhead: made, or taken away
  change(c.id, x => {
    const k = into(x);
    if (!pointHere(x)) return hold(x, k);
    let keys = x.keys; for (const n of ["x", "y", "opacity"]) keys = withLine(keys, n, keys?.[n]?.filter((_, i) => i !== nearest(x.keys[n], k)));
    if (keys) x.keys = keys; else delete x.keys;
  });
}
