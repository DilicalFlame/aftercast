// The lines of the transcript, the selection over them, and the finds of Check.
import { tick } from "svelte";
import { audio } from "../player.js";
import { start } from "./jobs.js";
import { playSpan, seekTo } from "./playback.js";
import { change, doSeq, keepMarks } from "./project.js";
import { api, KIND, app, clock, nr, q, qa, skipped, toast, ui, unfolded } from "./state.svelte.js";
import { ax, inside, showTime, toEdit, total, un, view } from "./time.js";

/* ---- transcript ---- */
function whyOf(c) { // the edit that cut this line
  const m = (c.s + c.e) / 2; let why = "";
  for (const o of app.P.ops) if (!o.restore && !o.mute && inside(m, o.ranges)) why = o.why;
  return why;
}
// The transcript's rows: a kept line, or a run of cut lines folded into one row (then its
// lines, when unfolded).
// ponytail: every row is in the page; a window of rows if a long stream makes it slow.
export function scriptRows(P) {
  // A video is open: the lines are its own, what lies before and after it left out.
  const [from, to] = P.scope?.span ?? [0, Infinity];
  const out = [], lines = P.chunks.filter(c => !c.noise && c.e > from && c.s < to);
  for (let i = 0; i < lines.length; i++) {
    const c = lines[i];
    if (!c.cut) { out.push({ c }); continue; }
    let j = i; while (j + 1 < lines.length && lines[j + 1].cut) j++;
    const run = lines.slice(i, j + 1), open = unfolded.has(c.n);
    out.push({ run, first: c.n, last: run[run.length - 1].n, open, len: run.reduce((s, x) => s + x.e - x.s, 0), why: whyOf(c) });
    if (open) for (const x of run) out.push({ c: x });
    i = j;
  }
  return out;
}
export const rowOf = n => q(`#script .line[data-n="${n}"]`);
export async function reveal(n, smooth) {
  const c = app.P.chunks[n - 1]; if (!c) return;
  if (c.cut && !rowOf(n)) { // inside a folded run: unfold it
    const run = scriptRows(app.P).find(r => r.run && r.first <= n && n <= r.last);
    if (run) { unfolded.add(run.first); await tick(); }
  }
  const el = rowOf(n); if (!el) return;
  const box = q("#script"), r = el.getBoundingClientRect(), b = box.getBoundingClientRect();
  if (r.top < b.top + 40 || r.bottom > b.bottom - 60) { box.style.scrollBehavior = smooth ? "smooth" : "auto"; box.scrollTop += r.top - b.top - b.height * 0.35; }
}
export function select(n, seek) {
  ui.sel = n;
  if (seek && app.P.chunks[n - 1]) seekTo(app.P.chunks[n - 1].s);
}
export function cutLines(first, last, restore) {
  return change("api/cut", { chunks: [[first, last]], why: restore ? "restore" : "cut", kind: restore ? "restore" : "cut" });
}
// The line and the word being played, and the words of the selection, are marked on the
// rows themselves: they change many times a second.
export const playing = { line: 0, word: null };
let picked = [];
export function resetMarks() { // the rows were drawn again
  for (const a of ["now", "on", "pk"]) for (const el of qa(`#script [data-${a}]`)) delete el.dataset[a];
  playing.line = 0; playing.word = null; picked = [];
  markPicked();
}
export function markPicked() { // the selection's words, in the transcript
  for (const el of picked) delete el.dataset.pk;
  picked = []; if (!pickOn()) return;
  const [a, b] = ui.pick;
  for (const c of app.P.chunks) {
    const row = c.e > a && c.s < b && rowOf(c.n); if (!row) continue;
    for (const el of qa(".w", row)) { const s = +el.dataset.s, e = +el.dataset.e; if (Math.min(b, e) - Math.max(a, s) > (e - s) / 2) { el.dataset.pk = ""; picked.push(el); } }
  }
}
export const kept = (a, b) => app.P.chunks.slice(a - 1, b).filter(c => !c.noise && !c.cut);
/* ---- review ---- */
// Words said while thinking, gone: one of them, or many.
export const cutFillers = list => change("api/cut", { ranges: list.map(f => f.range), fillers: list.map(f => f.word), why: "filler" });
export function reviewDo(what, it) {
  const P = app.P; if (!it) return;
  if (what === "at") return; // typing a note
  select(it.first); reveal(it.first, true);
  if (it.kind === "mark") {
    if (what === "play") playSpan(Math.max(0, it.at - 2), Math.min(it.at + 3, P.duration));
    else if (what === "remove") doSeq({ do: "unmark", ids: [it.id] });
    else seekTo(it.at);
    return;
  }
  if (it.kind === "filler" && what === "play") return playSpan(Math.max(0, it.range[0] - 1), it.range[1] + 1);
  if (it.kind === "filler" && what === "cut") return cutFillers([it]);
  const b = P.chunks[(it.keep || it.last) - 1];
  if (what === "play") playSpan(it.at - 0.2, Math.min(b.e + 0.3, P.duration));
  else if (what === "skip") {
    if (it.kind === "filler") api("api/fillers/kept", { words: [it.word] }).catch(() => {});
    skipped.add(it.key); localStorage.setItem("skipped:" + P.folder, JSON.stringify([...skipped]));
    app.P = { ...P, items: P.items.filter(x => x !== it) }; nr.rev++;
  }
  else if (what === "cut") change("api/cut", { chunks: [[it.first, it.last]], why: KIND[it.kind][2] });
  else if (what === "split") start("api/split", { chunk: it.first });
  else seekTo(it.at);
}
// A marker at a second of the recording; a clip's own where one is named.
export function mark(t = audio.currentTime, more = {}) { toast("Marked " + clock(ax(t))); return doSeq({ do: "marker", at: ax(t), ...more }); }
/* ---- the selection: a stretch of the source, picked on the waveform or over words ---- */
// It is the stretch between in and out too, and is kept with the timeline. `half`: in or out
// alone, until the other is set.
let keeping;
export function setPick(a, b) {
  ui.half = null; keepPick();
  ui.pick = a == null ? null : [Math.max(0, Math.min(a, b)), Math.min(app.P.duration, Math.max(a, b))];
  markPicked();
}
export function setHalf(end, t = audio.currentTime) { // in (0) or out (1) set where the playhead is
  const other = ui.pick?.[1 - end] ?? (ui.half?.end === 1 - end ? ui.half.at : null);
  if (other != null && (end ? t > other + 0.05 : t < other - 0.05)) return setPick(t, other);
  setPick(null); ui.half = { end, at: t };
}
function keepPick() {
  clearTimeout(keeping);
  const name = app.P?.name;
  keeping = setTimeout(() => {
    if (app.P?.name !== name || !app.Q) return;
    const [from, to] = pickOn() ? ui.pick : ui.half ? [[ui.half.at, null], [null, ui.half.at]][ui.half.end] : [null, null], of = t => (t == null ? null : ax(t));
    keepMarks({ do: "marks", from: of(from), to: of(to) });
  }, 400);
}
export function keptPick(m) { // as the timeline has it, when a project opens
  if (m?.in != null && m.out != null) ui.pick = [m.in, m.out]; else if (m) ui.half = m.in != null ? { end: 0, at: m.in } : { end: 1, at: m.out };
}
export const pickOn = () => !!ui.pick && ui.pick[1] - ui.pick[0] >= 0.05;
export function pickDo(what) {
  if (!pickOn()) return;
  const [a, b] = ui.pick, send = (kind, why) => { setPick(null); getSelection().removeAllRanges(); change("api/cut", { ranges: [[a, b]], why, kind }); };
  if (what === "play") playSpan(a, b, { loop: ui.loop });
  else if (what === "loop") { ui.loop = !ui.loop; if (ui.loop) playSpan(a, b, { loop: true }); else if (nr.span) nr.span.loop = false; }
  else if (what === "preview") playSpan(un(Math.max(0, ax(a) - 1.5)), un(Math.min(total(), ax(b) + 1.5)), { hole: [a, b] });
  else if (what === "cut") send("cut", "cut");
  else if (what === "lift" || what === "extract") { setPick(null); getSelection().removeAllRanges(); doSeq({ do: what, from: ax(a), to: ax(b) }); }
  else if (what === "mute") send("mute", "silence");
  else if (what === "restore") send("restore", "restore");
  else if (what === "zoom") { const len = ax(b) - ax(a); view(ax(a) - len * 0.1, len * 1.2); }
  else if (what === "clear") { setPick(null); getSelection().removeAllRanges(); }
}
export function onSelection() { // words dragged over become the selection
  const s = getSelection(); if (!s.rangeCount || s.isCollapsed || !app.P?.ready) return;
  const got = qa("#script .line:not(.cut) .w").filter(w => s.containsNode(w, true));
  if (!got.length) return;
  setPick(+got[0].dataset.s, +got[got.length - 1].dataset.e); showTime(ui.pick[0]);
}
