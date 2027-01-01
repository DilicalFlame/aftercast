// What the page knows and does: the state every part reads, and the edit, the playback and
// the jobs that change it. The parts (the .svelte files) draw from it and redraw by themselves.
import { audio } from "./player.js";
import { tick } from "svelte";
import { SvelteSet } from "svelte/reactivity";
import { times } from "./md.js";
import { paintDetail, paintPlayhead } from "./wave.js";

export const q = (s, el = document) => el.querySelector(s);
export const qa = (s, el = document) => [...el.querySelectorAll(s)];
export const esc = s => String(s).replace(/[&<>"]/g, c => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" }[c]));
export const clock = (t, d = 1) => { t = +Math.max(0, t).toFixed(d); const m = Math.floor(t / 60); return m + ":" + (t % 60).toFixed(d).padStart(d ? 3 + d : 2, "0"); };
export const secs = t => (t >= 60 ? clock(t, 0) : t.toFixed(1) + " s");

/* ---- the letters of the lines: kept on this computer ---- */
export const FONTS = [ // Hindi typefaces: the name, then its files and their weights
  ["Anek Devanagari", {}], // the app's own
  ["Mukta", { "Mukta-Regular": 400, "Mukta-SemiBold": 600 }],
  ["Hind", { "Hind-Regular": 400, "Hind-SemiBold": 600 }],
  ["Noto Sans Devanagari", { NotoSansDevanagari: "100 900" }],
  ["Tiro Devanagari Hindi", { "TiroDevanagariHindi-Regular": 400 }],
  ["Nirmala UI", {}], // the one Windows has
];
for (const [name, files] of FONTS) for (const [file, weight] of Object.entries(files)) // fetched when first drawn
  document.fonts.add(new FontFace(name, `url(font/${file}.woff2)`, { weight: String(weight), unicodeRange: "U+0900-097F, U+1CD0-1CFF, U+200C-200D, U+25CC, U+A8E0-A8FF" }));
export const LETTERS = { font: "Anek Devanagari", size: 17 };
export const letters = $state({ ...LETTERS });
try { Object.assign(letters, JSON.parse(localStorage.getItem("letters"))); } catch {}
export function setLetters(change) {
  Object.assign(letters, change); localStorage.setItem("letters", JSON.stringify(letters));
  const s = document.documentElement.style;
  s.setProperty("--hindi", JSON.stringify(letters.font)); s.setProperty("--script-size", letters.size + "px");
}
export const C = {}; // the theme's colours, for the canvases
export function paintLook() {
  for (const k of ["ink", "page", "panel", "raised", "hover", "line", "text", "dim", "faint", "marigold", "marigold-text", "red", "sky", "sky-text", "moss-text", "ui", "accent", "blue", "amber", "violet", "teal", "green", "bg", "sans", "mono"])
    C[k] = getComputedStyle(document.documentElement).getPropertyValue("--" + k).trim();
  nr.rev++;
}
new MutationObserver(paintLook).observe(document.documentElement, { attributeFilter: ["data-theme"] });

/* ---- state ---- */
// What the server sent, each replaced whole when it changes: project, settings, assistant,
// projects, job.
class Store {
  P = $state.raw(null); S = $state.raw(null); A = $state.raw(null);
  V = $state.raw(null); // the videos cut from the recording
  Prompts = $state.raw([]); // the prompts kept for Claude
  Pub = $state.raw(null); // what the stream shows on YouTube: chapters, description
  Q = $state.raw(null); // the timeline over the edit, the storyboard, what each clip plays
  job = $state.raw(null); claude = $state.raw(null); // the work that runs, and Claude's beside it
  toast = $state.raw(null);
}
export const app = new Store();
export const ui = $state({
  view: "edit", sel: 0, original: false, rate: 1, pick: null, loop: false, review: 0, spell: -1, checking: false, fixed: false, // fixed: the words already put right are listed
  folder: null, draft: "", pasted: [], fresh: false, steps: -1, noScope: false, // the open project; the talk with Claude
  playing: false,
  pen: null, // the points of an outline being drawn on the canvas, with how: { points, smooth }
  shuttle: 0, // below 0: playing backwards, at that speed
  video: null, // the video open in Videos
  model: "sonnet", // which Claude is asked: Sonnet whenever the page opens
  scrub: false, // the small copy of the picture, for looking through it fast, is there
  pic: "", // the picture to look at: "" not asked yet, ok, making (its copy), none (sound only)
  moving: false, // the picture in hand is moved about on the canvas
  join: "", // the clip whose way in is being chosen
  without: false, // the recording is not where it was, and is edited without it
  swap: null, // a picture or a sound is being chosen: { clip, sounds, done, first, at }
  rev: 0, // goes up when the sound's shape was read again
  exported: "", // the kind of the export that has just ended
  compare: false, // what Check found is shown close up
  carry: false, // Videos goes on playing from where Edit was
  rewrite: 0, // the line being written again by hand
});
export const unfolded = new SvelteSet(); // cut runs shown line by line, by their first line
export const skipped = new SvelteSet(); // finds of Review passed over
// What nothing draws from: `rev` grows whenever what the waveforms show has changed.
export const nr = { rev: 0, span: null, scrolled: 0, peaks: null, sound: "", pointer: { clientX: 0, clientY: 0 }, wave: null, picked: () => [] }; // picked: the clips in hand; wave: the voice's band on the timeline, {top, bottom} in pixels
export const tl = { start: 0, span: 30, hold: 0, set: false }; // seconds of the waveform's axis; hold: no page turns before this
export { audio } from "./player.js";
audio.onchange = () => (ui.playing = !audio.paused);
export const KIND = {
  mark: ["Your marks", "green", "mark"], retake: ["Said twice", "amber", "said twice"], false_start: ["False starts", "violet", "false start"],
  cue: ["Cue words", "teal", "cue"], mumble: ["Mumbled", "teal", "mumble"], slow: ["Said slowly", "dim", "slow"],
};
setLetters({}); paintLook();

