// The two waveforms of the edit: the whole recording on top, and below it a view of what
// plays, scrolled and zoomed. Drawn on canvases, every frame.
import { app, ui, nr, tl, C, audio, q, clock, segAt, inside, ax, un, view, zoom, lineAt, seekTo, setPick, pickOn, reveal } from "./core.svelte.js";
import { tlx } from "./seq.svelte.js";

export function fit(cv) { const d = devicePixelRatio || 1, r = cv.getBoundingClientRect(); if (cv.width !== Math.round(r.width * d)) { cv.width = Math.round(r.width * d); cv.height = Math.round(r.height * d); } const g = cv.getContext("2d"); g.clearRect(0, 0, cv.width, cv.height); return g; }

// The sound as bars, each the loudest of the time it stands for: tall over a middle line.
function bar(g, x, mid, h, w) { g.beginPath(); g.roundRect(x, mid - h / 2, w, h, w / 2); g.fill(); }
export const loudest = (peaks, a, b) => { let m = 0; for (let i = Math.max(0, Math.floor(a * 100)), e = Math.max(i + 1, Math.ceil(b * 100)); i < e && i < peaks.length; i++) if (peaks[i] > m) m = peaks[i]; return m / 255; };

/* ---- the whole recording, in source time ---- */
let over = null, overRev = -1; // the overview without its playhead, and what it was drawn from
function paintOverview() {
  const P = app.P, peaks = nr.peaks, cv = q("#overview"), g = fit(cv), w = cv.width, h = cv.height, d = devicePixelRatio || 1, one = 5 * d;
  if (!w) return;
  for (let x = 4 * d; x < w - 4 * d; x += one) {
    const a = (x / w) * P.duration, b = ((x + one) / w) * P.duration, mid = (a + b) / 2, gone = segAt(mid) < 0;
    g.fillStyle = gone && !ui.original ? C.line : inside(mid, P.muted) ? C.faint : C.dim;
    bar(g, x, h / 2 + d, Math.max(3 * d, loudest(peaks, a, b) * (h - 16 * d)), 2 * d);
  }
  g.fillStyle = C.marigold;
  for (const it of P.items) { g.beginPath(); g.arc(Math.max(6 * d, (it.at / P.duration) * w), 7 * d, 3.5 * d, 0, 7); g.fill(); }
  over = g.getImageData(0, 0, w, h); overRev = nr.rev;
}
export function paintPlayhead(t) {
  const P = app.P, cv = q("#overview"); if (!nr.peaks || !cv?.clientWidth) return;
  if (overRev !== nr.rev || !over || over.width !== Math.round(cv.getBoundingClientRect().width * (devicePixelRatio || 1))) paintOverview();
  if (!over || !cv.width) return;
  const g = cv.getContext("2d"), w = cv.width, h = cv.height, d = devicePixelRatio || 1;
  g.putImageData(over, 0, 0);
  const x0 = (un(tl.start) / P.duration) * w, x1 = Math.max(x0 + 8 * d, (un(tl.start + tl.span) / P.duration) * w); // what the timeline shows
  if (x1 - x0 < w - 2 * d) { g.strokeStyle = C.text; g.lineWidth = 2 * d; g.beginPath(); g.roundRect(x0 + d, d, x1 - x0 - 2 * d, h - 2 * d, 11 * d); g.stroke(); }
  g.fillStyle = C.marigold; g.fillRect((t / P.duration) * w - d / 2, 6 * d, 1.5 * d, h - 12 * d);
}

