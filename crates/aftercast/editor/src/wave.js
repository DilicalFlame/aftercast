// The two waveforms of the edit: the whole recording on top, and below it a view of what
// plays, scrolled and zoomed. Drawn on canvases, every frame.
import { app, ui, nr, tl, C, KIND, audio, q, clock, segAt, inside, ax, un, view, zoom, lineAt, seekTo, setPick, pickOn, reveal } from "./core.svelte.js";

export function fit(cv) { const d = devicePixelRatio || 1, r = cv.getBoundingClientRect(); if (cv.width !== Math.round(r.width * d)) { cv.width = Math.round(r.width * d); cv.height = Math.round(r.height * d); } const g = cv.getContext("2d"); g.clearRect(0, 0, cv.width, cv.height); return g; }

/* ---- the whole recording, in source time ---- */
let over = null, overRev = -1; // the overview without its playhead, and what it was drawn from
function paintOverview() {
  const P = app.P, peaks = nr.peaks, cv = q("#overview"), g = fit(cv), w = cv.width, h = cv.height, per = P.duration / w;
  if (!w) return;
  for (let x = 0; x < w; x++) {
    const a = Math.floor(x * per * 100), b = Math.max(a + 1, Math.floor((x + 1) * per * 100)); let m = 0;
    for (let i = a; i < b && i < peaks.length; i++) if (peaks[i] > m) m = peaks[i];
    const t = (x + 0.5) * per, i = segAt(t), bh = Math.max(1, (m / 255) * (h - 16));
    g.fillStyle = i < 0 ? "#33373f" : inside(t, P.muted) ? C.violet : P.plan[i].speed > 1 ? C.blue : C.dim;
    g.fillRect(x, (h - bh) / 2 + 3, 1, bh);
  }
  for (const it of P.items) { g.fillStyle = C[KIND[it.kind][1]]; g.fillRect((it.at / P.duration) * w - 2, 0, 5, 5); }
  over = g.getImageData(0, 0, w, h); overRev = nr.rev;
}
export function paintPlayhead(t) {
  const P = app.P, cv = q("#overview"); if (!nr.peaks || !cv) return;
  if (overRev !== nr.rev || !over || over.width !== Math.round(cv.getBoundingClientRect().width * (devicePixelRatio || 1))) paintOverview();
  if (!over || !cv.width) return;
  const g = cv.getContext("2d"), w = cv.width, h = cv.height;
  g.putImageData(over, 0, 0);
  const x0 = (un(tl.start) / P.duration) * w, x1 = Math.max(x0 + 3, (un(tl.start + tl.span) / P.duration) * w); // what the waveform below shows
  g.fillStyle = "rgba(255,255,255,.07)"; g.fillRect(x0, 0, x1 - x0, h);
  g.strokeStyle = C.faint; g.lineWidth = 1; g.strokeRect(x0 + 0.5, 0.5, x1 - x0 - 1, h - 1);
  g.fillStyle = C.text; g.fillRect((t / P.duration) * w - 1, 0, 2, h);
}

