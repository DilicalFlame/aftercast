// Changes to the timeline: clips put on it, taken off, split, grouped, pasted.
import { api, app, audio, ax, clock, fail, load, loadVideos, openPanel, saveSeq, start, toEdit, toast, total, ui, un, view } from "../core.svelte.js";
import { choose, clipById, copy, media, newId, picked, scenesTrack, tlx, trackOf } from "./clips.svelte.js";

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
export const board = () => { try { return JSON.parse(localStorage.getItem("clipboard")); } catch { return null; } };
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
export async function reverseClip(id) { // a video or sound clip plays backwards, or forwards again
  if (clipById(id)?.unreversed == null) toast("Turning it backwards…");
  try { await api("api/clip/reverse", { id }); await load(); } catch (e) { fail(e); }
}
export const showClip = id => { if (!picked().includes(id)) choose(id); openPanel("clip"); };
export { clock };