/* ---- the timeline's own drawing: the ruler, and the voice as it plays ---- */
export const RULER = 30;
const WORDS = 18, STEPS = [0.05, 0.1, 0.2, 0.5, 1, 2, 4, 5, 10, 15, 30, 60, 120, 300, 600];
const still = document.createElement("canvas"); let stillKey = ""; // all but the selection
export function paintDetail(t) {
  const cv = q("#detail"); if (!nr.peaks || !cv) return;
  const d = devicePixelRatio || 1, r = cv.getBoundingClientRect(), w = Math.round(r.width * d), h = Math.round(r.height * d);
  if (!w || !h) return;
  if (cv.width !== w || cv.height !== h) { cv.width = w; cv.height = h; }
  const key = [tl.start, tl.span, w, h, nr.rev, nr.wave?.top, nr.wave?.bottom].join();
  if (key !== stillKey) { stillKey = key; still.width = w; still.height = h; paintWave(still.getContext("2d"), w, h, d); }
  const g = cv.getContext("2d"), X = s => ((ax(s) - tl.start) / tl.span) * w;
  g.clearRect(0, 0, w, h); g.drawImage(still, 0, 0);
  if (ui.pick) {
    const a = X(ui.pick[0]), b = X(ui.pick[1]), y = (nr.wave?.top ?? RULER) * d + d, k = ((nr.wave?.bottom ?? h / d) - (nr.wave?.top ?? RULER)) * d - 2 * d;
    g.beginPath(); g.roundRect(a, y, Math.max(2 * d, b - a), k, 9 * d);
    g.globalAlpha = 0.28; g.fillStyle = C.marigold; g.fill(); g.globalAlpha = 1; g.strokeStyle = C.marigold; g.lineWidth = 2 * d; g.stroke();
  }
}
function paintWave(g, w, h, d) {
  const P = app.P, peaks = nr.peaks, original = ui.original;
  const X = a => ((a - tl.start) / tl.span) * w, per = tl.span / w, pps = w / d / tl.span; // pps: pixels a second
  const band = nr.wave ?? { top: RULER, bottom: h / d }, top = band.top * d, words = band.bottom - band.top > 78 && pps >= 6; // the words under it, when the row is tall
  const bot = (band.bottom - (words ? WORDS : 0)) * d, mid = (top + bot) / 2, amp = bot - top - 6 * d;
  g.clearRect(0, 0, w, h);
  if (band.blocks) { // sound alone: a block for every stretch between two cuts
    g.fillStyle = C.panel; let a = 0;
    const cut = (from, to) => P.removed.some(r => r[1] > from + 0.02 && r[0] < to - 0.02), block = b => { const x = X(a), e = X(b); if (e > 0 && x < w) { g.beginPath(); g.roundRect(x + d, top + 2 * d, Math.max(2 * d, e - x - 4 * d), bot - top - 4 * d, 12 * d); g.fill(); } a = b; };
    if (!original) for (let i = 1; i < P.plan.length; i++) if (cut(P.plan[i - 1].end, P.plan[i].start)) block(P.cum[i]);
    block(original ? P.duration : P.length);
  }
  // Bars that stay with their sound as it scrolls: each stands for the same stretch of time.
  const one = 6 * d * per, from = Math.floor(tl.start / one);
  for (let k = from; k * one < tl.start + tl.span; k++) {
    const a = k * one, s0 = un(a); let s1 = un(a + one); if (!(s1 > s0) || s1 - s0 > one * 4) s1 = s0 + one; // a bar with a cut in it
    const at = (s0 + s1) / 2, m = loudest(peaks, s0, s1), gone = original && segAt(at) < 0;
    if (a > (original ? P.duration : P.length)) break;
    g.fillStyle = gone || inside(at, P.muted) ? C.line : C.text;
    if (m > 0.03) bar(g, X(a), mid, Math.max(4 * d, m * amp), 3 * d);
  }
  // Where the edit joins two stretches: a small notch.
  if (!original && !band.blocks) { g.fillStyle = C.marigold; for (let i = 1; i < P.plan.length; i++) if (P.plan[i].start - P.plan[i - 1].end > 0.02) { const x = X(P.cum[i]); if (x >= 0 && x <= w) { g.beginPath(); g.arc(x, bot - 2 * d, 2 * d, 0, 7); g.fill(); } } }
  if (words) {
    g.font = `500 ${12 * d}px Figtree, "Anek Devanagari", sans-serif`; g.textBaseline = "middle";
    for (const c of P.chunks) {
      if (c.noise || (c.cut && !original)) continue;
      const a = X(ax(c.s)), b = X(ax(c.e)); if (b < 0 || a > w) continue;
      g.fillStyle = c.cut ? C.line : C.dim;
      if (pps >= 60 && c.w.length) c.w.forEach((wd, i) => { const x = X(ax(wd[1])), end = i + 1 < c.w.length ? X(ax(c.w[i + 1][1])) : b + 20 * d; if (g.measureText(wd[0]).width <= end - x - 3 * d) g.fillText(wd[0], x, bot + (WORDS * d) / 2); });
      else if (b - a > 24 * d) { g.save(); g.beginPath(); g.rect(a, bot, b - a - 6 * d, WORDS * d); g.clip(); g.fillText(c.t, a, bot + (WORDS * d) / 2); g.restore(); }
    }
  }
  // The ruler.
  const step = STEPS.find(s => s * pps >= 150) ?? 600, places = step < 0.1 ? 2 : step < 1 ? 1 : 0;
  g.font = `500 ${13 * d}px Figtree, sans-serif`; g.textBaseline = "middle"; g.fillStyle = C.faint;
  for (let k = Math.floor(tl.start / step); k * step <= tl.start + tl.span; k++) g.fillText(clock(k * step, places), X(k * step), 15 * d);
  g.fillStyle = C.marigold;
  for (const m of P.marks ?? []) { const x = X(ax(m.at)); g.beginPath(); g.moveTo(x - 4 * d, 24 * d); g.lineTo(x + 4 * d, 24 * d); g.lineTo(x, 30 * d); g.fill(); }
}
export function wavePoint(e) { const r = q("#detail").getBoundingClientRect(); return { x: e.clientX - r.left, y: e.clientY - r.top, w: r.width, s: un(tl.start + ((e.clientX - r.left) / r.width) * tl.span) }; }
function snap(s, e, width) { // to the edge of a line or a word within a few pixels (Alt: as it falls)
  const b = app.P.snaps; if (e.altKey || !tlx.snap) return s;
  let lo = 0, hi = b.length; while (lo < hi) { const m = (lo + hi) >> 1; if (b[m] < s) lo = m + 1; else hi = m; }
  const near = [b[lo - 1], b[lo]].filter(v => v != null).sort((p, q) => Math.abs(p - s) - Math.abs(q - s))[0];
  return near != null && (Math.abs(ax(near) - ax(s)) / tl.span) * width <= 6 ? near : s;
}