/* ---- the waveform: a view of what plays ---- */
export const RULER = 18;
const WORDS = 18, STEPS = [0.05, 0.1, 0.2, 0.5, 1, 2, 5, 10, 15, 30, 60, 120, 300, 600];
const still = document.createElement("canvas"); let stillKey = ""; // all but the selection and the playhead
export function paintDetail(t) {
  const cv = q("#detail"); if (!nr.peaks || !cv) return;
  const d = devicePixelRatio || 1, r = cv.getBoundingClientRect(), w = Math.round(r.width * d), h = Math.round(r.height * d);
  if (!w || !h) return;
  if (cv.width !== w || cv.height !== h) { cv.width = w; cv.height = h; }
  const key = [tl.start, tl.span, w, h, nr.rev, nr.wave?.top, nr.wave?.bottom].join();
  if (key !== stillKey) { stillKey = key; still.width = w; still.height = h; paintWave(still.getContext("2d"), w, h, d); }
  const g = cv.getContext("2d"), X = s => ((ax(s) - tl.start) / tl.span) * w;
  g.drawImage(still, 0, 0);
  if (ui.pick) {
    const a = X(ui.pick[0]), b = X(ui.pick[1]);
    g.fillStyle = "rgba(255,92,92,.2)"; g.fillRect(a, RULER * d, b - a, h);
    g.fillStyle = C.accent; g.fillRect(a - d / 2, 0, d, h); g.fillRect(b - d / 2, 0, d, h);
  }
  const x = X(t); g.fillStyle = C.text; g.fillRect(x - d, RULER * d, 2 * d, h);
  g.beginPath(); g.moveTo(x - 5 * d, RULER * d - 7 * d); g.lineTo(x + 5 * d, RULER * d - 7 * d); g.lineTo(x, RULER * d); g.fill();
}
function paintWave(g, w, h, d) {
  const P = app.P, peaks = nr.peaks, original = ui.original;
  const X = a => ((a - tl.start) / tl.span) * w, per = tl.span / w, pps = w / d / tl.span; // pps: pixels a second
  // On the timeline the voice is one band among the tracks (nr.wave); the ruler stays on top.
  const rt = RULER * d, top = (nr.wave?.top ?? RULER) * d, bot = ((nr.wave?.bottom ?? h / d) - WORDS) * d, mid = (top + bot) / 2, amp = bot - top - 8 * d;
  g.fillStyle = C.bg; g.fillRect(0, 0, w, h);
  g.fillStyle = "#16181c"; g.fillRect(0, 0, w, rt); g.fillRect(0, bot, w, WORDS * d);
  const band = (ranges, color) => { g.fillStyle = color; for (const [s, e] of ranges) { const a = X(ax(s)), b = X(ax(e)); if (b > 0 && a < w && b > a) g.fillRect(a, top, b - a, bot - top); } };
  if (original) band(P.removed, "#0b0c0e");
  band(P.plan.filter(s => s.speed > 1).map(s => [s.start, s.end]), "rgba(106,169,255,.12)");
  band(P.muted, "rgba(182,156,255,.13)");
  // The sound: one bar a pixel, the loudest of what the pixel covers.
  for (let x = 0; x < w; x++) {
    const s0 = un(tl.start + x * per); let s1 = un(tl.start + (x + 1) * per);
    if (!(s1 > s0) || s1 - s0 > per * 20) s1 = s0 + per; // a pixel with a cut in it
    const i0 = Math.floor(s0 * 100), i1 = Math.max(i0 + 1, Math.ceil(s1 * 100)); let m = 0;
    for (let i = i0; i < i1 && i < peaks.length; i++) if (peaks[i] > m) m = peaks[i];
    const sm = (s0 + s1) / 2, bh = Math.max(d, (m / 255) * amp);
    g.fillStyle = inside(sm, P.muted) ? "#6c5f99" : original && segAt(sm) < 0 ? "#454a54" : "#c9ccd3";
    g.fillRect(x, mid - bh / 2, 1, bh);
  }
  // Where the edit joins two stretches: a notch under the ruler.
  if (!original) { g.fillStyle = C.accent; for (let i = 1; i < P.plan.length; i++) if (P.plan[i].start - P.plan[i - 1].end > 0.02) { const x = X(P.cum[i]); if (x >= 0 && x <= w) g.fillRect(x - d / 2, top, d, 5 * d); } }
  // The lines and their words, where there is room for them.
  g.font = `${11 * d}px ${C.sans}`; g.textBaseline = "middle";
  for (const c of P.chunks) {
    if (c.noise || (c.cut && !original)) continue;
    const a = X(ax(c.s)), b = X(ax(c.e)); if (b < 0 || a > w) continue;
    if (pps >= 12) { g.fillStyle = C.line; g.fillRect(a, top, d, bot + WORDS * d - top); }
    g.fillStyle = c.cut ? C.faint : C.dim;
    if (pps >= 60 && c.w.length) {
      c.w.forEach((wd, i) => { const x = X(ax(wd[1])), end = i + 1 < c.w.length ? X(ax(c.w[i + 1][1])) : b + 20 * d; if (g.measureText(wd[0]).width <= end - x - 3 * d) g.fillText(wd[0], x + 2 * d, bot + (WORDS * d) / 2); });
    } else if (pps >= 6 && b - a > 24 * d) {
      g.save(); g.beginPath(); g.rect(a, bot, b - a - 4 * d, h - bot); g.clip(); g.fillText(c.t, a + 4 * d, bot + (WORDS * d) / 2); g.restore();
    }
  }
  // The ruler.
  const step = STEPS.find(s => s * pps >= 80) ?? 600, places = step < 0.1 ? 2 : step < 1 ? 1 : 0;
  g.font = `${10 * d}px ${C.mono}`;
  for (let k = Math.floor(tl.start / step); k * step <= tl.start + tl.span; k++) {
    const x = X(k * step); g.fillStyle = C.faint; g.fillRect(x, rt - 7 * d, d, 7 * d); g.fillText(clock(k * step, places), x + 4 * d, rt / 2);
    for (let j = 1; j < 5; j++) g.fillRect(X((k + j / 5) * step), rt - 3 * d, d, 3 * d);
  }
  for (const it of P.items) { const x = X(ax(it.at)); g.fillStyle = C[KIND[it.kind][1]]; g.fillRect(x - 3 * d, rt - 6 * d, 6 * d, 6 * d); if (it.kind === "mark") g.fillRect(x - d / 2, rt, d, h - rt); }
}
export function wavePoint(e) { const r = q("#detail").getBoundingClientRect(); return { x: e.clientX - r.left, y: e.clientY - r.top, w: r.width, s: un(tl.start + ((e.clientX - r.left) / r.width) * tl.span) }; }
function snap(s, e, width) { // to the edge of a line or a word within a few pixels (Alt: as it falls)
  const b = app.P.snaps; if (e.altKey) return s;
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