export async function api(path, body) {
  const r = await fetch(path, body === undefined ? {} : {
    method: "POST", headers: { "content-type": "application/json", "x-aftercast": "1" }, body: JSON.stringify(body),
  });
  if (!r.ok) throw new Error((await r.text()) || r.statusText);
  return r.json();
}
let toastTimer;
export function toast(html, bad, ms = bad ? 9000 : 3000) {
  app.toast = { html, bad }; clearTimeout(toastTimer); toastTimer = setTimeout(() => (app.toast = null), ms);
}
export const fail = e => toast(esc(e.message || e), true);
export async function change(path, body) { try { apply(await api(path, body)); } catch (e) { fail(e); } }
// One step back through the edit, or forward again.
export async function stepBack(redo) { try { apply(await api("api/history", { redo })); await loadSeq(); toast(redo ? "Redone" : "Undone", false, 1200); } catch (e) { toast(esc(e.message || e)); } }

/* ---- the timeline: clips on tracks over the edit, in recording seconds (ai/timeline.json) ---- */
export async function loadSeq() { try { app.Q = await api("api/seq"); syncVoice(); } catch (e) { fail(e); } }
// What plays after the recording ends is in the transcript: its lines move and go with their
// clips, and what is new on the voiceover track is listened to.
let voiced = "";
async function syncVoice() {
  if (!app.P?.ready || !app.Q) return;
  const sig = app.P.name + JSON.stringify(app.Q.seq.clips.filter(c => c.track === "a1" || c.start >= app.P.duration - 0.05).map(c => [c.id, c.track, c.start, c.end, c.from]));
  if (sig === voiced) return;
  try {
    const got = await api("api/voice/sync", {});
    if (got.busy) return;
    voiced = sig;
    if (got.hearing) { toast("Listening to the voiceover. Its words join the transcript."); poll(); }
    else if (got.moved) apply(await api("api/project"));
  } catch (e) { fail(e); }
}
let saving = Promise.resolve();
// At once in the page, then on the server, where each save is one step of undo.
let saves = 0; // the saves asked for: only the last one's answer replaces what the page has
export function saveSeq(seq) {
  app.Q = { ...app.Q, seq };
  const me = ++saves;
  saving = saving.then(() => api("api/seq", { seq })).then(got => { if (me === saves) { app.Q = got; syncVoice(); } }, fail);
  return saving;
}

/* ---- time: the plan is what plays ---- */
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

