// The project as the server sent it, what the page works out from it, and the timeline kept.
import { audio } from "../player.js";
import { poll } from "./jobs.js";
import { api, app, esc, fail, nr, skipped, tl, toast, ui, unfolded } from "./state.svelte.js";
import { lineAt, overlap, view } from "./time.js";
import { loadVideos, scope } from "./videos.js";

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
