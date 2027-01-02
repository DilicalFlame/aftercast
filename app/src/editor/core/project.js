// The project as the server sent it, what the page works out from it, and the timeline kept.
import { audio } from "../player.js";
import { differ } from "../seq/differ.js";
import { poll } from "./jobs.js";
import { keptPick } from "./lines.js";
import { api, app, esc, fail, nr, skipped, tl, toast, ui, unfolded } from "./state.svelte.js";
import { lineAt, overlap, segAt, tellPlayer, view } from "./time.js";
import { seekTo } from "./playback.js";
import { loadVideos, scoped } from "./videos.js";

/* ---- which video the page is about: its address says it, "api/..." and "media/..." are that one's ---- */
let about = "full";
function turn(id) {
  const base = document.querySelector("base");
  base.href = base.href.replace(/t\/[^/]*\/$/, "") + (id === "full" ? "" : `t/${id}/`); about = id;
}
if (typeof document !== "undefined" && ui.film !== "full") turn(ui.film);
// After what is being kept: that is still about the last one.
export function scope() {
  return (saving = saving.then(async () => {
    const id = scoped(); if (id === about) return;
    turn(id); saves++; trying = null; tl.set = false;
    await asked("api/project"); await loadSeq();
    const first = app.P?.plan?.[0]; if (ui.view === "edit" && first && segAt(audio.currentTime) < 0) seekTo(first.start);
  }).catch(fail));
}
// The project as it is after that. What was asked of another video says nothing of this one.
async function asked(path, body) { const was = about, p = await api(path, body); if (was === about) apply(p); return p; }
export async function change(path, body) { try { await asked(path, body); } catch (e) { fail(e); } }
// One step back through the edit, or forward again.
export async function stepBack(redo) { try { await asked("api/history", { redo }); await loadSeq(); if (ui.film !== "full") loadVideos(); toast(redo ? "Redone" : "Undone", false, 1200); } catch (e) { toast(esc(e.message || e)); } }
/* ---- the timeline: clips on tracks over the edit, in recording seconds (ai/timeline.json) ---- */
export async function loadSeq() { try { app.Q = await api("api/seq"); kept = app.Q.seq; syncVoice(); } catch (e) { return fail(e); } if (opened !== ui.folder) { opened = ui.folder; if (!ui.pick) keptPick(app.Q.seq.marks); } }
let opened = ""; // the project whose in and out were taken from its timeline
// What plays after the recording ends is in the transcript: its lines move and go with their
// clips, and what is new on the voiceover track is listened to.
let voiced = "";
async function syncVoice() {
  if (nr.sound && mended !== mends()) { mended = mends(); tend(nr.sound); }
  if (!app.P?.ready || !app.Q) return;
  const sig = app.P.name + JSON.stringify(app.Q.seq.clips.filter(c => c.track === "a1" || c.start >= app.P.duration - 0.05).map(c => [c.id, c.track, c.start, c.end, c.from]));
  if (sig === voiced) return;
  try {
    const got = await api("api/voice/sync", {});
    if (got.busy) return;
    voiced = sig;
    if (got.hearing) { toast("Listening to the voiceover. Its words join the transcript."); poll(); }
    else if (got.moved) await asked("api/project");
  } catch (e) { fail(e); }
}
let saving = Promise.resolve();
let kept = null; // the timeline as the file has it: what is tried under a dragger is not in it
let saves = 0; // the saves asked for: only the last one's answer replaces what the page has
function took(got, me) { if (me !== saves) return; const grown = got.seq.tail !== kept?.tail; app.Q = got; kept = got.seq; syncVoice(); return grown && load().then(loadVideos); }
// At once in the page, then on the server, where each save is one step of undo. A change to
// one clip, one track or the whole goes as that, so that the step says what it was.
export function saveSeq(seq, name) {
  const one = kept && differ(kept, seq);
  app.Q = { ...app.Q, seq };
  if (one === "same") return saving;
  const me = ++saves, of = about; kept = seq;
  saving = saving.then(() => mine(of)).then(() => (one ? api("api/seq/do", { change: one }) : api("api/seq", { seq, name }))).then(got => { if (me === saves) { app.Q = got; kept = got.seq; syncVoice(); } if (first()) return asked("api/project"); }).catch(fail);
  return saving;
}
// What a change before it left to be drawn: kept, and no step of its own.
export function saveDrawn(seq) {
  app.Q = { ...app.Q, seq }; const me = ++saves, of = about; kept = seq;
  return (saving = saving.then(() => mine(of)).then(() => api("api/seq", { seq, drawn: true })).then(got => { if (me === saves) { app.Q = got; kept = got.seq; } }).catch(fail));
}
const mine = of => { if (of !== about) throw new Error("Another video was opened meanwhile: that change was not kept."); };
// Changes that are to the voice and the marks too, which the project has.
// A video's first change gives it a timeline of its own, which the project tells.
const first = () => !!app.P?.scope && !app.P.scope.own;
const VOICE = new Set(["freeze", "insert", "lift", "extract", "wait", "marker", "unmark"]);
// One change, made by the core (`Do` in ac-render): the clips it made, or null when it refused.
export function doSeq(change) {
  const me = ++saves, of = about; trying = null;
  const done = saving.then(() => mine(of)).then(() => api("api/seq/do", { change, original: ui.original })).then(async got => { await took(got, me); if (me === saves && (VOICE.has(change.do) || first())) await asked("api/project"); return got.made; });
  saving = done.catch(() => {});
  return done.catch(e => { if (me === saves && kept) app.Q = { ...app.Q, seq: kept }; fail(e); return null; });
}
// In and out, kept beside everything else: no step of undo, and nothing to say when it cannot be.
export function keepMarks(change) {
  if (app.P?.scope && !app.P.scope.own) return;
  saving = saving.then(() => api("api/seq/do", { change, original: ui.original })).then(got => { if (kept) kept = { ...kept, marks: got.seq.marks }; if (app.Q) app.Q = { ...app.Q, seq: { ...app.Q.seq, marks: got.seq.marks } }; }, () => {});
}
// The same, only looked at while something is dragged: one question at a time, the newest next.
let trying = null, asking = false;
export async function tryDo(change) {
  trying = change; if (asking) return;
  asking = true;
  while (trying) {
    const c = trying, P = app.P; trying = null;
    const plan = ui.original ? [{ start: 0, end: P.recorded, speed: 1 }] : P.plan.filter(s => s.start < P.recorded);
    const media = Object.fromEntries(Object.entries(app.Q.media).map(([id, m]) => [id, { kind: m.kind, len: m.len }]));
    const me = saves, got = await api("api/seq/do", { change: c, try: { seq: kept, plan, recorded: P.recorded, media } }).catch(() => null);
    if (got && me === saves) app.Q = { ...app.Q, seq: got.seq, preview: { ...app.Q.preview, stale: true } };
  }
  asking = false;
}
export function dropTry() { trying = null; saves++; if (kept) app.Q = { ...app.Q, seq: kept }; } // back to what is kept
/* ---- the project as the server sent it, and what the page works out from it ---- */
function gapInfo(g) { // one pause: how long it is, and how long it plays
  const P = app.P, quiet = g[1] - g[0] - overlap(g[0], g[1], P.removed);
  const left = P.plan.reduce((s, r) => s + Math.max(0, Math.min(g[1], r.end) - Math.max(g[0], r.start)) / r.speed, 0);
  return { g, quiet, left, alt: Math.abs(left - quiet) >= 0.05, own: P.pauses.own.some(o => o.at >= g[0] && o.at < g[1]) };
}
export function apply(p) {
  nr.rev++;
  if (p.ready && about !== "full" && !p.scope) { turn("full"); ui.film = "full"; } // the one that was open is there no more
  app.P = p; // what follows is added before anything draws from it
  if (ui.folder !== p.folder) { // another project: nothing of the last one carries over
    app.V = null; app.Pub = null; app.Q = null;
    Object.assign(ui, { folder: p.folder, video: null, pic: "", scrub: false, sel: 0, pick: null, half: null, review: 0, spell: -1, fresh: false, draft: "", pasted: [], steps: -1, next: null, after: false });
    unfolded.clear(); skipped.clear();
    for (const k of JSON.parse(localStorage.getItem("skipped:" + p.folder) || "[]")) skipped.add(k);
    tl.set = false; nr.peaks = null; nr.sound = ""; audio.pause();
  }
  if (!p.ready) { if (ui.view !== "library" && ui.view !== "motion") ui.view = "prepare"; return; }
  p.cum = []; let at = 0;
  for (const s of p.plan) { p.cum.push(at); at += (s.end - s.start) / s.speed; }
  tellPlayer(); if (nr.sound) hear(nr.sound);
  p.pz = p.gaps.map(gapInfo);
  p.gapOf = new Map(p.pz.map(x => [x.g[0].toFixed(2), x]));
  p.tags = new Map();
  const tag = (n, k) => p.tags.set(n, [...(p.tags.get(n) || []), k]);
  const found = [];
  for (const r of p.found.retakes) { tag(r.first, r.kind); found.push({ kind: r.kind, first: r.first, last: r.last, keep: r.keep }); }
  for (const [k, list] of [["cue", p.found.cues], ["mumble", p.found.mumbles], ["slow", p.found.slow]])
    for (const n of list) { tag(n, k); found.push({ kind: k, first: n, last: n }); }
  for (const f of p.found.fillers) found.push({ kind: "filler", first: f.line, last: f.line, word: f.word, range: f.range, sure: f.sure, when: f.range[0] });
  for (const it of found) { it.at = it.when ?? p.chunks[it.first - 1].s; it.key = it.kind + ":" + it.at.toFixed(2); }
  p.items = [
    ...p.marks.map(m => ({ kind: "mark", id: m.id, at: m.at, note: m.words ?? "", first: lineAt(m.at) || 1 })),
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
  if (v !== "prepare") return;
  api("api/settings").then(got => (app.S = got), fail); // what the edit changed since shows
}
// A better sound of the recording is there, in place of the one that plays: taken when nothing
// does, and not in place of the takes side by side while they are made again. `nr.playing`: the
// takes in what plays now.
function hear(v) {
  const s = app.P?.sound; if (nr.sound !== v || !s || nr.plays === s.v || (nr.playing && !s.whole)) return; if (!audio.paused && nr.plays) return setTimeout(hear, 500, v);
  const t = audio.currentTime; audio.src = "media/audio?v=" + encodeURIComponent(v + s.v); if (nr.plays) audio.currentTime = t; nr.plays = s.v; nr.playing = s.takes;
}
let mended = ""; // what is put right in the file itself
const mends = () => JSON.stringify((app.Q?.seq.voice_chain ?? []).filter(s => ["clicks", "crackle"].includes(s.name)));
// Has made what the page is to play of the voice, when what is there is not all of it.
async function tend(v) {
  const got = await api("api/sound", {}).catch(() => null); if (nr.sound !== v || !got) return;
  if (got.busy) return setTimeout(tend, 1000, v);
  app.P.sound = got; hear(v);
}
export async function load() {
  const was = about, p = await api("api/project");
  [app.S, app.A] = await Promise.all([api("api/settings"), api("api/assistant")]);
  if (was !== about) return load();
  apply(p);
  if (p.ready && ui.view === "videos") loadVideos();
  if (p.ready) await loadSeq();
  if (p.ready) {
    const v = p.name + " " + (p.recorded ?? p.duration); // another project, or more audio in this one: the player loads it
    if (nr.sound !== v) { nr.sound = v; nr.plays = ""; nr.playing = null; }
    mended = mends(); hear(v); if (!app.P.sound.whole) tend(v);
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