/* ---- the project as the server sent it, and what the page works out from it ---- */
function gapInfo(g) { // one pause: how long it is, and how long it plays
  const P = app.P, quiet = g[1] - g[0] - overlap(g[0], g[1], P.removed);
  const left = P.plan.reduce((s, r) => s + Math.max(0, Math.min(g[1], r.end) - Math.max(g[0], r.start)) / r.speed, 0);
  return { g, quiet, left, alt: Math.abs(left - quiet) >= 0.05, own: P.pauses.own.some(o => o.at >= g[0] && o.at < g[1]) };
}
export function apply(p) {
  nr.rev++;
  app.P = p; // what follows is added before anything draws from it
  if (ui.folder !== p.folder) { // another project: nothing of the last one carries over
    app.V = null; app.Pub = null; app.Q = null;
    Object.assign(ui, { folder: p.folder, video: null, pic: "", scrub: false, sel: 0, pick: null, review: 0, spell: -1, fresh: false, draft: "", pasted: [], steps: -1, next: null, after: false });
    unfolded.clear(); skipped.clear();
    for (const k of JSON.parse(localStorage.getItem("skipped:" + p.folder) || "[]")) skipped.add(k);
    tl.set = false; nr.peaks = null; nr.sound = ""; audio.pause();
  }
  if (!p.ready) { if (ui.view !== "library" && ui.view !== "motion") ui.view = "prepare"; return; }
  p.cum = []; let at = 0;
  for (const s of p.plan) { p.cum.push(at); at += (s.end - s.start) / s.speed; }
  p.pz = p.gaps.map(gapInfo);
  p.gapOf = new Map(p.pz.map(x => [x.g[0].toFixed(2), x]));
  p.tags = new Map();
  const tag = (n, k) => p.tags.set(n, [...(p.tags.get(n) || []), k]);
  const found = [];
  for (const r of p.found.retakes) { tag(r.first, r.kind); found.push({ kind: r.kind, first: r.first, last: r.last, keep: r.keep }); }
  for (const [k, list] of [["cue", p.found.cues], ["mumble", p.found.mumbles], ["slow", p.found.slow]])
    for (const n of list) { tag(n, k); found.push({ kind: k, first: n, last: n }); }
  for (const it of found) { it.at = p.chunks[it.first - 1].s; it.key = it.kind + ":" + it.at.toFixed(2); }
  p.items = [
    ...p.marks.map(m => ({ kind: "mark", at: m.at, note: m.note, first: lineAt(m.at) || 1 })),
    ...found.filter(it => !skipped.has(it.key)),
  ];
  ui.review = Math.max(0, Math.min(ui.review, p.items.length - 1));
  p.spells = p.spelling.found.map((f, i) => ({ ...f, id: i })).filter(f => !p.chunks[f.n - 1].cut && !p.chunks[f.n - 1].noise);
  p.spellOf = new Map(p.spells.map(f => [f.n + ":" + f.i, f]));
  const snaps = [0, p.duration];
  for (const c of p.chunks) { snaps.push(c.s, c.e); for (const w of c.w) snaps.push(w[1], w[2]); }
  p.snaps = Float64Array.from(snaps).sort();
  if (!tl.set) { tl.set = true; view(0, 30); } else view();
  if (ui.view === "videos" && !p.videos) ui.view = "edit";
}
export function show(v) {
  // A change of tab does not stop what plays: Videos takes it over, and hands it back.
  if (v === "videos" && ui.view !== "videos") { ui.carry = !audio.paused; audio.pause(); }
  ui.view = v;
  if (v === "videos") loadVideos();
  if (v === "edit" && app.P?.scope) scope(); // the whole of it again
  if (v !== "prepare") return;
  api("api/settings").then(got => (app.S = got), fail); // what the edit changed since shows
}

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
let lastLine = 0, lastWord = null, picked = [];
export function resetMarks() { // the rows were drawn again
  for (const a of ["now", "on", "pk"]) for (const el of qa(`#script [data-${a}]`)) delete el.dataset[a];
  lastLine = 0; lastWord = null; picked = [];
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

/* ---- Claude: the owner's own Claude Code, working through aftercast's commands ---- */
export const SUGGEST = [
  "Edit the whole recording: cut the retakes and false starts, keeping the later take.",
  "Look for retakes that are still in the edit.",
  "Read the joins of the cuts and tell me which may sound wrong.",
];
// Who answers: the Claude chosen, or a model at Groq (`groq:<model>`). Without Claude Code, Groq's first.
export const groqModels = () => (app.S?.keys?.length ? app.S.agent_models : []);
export const theModel = () => (ui.model.startsWith("groq:") || app.A?.claude || !groqModels().length ? ui.model : "groq:" + groqModels()[0]);
// Keys go to the shortcuts wherever the focus is, except where text is typed. A control
// that was clicked lets go of the focus, so Space does not press it again.
export const typingIn = e => !!e.target.closest?.("textarea, [contenteditable], input:not([type=range], [type=checkbox], [type=radio])");
export const letGo = e => e.target.closest?.("button, select, input")?.blur();
export const canAsk = () => (theModel().startsWith("groq:") ? groqModels().length > 0 : !!app.A?.claude);
// Claude waits only for work that writes the lines or the timeline too, not for an export.
export const askBusy = () => !!app.claude?.running || (!!app.job?.running && ["prepare", "split", "hear", "fill"].includes(app.job.kind));
// The clock the player shows: how it says a second of the recording, and the way back.
export const shown = { get end() { return app.P?.ready ? total() : undefined; }, show: t => clock(ax(t), 0), source: un, go: t => { seekTo(t); reveal(lineAt(t) || 1, true); } };
export function sendAsk(text, video, how = shown) {
  const prompt = (text ?? ui.draft).trim(), pictures = text === undefined ? ui.pasted : [];
  if (!prompt && !pictures.length) return;
  if (pictures.length && theModel().startsWith("groq:")) return toast("Groq cannot see pictures. Choose Claude", true);
  if (askBusy()) return toast(app.claude?.running ? "Claude is still working" : esc(doing(app.job)) + ". Ask when that is done");
  // Where the playhead is goes along each time, so "this clip" and "here" say which.
  const at = video?.source ?? audio.currentTime, here = app.P?.ready ? { at, edit: toEdit(at), picked: nr.picked() } : undefined;
  const body = { prompt, here, pictures: pictures.map(p => p.slice(p.indexOf(",") + 1)), times: app.P?.ready && !(video && "motion" in video) ? times(prompt, how).map(([t, at]) => [t, how.source(at)]) : [], fresh: ui.fresh, model: theModel(), ...(video ? (video.board ? { board: true } : "motion" in video ? { motion: video.motion, motion_at: video.at } : { video }) : pickOn() && !ui.noScope ? { range: [...ui.pick] } : {}) };
  if (ui.fresh && app.A) app.A = { ...app.A, turns: [] };
  ui.fresh = false; if (text === undefined) { ui.draft = ""; ui.pasted = []; } if (!video) openPanel("assistant");
  start("api/assistant", body);
}
export function askAbout(a, b) { setPick(a, b); ui.noScope = false; openPanel("assistant"); tick().then(() => q("#askbox")?.focus()); }
async function chatTick() { // while Claude works: what it did so far, and its cuts as they come
  app.A = await api("api/assistant");
  if (app.P?.ready && app.A.ops !== app.P.ops.length) apply(await api("api/project"));
  if (ui.view === "videos") await loadVideos(); // what it does to a video shows as it goes
  if (ui.view === "edit" && app.Q) await loadSeq(); // and what it lays on the timeline
}
export const kept = (a, b) => app.P.chunks.slice(a - 1, b).filter(c => !c.noise && !c.cut);

/* ---- review ---- */
export function reviewDo(what, it) {
  const P = app.P; if (!it) return;
  if (what === "at") return; // typing a note
  select(it.first); reveal(it.first, true);
  if (it.kind === "mark") {
    if (what === "play") playSpan(Math.max(0, it.at - 2), Math.min(it.at + 3, P.duration));
    else if (what === "remove") change("api/mark", { at: it.at, remove: true });
    else seekTo(it.at);
    return;
  }
  const b = P.chunks[(it.keep || it.last) - 1];
  if (what === "play") playSpan(it.at - 0.2, Math.min(b.e + 0.3, P.duration));
  else if (what === "skip") {
    skipped.add(it.key); localStorage.setItem("skipped:" + P.folder, JSON.stringify([...skipped]));
    app.P = { ...P, items: P.items.filter(x => x !== it) }; nr.rev++;
  }
  else if (what === "cut") change("api/cut", { chunks: [[it.first, it.last]], why: KIND[it.kind][2] });
  else if (what === "split") start("api/split", { chunk: it.first });
  else seekTo(it.at);
}
export function mark(t = audio.currentTime) { const at = +t.toFixed(2); change("api/mark", { at }); toast("Marked " + clock(toEdit(at))); }

/* ---- the selection: a stretch of the source, picked on the waveform or over words ---- */
export function setPick(a, b) {
  ui.pick = a == null ? null : [Math.max(0, Math.min(a, b)), Math.min(app.P.duration, Math.max(a, b))];
  markPicked();
}
export const pickOn = () => !!ui.pick && ui.pick[1] - ui.pick[0] >= 0.05;
export function pickDo(what) {
  if (!pickOn()) return;
  const [a, b] = ui.pick, send = (kind, why) => { setPick(null); getSelection().removeAllRanges(); change("api/cut", { ranges: [[a, b]], why, kind }); };
  if (what === "play") playSpan(a, b, { loop: ui.loop });
  else if (what === "loop") { ui.loop = !ui.loop; if (ui.loop) playSpan(a, b, { loop: true }); else if (nr.span) nr.span.loop = false; }
  else if (what === "preview") playSpan(un(Math.max(0, ax(a) - 1.5)), un(Math.min(total(), ax(b) + 1.5)), { hole: [a, b] });
  else if (what === "cut") send("cut", "cut");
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

/* ---- playback ---- */
export function seekTo(t) { audio.currentTime = Math.max(0, Math.min(t, app.P.duration)); nr.span = null; showTime(audio.currentTime); }
export function play() { nr.span = null; const i = segAt(audio.currentTime); if (!ui.original && i < 0) skipTo(~i); audio.play(); }
export function playSpan(a, b, opt = {}) { nr.span = { a, b, ...opt }; audio.currentTime = Math.max(0, a); showTime(a); audio.play(); } // a stretch, then stop
function skipTo(n) { if (n < app.P.plan.length) audio.currentTime = app.P.plan[n].start; else audio.pause(); } // the next stretch that plays
// Shuttling: `way` 1 plays on, faster at each press; -1 plays backwards, faster at each.
let backing = 0;
function stopBacking() { cancelAnimationFrame(backing); backing = 0; ui.shuttle = 0; }
export function shuttle(way) {
  if (way > 0) {
    stopBacking();
    if (audio.paused) { ui.rate = 1; play(); } else ui.rate = ui.rate < 2 ? 2 : Math.min(4, ui.rate * 2);
    return;
  }
  const speed = ui.shuttle < 0 ? Math.min(8, -ui.shuttle * 2) : 1;
  stopBacking(); audio.pause(); nr.span = null; ui.shuttle = -speed;
  // A player cannot run backwards: the playhead is walked back, in silence.
  let then = performance.now();
  const step = () => {
    const at = performance.now(), back = ax(audio.currentTime) - ((at - then) / 1000) * -ui.shuttle;
    then = at;
    if (!audio.seeking || back <= 0) seekTo(un(Math.max(0, back)));
    if (back <= 0) return stopBacking();
    backing = requestAnimationFrame(step);
  };
  backing = requestAnimationFrame(step);
}
export function stepFrame(n) { stopBacking(); audio.pause(); seekTo(un(Math.max(0, Math.min(total(), ax(audio.currentTime) + n / (app.Q?.seq.fps || 30))))); }
// To the next place something begins or ends (`way` 1), or the one before (-1); Infinity: to the end of it all.
export function toEdge(way) {
  stopBacking();
  const now = ax(audio.currentTime);
  const marks = [0, total(), ...(app.Q?.seq.clips ?? []).flatMap(c => [ax(c.start), ax(c.end)])].sort((a, b) => a - b);
  const to = !Number.isFinite(way) ? (way > 0 ? total() : 0) : way > 0 ? marks.find(m => m > now + 0.02) ?? total() : marks.findLast(m => m < now - 0.05) ?? 0;
  seekTo(un(to));
}
export function toggle() { if (ui.shuttle < 0) return stopBacking(); if (!audio.paused) audio.pause(); else if (pickOn()) pickDo("play"); else play(); }
export function setMode(orig) { // the waveform shows what plays: keep the playhead where it is on screen
  const t = audio.currentTime, f = (ax(t) - tl.start) / tl.span;
  ui.original = orig; nr.rev++; view(ax(t) - (f >= 0 && f <= 1 ? f : 0.3) * tl.span);
}
let drawn = "", looked = 0; // what the last frame was drawn from, and when
export function frame() { // every frame while the edit shows
  const P = app.P; if (!P?.ready || (ui.view === "videos")) return;
  const t = audio.currentTime, sp = nr.span;
  if (!audio.paused && !audio.seeking) {
    if (sp?.hole && t >= sp.hole[0] && t < sp.hole[1]) audio.currentTime = sp.hole[1];
    else if (sp && t >= sp.b) { if (sp.loop) audio.currentTime = sp.a; else { audio.pause(); nr.span = null; } }
    else if (!ui.original && !sp?.raw) {
      let i = segAt(t + 0.02);
      if (i < 0) { i = ~i; skipTo(i); }
      const want = (P.plan[i]?.speed || 1) * ui.rate;
      if (Math.abs(audio.playbackRate - want) > 0.01) audio.playbackRate = want;
    } else if (Math.abs(audio.playbackRate - ui.rate) > 0.01) audio.playbackRate = ui.rate;
    audio.muted = !ui.original && !sp?.raw && inside(t, P.muted);
    // The waveform turns its page when the playhead runs off it.
    const a = ax(t);
    if (performance.now() > tl.hold && (a < tl.start || a > tl.start + tl.span * 0.97)) view(a - tl.span * 0.06);
  }
  // Held still, nothing below changes: then a look four times a second is enough.
  const box = q("#detail"), still = audio.paused && [t, nr.rev, tl.start, tl.span, ui.pick, ui.original, nr.wave?.top, nr.wave?.bottom, !!nr.peaks, C.text, box?.clientWidth, box?.clientHeight].join();
  if (still && still === drawn && performance.now() - looked < 250) return;
  drawn = still; looked = performance.now();
  const now = q("#now"), at = clock(ax(t), 0); if (now && now.textContent !== at) now.textContent = at;
  const n = lineAt(t), c = P.chunks[n - 1], here = c && t < c.e + 0.05 && !c.noise ? n : 0;
  if (here !== lastLine) {
    const was = rowOf(lastLine), row = rowOf(here);
    if (was) delete was.dataset.now;
    if (row) row.dataset.now = "";
    lastLine = here;
    if (here && !audio.paused && performance.now() - nr.scrolled > 2500) { reveal(here, true); nr.scrolled = 0; }
  }
  const row = here && rowOf(here), word = row && qa(".w", row).find(w => +w.dataset.s <= t && t < +w.dataset.e);
  if (word !== lastWord) { if (lastWord) delete lastWord.dataset.on; if (word) word.dataset.on = ""; lastWord = word; }
  paintPlayhead(t); paintDetail(t);
}

/* ---- jobs ---- */
let again = null, polling = false, label = ""; // the last job asked for
// The whole video with its shorts is two jobs and one export: one bar goes through both.
const FIRST = 0.65;
const inOne = job => ({ ...job, fraction: job.kind === "video" && ui.next ? job.fraction * FIRST : job.kind === "videos" && ui.after ? FIRST + (1 - FIRST) * job.fraction : job.fraction });
const saw = { job: 0, claude: 0 }; // the work this page saw run, by its number: when it ends, that is told
export async function start(path, body) {
  const claude = path === "api/assistant";
  try {
    if (!claude) { again = [path, body || {}]; label = ""; }
    const got = await api(path, body || {}), who = claude ? "claude" : "job";
    app[who] = claude ? got : inOne(got); saw[who] = got.id; poll();
  } catch (e) { fail(e); }
}
export const canContinue = path => !!again && again[0] === path;
export const startAgain = () => again && start(...again);
export async function poll() {
  if (polling) return; polling = true;
  try {
    for (;;) {
      const job = await api("api/job"), claude = job.claude;
      // A step of Prepare ended and the next began: where the steps stand is read again.
      if (job.kind === "prepare" && job.label !== label && app.P?.open) { label = job.label; app.S = await api("api/settings"); }
      app.job = inOne(job); app.claude = claude;
      if (claude.running) await chatTick();
      // Each video of an export shows as exported, and plays, once it is.
      const ready = job.batch?.filter(e => e.state === "done").length;
      if (job.running && job.kind === "videos" && app.V && ready !== label) { label = ready; await loadVideos(); }
      const over = [];
      for (const [who, work] of [["job", job], ["claude", claude]]) {
        if (work.running) saw[who] = work.id;
        else if (saw[who] && work.id >= saw[who]) { saw[who] = 0; over.push(work); }
      }
      for (const work of over) await ended(work);
      if (!job.running && !claude.running && !saw.job && !saw.claude) break;
      if (!over.length) await new Promise(r => setTimeout(r, 400));
    }
  } catch (e) { return fail(e); } finally { polling = false; }
}
async function ended(job) { // what comes after it: said, shown, or the next thing started
  try {
    if (job.kind === "videos") ui.after = false;
    const claude = job.kind === "assistant", first = job.kind === "prepare" && !job.error && !job.stopped && !app.P?.ready;
    if (job.stopped) toast(`${job.kind === "export" ? "Export stopped. The last file is kept." : claude ? "Stopped. The cuts so far are kept." : `Stopped while ${esc(doing(job).replace(/^./, x => x.toLowerCase()))}. What was done is kept.`}${again && !claude ? '<button class="tx go" data-again="1">Continue</button>' : ""}`, false, 12000);
    else if (job.error && job.kind === "prepare" && ui.view === "prepare") {} // the page says it itself
    else if (job.error) toast(esc(job.error.split("\n")[0]), true);
    else if (["export", "video", "videos"].includes(job.kind) && !ui.next) {
      ui.exported = job.kind;
      if (ui.view !== "edit" || !panelShown("export")) toast(`Exported.${ui.view === "edit" ? '<button class="tx" data-out="1">See it</button>' : ""}`, false, 9000);
    }
    if (job.kind === "video" && !job.error && !job.stopped) {
      // A recording of sound alone has its picture now: Videos cuts shorts from it.
      if (!app.P?.picture) { ui.pic = ""; ui.scrub = false; wantPicture(); }
    }
    if (job.stopped || job.error) {}
    else if (job.kind === "preview") { toast("Preview ready."); if (!app.P?.picture) { ui.pic = ""; ui.scrub = false; wantPicture(); } }
    else if (!["picture", "calibrate", "export", "video", "videos", "motion"].includes(job.kind)) toast("Done.");
    if (job.kind === "calibrate") { await loadPublish(); if (!job.error && !job.stopped) toast(`Measured: the video runs ${(app.Pub.offset_ms / 1000).toFixed(1)} s behind. The chapters are moved.`); }
    if (job.kind === "picture") { ui.pic = job.error || job.stopped ? "" : "ok"; if (ui.pic) wantScrub(); }
    await load();
    if (job.kind === "preview" && ui.toVideos) { // asked for Videos: it opens on the small picture
      ui.toVideos = false;
      if (!job.error && !job.stopped && app.P?.videos) show("videos");
    }
    // The storyboard found its pictures: the preview to watch is made next.
    if (job.kind === "fill" && !job.error && !job.stopped && app.Q?.seq.clips.length) return start("api/seq/render", { draft: true });
    if (ui.next && !claude) { // an export asked for while the video was being made
      const ids = ui.next, go = !job.error && !job.stopped; ui.after = go && job.kind === "video";
      if (go) await start("api/videos/export", { ids });
      ui.next = null; // only now: until then the first one is not the end of it
      if (go) return;
    }
    if (claude && app.V) await loadVideos();
    if (first && app.P.ready) { // prepared for the first time: on to the edit, by Claude first if asked
      show("edit");
      if (app.S.first_edit && canAsk() && !app.A.turns.length && !app.P.ops.length) sendAsk(SUGGEST[0]);
    }
  } catch (e) { fail(e); }
}
export const stop = () => api("api/stop", {}).catch(fail);
export const stopClaude = () => api("api/stop", { claude: true }).catch(fail);
// Whether the running job is an export: it is shown and stopped by the Export buttons.
export const exporting = () => !!app.job?.running && ["export", "videos", "video"].includes(app.job.kind);
export async function setting(body) { try { app.S = await api("api/settings", body); } catch (e) { fail(e); } }

/* ---- what the running job is at, in words: the server names its steps for itself ---- */
const STEPS = {
  ingest: "Taking in the recording", vod: "Getting YouTube's copy", calibrate: "Measuring the delay", audio: "Reading the sound", clean: "Cleaning the voice",
  vocab: "Gathering terms", transcribe: "Writing the words", correct: "Fixing terms", emotion: "Reading emotion", voice: "Reading tone of voice", silence: "Finding silences",
  git: "Reading commits", frames: "Saving frames", ocr: "Reading the screen", activity: "Reading activity", segments: "Finding chapters", secrets: "Checking for secrets",
  index: "Indexing", library: "Adding to the library", pauses: "Finding pauses", chunks: "Finding lines", assistant: "Claude is editing",
  downloading: "Downloading", probe: "Reading files", scenes: "Finding scenes", thumbs: "Making thumbnails", caption: "Describing files", embed: "Making files findable",
  "finding pictures": "Finding pictures", "finding sounds": "Finding sounds", Storyboard: "Drawing the storyboard", Draft: "Rendering a draft", Rendering: "Rendering",
};
const KINDS = {
  prepare: "Preparing", export: "Exporting", videos: "Exporting", video: "Making the video", preview: "Making the preview", picture: "Getting the picture ready",
  fill: "Finding pictures and sounds", hear: "Hearing again", split: "Splitting the line", calibrate: "Measuring the delay", motion: "Animating",
  assets: "Updating the library", assistant: "Claude is working",
};
export function doing(job) {
  if (job.kind === "videos") {
    const n = job.batch?.length ?? 0, over = job.batch?.filter(e => ["done", "failed", "stopped"].includes(e.state)).length ?? 0;
    return n > 1 ? `Exporting, ${over} of ${n} done` : "Exporting";
  }
  // The steps inside an export or a render are ffmpeg's business.
  const own = ["export", "video", "preview", "picture", "split", "assistant"].includes(job.kind);
  return (!own && STEPS[job.label]) || KINDS[job.kind] || "Working";
}

/* ---- the tab this project is in ---- */
const project = new URLSearchParams(location.search).get("p");
export const tab = parent.editors?.get(project) ?? { go() {}, ready() {}, title() {}, busy() {}, key() {} };

/* ---- the panels at the left: which, in what order, how wide ---- */
export const PANELS = { add: "Add", words: "Words", review: "Check", pauses: "Pauses", spelling: "Spelling", board: "Board", layers: "Layers", chapters: "Chapters", pictures: "Pictures", assistant: "Claude", history: "History", export: "Export" };
const ALIAS = { check: "review", claude: "assistant", storyboard: "board", description: "chapters" }; // as links name them
export const dock = $state({ order: Object.keys(PANELS), hidden: [], at: "words", open: true });
try { Object.assign(dock, JSON.parse(localStorage.getItem("panels"))); } catch {}
export function setDock(change) { // every panel is there once, in the order it was put
  Object.assign(dock, change);
  const all = Object.keys(PANELS); dock.order = dock.order.filter((id, i, o) => id in PANELS && o.indexOf(id) === i);
  for (const id of all) if (!dock.order.includes(id)) { const i = dock.order.indexOf(all[all.indexOf(id) - 1]); dock.order.splice(i + 1, 0, id); } // a new one after its neighbour
  if (!(dock.at in PANELS)) dock.at = "words";
  localStorage.setItem("panels", JSON.stringify(dock));
}
setDock({});
export const panelShown = id => dock.open && dock.at === id;
export function openPanel(id) {
  id = ALIAS[id] ?? id;
  if (id === "clip") { ui.join = ""; return; } // what is in hand, at the right
  if (id in PANELS) setDock({ at: id, open: true, hidden: dock.hidden.filter(x => x !== id) });
}
export function movePanel(id, before) { // along the rail, in front of another
  if (id === before) return;
  const order = dock.order.filter(x => x !== id); order.splice(order.indexOf(before), 0, id);
  setDock({ order });
}

/* ---- the prompts kept for Claude ---- */
export async function prompts(body) { try { app.Prompts = await api("api/prompts", body); return true; } catch (e) { fail(e); return false; } }
export const keepPrompt = text => prompts({ save: { id: "", title: text.trim().split(/\s+/).slice(0, 6).join(" ").slice(0, 60), text: text.trim() } }).then(ok => ok && toast("Kept in Prompts."));
prompts();

/* ---- what the stream shows on YouTube ---- */
export async function loadPublish() { try { app.Pub = await api("api/publish"); } catch (e) { fail(e); } }
export async function publish(path, body) { try { app.Pub = await api("api/publish/" + path, body); return true; } catch (e) { fail(e); return false; } }
export const readClock = text => String(text).trim().split(":").reduce((s, x) => s * 60 + parseFloat(x), 0); // 1:22:05.2, or 82:05

/* ---- the picture: the recording itself, or a copy of it the page can jump about in ---- */
// The small copy to drag the playhead through: asked for once the picture is there. Asking starts its making.
async function wantScrub(name = app.P?.name) {
  if (ui.scrub || name !== app.P?.name) return;
  const got = await fetch("media/scrub", { headers: { Range: "bytes=0-0" } }).catch(() => null);
  if (got?.ok) ui.scrub = true;
  else if (got?.status === 409) setTimeout(() => wantScrub(name), 15000);
}
export async function wantPicture() {
  if (ui.pic || !app.P?.ready) return;
  const got = await fetch("media/video", { headers: { Range: "bytes=0-0" } }).catch(() => null);
  if (!got) return;
  if (got.ok) { ui.pic = "ok"; wantScrub(); }
  else if (got.status !== 409) ui.pic = "none";
  else if (!app.job?.running) { ui.pic = "making"; start("api/picture"); }
}
export const short = it => (it.kind === "short" && !it.vertical ? { ...it, vertical: { x: 0.5 } } : it); // shorts are upright

/* ---- the videos cut from the recording ---- */
// Audio is the open video's: its stretches are what is left, and a cut there is a cut in it.
// The full video is the edit of the whole recording.
export const scoped = () => (ui.view === "videos" ? ui.video ?? "full" : "full");
export const scope = () => change("api/scope", { id: scoped() });
export async function loadVideos() { try { app.V = await api("api/videos"); } catch (e) { fail(e); } }
export async function keepVideo(item) { try { return (app.V = await api("api/videos", { item })); } catch (e) { fail(e); } }
export async function videoFrom(a, b, into) { // the selection: a video of its own, or one more stretch of the open one
  const range = { start: +a.toFixed(2), end: +b.toFixed(2), speed: 1 };
  if (!app.V) await loadVideos();
  const open = into && app.V?.items.find(x => x.item.id === ui.video)?.item;
  const title = kept(lineAt(a) || 1, lineAt(b)).map(c => c.t).join(" ").slice(0, 60).trim() || "Untitled";
  const got = await keepVideo(open ? { ...open, ranges: [...open.ranges, range] }
    : short({ id: "", kind: b - a <= (app.V?.short_max_s ?? 60) ? "short" : "clip", title, slug: "", ranges: [range], keys_overlay: true, captions: true }));
  if (!got) return;
  if (!open) ui.video = got.items[got.items.length - 1].item.id;
  setPick(null); show("videos");
}

export async function load() {
  const p = await api("api/project");
  [app.S, app.A] = await Promise.all([api("api/settings"), api("api/assistant")]);
  apply(p);
  if (p.ready && ui.view === "videos") loadVideos();
  if (p.ready) await loadSeq();
  if (p.ready) {
    const v = p.name + " " + (p.recorded ?? p.duration); // another project, or more audio in this one: the player loads it
    audio.span(app.P?.recorded ?? Infinity, app.P?.duration ?? 0);
    if (nr.sound !== v) { nr.sound = v; audio.src = "media/audio?v=" + encodeURIComponent(v); }
    const r = await fetch("api/peaks");
    if (r.ok) {
      const peaks = new Uint8Array(await r.arrayBuffer());
      // Against the recording's own loud parts (its 99th percentile), so speech fills the height.
      const sorted = Uint8Array.from(peaks).sort(), top = sorted[Math.floor(sorted.length * 0.99)] || 255;
      for (let i = 0; i < peaks.length; i++) peaks[i] = Math.min(255, (peaks[i] * 255) / top);
      nr.peaks = peaks; nr.rev++; ui.rev++;
    }
  }
}
