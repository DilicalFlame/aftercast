// Changes to the timeline: clips put on it, taken off, split, grouped, pasted.
import { api, app, audio, ax, change as recut, clock, doSeq, fail, load, loadVideos, openPanel, saveSeq, start, toast, total, tryDo, ui, un, view } from "../core.svelte.js";
import { choose, clipById, copy, media, newId, picked, scenesTrack, tlx, trackOf } from "./clips.svelte.js";

export function change(id, fn, how = saveSeq) { const s = copy(), c = s.clips.find(x => x.id === id); if (!c) return; fn(c, s); return how(s); }
const hold = made => { if (made?.length) { tlx.clip = made.at(-1); tlx.sel = made; } return made; }; // what was made is in hand
const act = async what => hold(await doSeq(what));
// Delete clips; `ripple`: what follows each on its track closes the gap it leaves.
export function removeClip(ids = picked(), ripple = false) {
  ids = [].concat(ids ?? []); if (!ids.length) return;
  tlx.sel = tlx.sel.filter(id => !ids.includes(id)); if (ids.includes(tlx.clip)) tlx.clip = null;
  return doSeq({ do: "remove", ids, close: ripple });
}
// A title over the frame, at `at` on an overlay track (one is made when there is none).
export const addTitle = async (at = audio.currentTime, track) => { const made = await act({ do: "add", what: { text: "Title" }, at: ax(at), track }); if (made) showClip(made[0]); };
// What is before the playhead goes, or what is after it: of the clips in hand, or with none
// of the line that is said there.
export const trimHere = start => (picked().length ? act({ do: "to-playhead", ids: picked(), side: start ? "start" : "end", at: ax(audio.currentTime) }) : recut("api/cut/to", { at: audio.currentTime, start, words: tlx.snap }));
export const closeGaps = (track, at) => doSeq({ do: "close-gaps", track, ...(at == null ? {} : { from: at, to: at }) }); // the one at a second of the video, or all
// What a clip shows moves by frames inside it.
export const slip = n => { const c = clipById(tlx.clip); if (c) doSeq({ do: "edge", id: c.id, side: "start", how: "slip", to: Math.max(0, (c.from || 0) + n / (app.Q.seq.fps || 30)) }); };
export const duplicate = (id = tlx.clip) => id && act({ do: "duplicate", ids: picked().length > 1 && picked().includes(id) ? picked() : [id] });
// A second of the video as one of the recording, past its end too.
export const recAt = t => (t <= total() ? un(t) : app.P.duration + t - total());
// Copies of `list`, the first coming on at `at` (seconds of the video), grouped as they were.
export const paste = (list, at) => list.length && act({ do: "paste", clips: list, at });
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
export const addImport = async (f, at = ax(audio.currentTime), track) => { const made = await act({ do: "add", what: { file: f.file, label: f.name, kind: f.kind, len: f.len ?? undefined, sound: !!f.sound }, at, track }); if (made) tlx.clip = made[0]; };
export const hearClip = id => { toast("Listening to it. Its words join the transcript."); start("api/clip/hear", { id }); };
export const canHear = c => ["audio", "video"].includes(media(c)?.kind);
export const group = on => doSeq({ do: "group", ids: picked(), on }); // the clips in hand, picked and moved as one from here on
// Cut to a part of its source: left, right, top and bottom are what is cut away, 0 to 1.
// A boxed one keeps what stays where it was.
export const setCrop = (id, sides, how = saveSeq) => (how === saveSeq ? doSeq : tryDo)({ do: "crop", id, ...sides });
// Cut in two at the playhead: what follows plays on from where it was.
export const split = (id = tlx.clip) => id && act({ do: "split", ids: [id], at: ax(audio.currentTime) });
// A new clip from an asset, at `at` (seconds of the recording) on a track.
const asNew = a => ({ asset: a.id, label: a.caption || a.title || "", kind: a.kind, len: a.len ?? undefined, w: a.w ?? undefined, h: a.h ?? undefined });
export const addClip = (track, at, a) => act({ do: "add", what: asNew(a), at: ax(at), track });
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
export const saveScene = what => doSeq({ do: "add", what: { ...what, whole: true }, at: 0 }); // one picture from beginning to end
export const replaceAsset = (id, a) => doSeq({ do: "replace", id, asset: a.id, label: a.caption || a.title || "" });
export function setTrack(id, change, how = saveSeq) { const s = copy(), t = s.tracks.find(x => x.id === id); if (!t) return; Object.assign(t, change); how(s); }
// The video goes on this many seconds after the recording: the edit is longer by them.
export async function setTail(seconds) {
  const s = copy(), tail = Math.max(0, +seconds.toFixed(2));
  if (tail) s.tail = tail; else delete s.tail;
  await saveSeq(s); await load(); await loadVideos();
}
export const addTrack = kind => doSeq({ do: "add-track", kind });
export async function reverseClip(id) { // a video or sound clip plays backwards, or forwards again
  if (clipById(id)?.unreversed == null) toast("Turning it backwards…");
  try { await api("api/clip/reverse", { id }); await load(); } catch (e) { fail(e); }
}
export const showClip = id => { if (!picked().includes(id)) choose(id); openPanel("clip"); };
export { clock };