// The pointer on the two canvases: drag selects, the ruler and the overview move the playhead,
// the wheel scrolls and with Ctrl zooms.
// The wheel over a stretch of the time axis `box`: along it, or with Ctrl closer and further,
// about the pointer (`here`) or the middle.
export function wheelAlong(e, box, here = true) {
  e.preventDefault(); const r = box.getBoundingClientRect(), unit = e.deltaMode ? 33 : 1;
  if (e.ctrlKey || e.metaKey) zoom(Math.exp(e.deltaY * unit * (Math.abs(e.deltaY * unit) < 50 ? 0.01 : 0.002)), here ? (e.clientX - r.left) / r.width : null);
  else view(tl.start + (((Math.abs(e.deltaX) > Math.abs(e.deltaY) ? e.deltaX : e.deltaY) * unit) / r.width) * tl.span * 1.5);
  tl.hold = performance.now() + 2500;
}
export function wire(cv, top) {
  const at = wavePoint;
  const edge = p => (pickOn() ? ui.pick.findIndex(s => Math.abs(((ax(s) - tl.start) / tl.span) * p.w - p.x) <= 5) : -1); // the end of the selection under the pointer
  cv.addEventListener("pointermove", e => { if (!cv.onpointermove) { const p = at(e); cv.style.cursor = p.y < RULER ? "pointer" : edge(p) >= 0 ? "ew-resize" : "text"; } });
  cv.addEventListener("pointerdown", e => {
    if (e.button || !app.P?.ready) return;
    const p = at(e), k = edge(p); cv.setPointerCapture(e.pointerId); tl.hold = Infinity;
    const done = () => { cv.onpointermove = cv.onpointerup = null; tl.hold = performance.now() + 1500; };
    if (p.y < RULER) { // the ruler moves the playhead
      seekTo(p.s); cv.onpointermove = ev => seekTo(at(ev).s); cv.onpointerup = done; return;
    }
    const from = k >= 0 ? ui.pick[1 - k] : e.shiftKey ? (pickOn() ? ui.pick[+(p.s < (ui.pick[0] + ui.pick[1]) / 2)] : audio.currentTime) : snap(p.s, e, p.w);
    let moved = k >= 0 || e.shiftKey; if (e.shiftKey) setPick(from, snap(p.s, e, p.w));
    cv.onpointermove = ev => { const m = at(ev); if (moved || Math.abs(m.x - p.x) > 3) { moved = true; setPick(from, snap(m.s, ev, m.w)); } };
    cv.onpointerup = () => { done(); if (!moved) { setPick(null); seekTo(p.s); } else if (pickOn()) reveal(lineAt(ui.pick[0]) || 1, true); };
  });
  cv.addEventListener("dblclick", e => { // the line under the pointer, or the pause between two
    const P = app.P, p = at(e); if (p.y < RULER) return;
    const n = lineAt(p.s), c = P.chunks[n - 1];
    if (c && p.s < c.e) setPick(c.s, c.e); else setPick(c ? c.e : 0, P.chunks[n] ? P.chunks[n].s : P.duration);
  });
  const wheel = e => wheelAlong(e, e.currentTarget, e.currentTarget === cv);
  cv.addEventListener("wheel", wheel, { passive: false });
  top.addEventListener("wheel", wheel, { passive: false });
  top.addEventListener("pointerdown", e => {
    if (e.button) return;
    const go = ev => { const r = top.getBoundingClientRect(); seekTo(((ev.clientX - r.left) / r.width) * app.P.duration); view(ax(audio.currentTime) - tl.span / 2); };
    go(e); top.setPointerCapture(e.pointerId); top.onpointermove = go;
    top.onpointerup = () => { top.onpointermove = top.onpointerup = null; reveal(lineAt(audio.currentTime) || 1, true); };
  });
}
