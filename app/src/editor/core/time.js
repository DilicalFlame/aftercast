// Time: a second of the recording and the second of the edit it plays at. The plan is what plays.
import { audio } from "../player.js";
import { app, tl, ui } from "./state.svelte.js";

/* ---- time: the plan is what plays ---- */
// Where the voice waits: a moment of the recording that lasts (`Seg::waits` in ac-render).
export const waits = s => s.speed < 0.25;
export function tellPlayer() { // what it has to count itself, as the recording has nothing there
  const P = app.P; if (!P?.ready) return;
  audio.span(P.recorded ?? Infinity, P.duration ?? 0, ui.original ? [] : P.plan.filter(waits).map(s => ({ a: s.start, b: s.end, pace: s.speed })));
}
export function segAt(t) { // index of the stretch holding t, or ~(index of the next one)
  const p = app.P.plan; let lo = 0, hi = p.length;
  while (lo < hi) { const m = (lo + hi) >> 1; if (p[m].end <= t) lo = m + 1; else hi = m; }
  return lo < p.length && p[lo].start <= t ? lo : ~lo;
}
export function toEdit(t) { // source second to second of the edit
  const P = app.P; let i = segAt(t); if (i < 0) { i = ~i; return i < P.cum.length ? P.cum[i] : P.length; }
  return P.cum[i] + (t - P.plan[i].start) / P.plan[i].speed;
}
export function fromEdit(e) { // and back
  const P = app.P, c = P.cum; if (!c.length) return 0;
  let lo = 0, hi = c.length;
  while (lo < hi) { const m = (lo + hi) >> 1; if (c[m] <= e) lo = m + 1; else hi = m; }
  const i = Math.max(0, lo - 1), s = P.plan[i];
  return Math.min(s.end, s.start + (e - c[i]) * s.speed);
}
export function lineAt(t) { // the last line that starts at or before t
  const c = app.P.chunks; let lo = 0, hi = c.length;
  while (lo < hi) { const m = (lo + hi) >> 1; if (c[m].s <= t) lo = m + 1; else hi = m; }
  return lo; // chunk number (from 1), 0 before the first
}
export const overlap = (a, b, ranges) => ranges.reduce((s, r) => s + Math.max(0, Math.min(b, r[1]) - Math.max(a, r[0])), 0);
export const inside = (t, ranges) => ranges.some(r => t >= r[0] && t < r[1]);
export const total = () => (ui.original ? app.P.duration : app.P.length);
export const ax = t => (ui.original ? t : toEdit(t)); // source second to axis second
export const un = a => (ui.original ? a : fromEdit(a));
export function view(start, span) {
  const all = Math.max(total(), 0.5);
  tl.span = Math.max(0.5, Math.min(span ?? tl.span, all));
  tl.start = Math.max(0, Math.min(start ?? tl.start, all - tl.span));
}
export function zoom(f, frac) { // about the playhead when it shows, or the point at `frac` of the width
  if (frac == null) { const p = (ax(audio.currentTime) - tl.start) / tl.span; frac = p >= 0 && p <= 1 ? p : 0.5; }
  const a = tl.start + frac * tl.span; view(null, tl.span * f); view(a - frac * tl.span);
}
export function showTime(t) { const a = ax(t); if (a < tl.start || a > tl.start + tl.span) view(a - tl.span * 0.3); }
