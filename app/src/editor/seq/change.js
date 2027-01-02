// Changes to the timeline: clips put on it, taken off, split, grouped, pasted.
import { api, app, audio, ax, change as recut, clock, doSeq, fail, load, loadVideos, openPanel, saveSeq, seekTo, start, toast, total, tryDo, ui, un, view } from "../core.svelte.js";
import { choose, clipById, copy, halves, shownAt, sourceAt,  media, newId, picked, scenesTrack, tlx, trackOf } from "./clips.svelte.js";
import { withLine } from "./keys.js";

export function change(id, fn, how = saveSeq) { const s = copy(), c = s.clips.find(x => x.id === id); if (!c) return; fn(c, s); return how(s); }
const hold = made => { if (made?.length) { tlx.clip = made.at(-1); tlx.sel = made; } return made; }; // what was made is in hand
const act = async what => hold(await doSeq(what));
// Delete clips; `ripple`: what follows each on its track closes the gap it leaves.
export function removeClip(ids = picked(), ripple = false) {
  ids = [].concat(ids ?? []); if (!ids.length) return;
  tlx.sel = tlx.sel.filter(id => !ids.includes(id)); if (ids.includes(tlx.clip)) tlx.clip = null;
  return doSeq({ do: "remove", ids, close: ripple });
}
// The point of a line that is in hand goes, when there is one.
export function unpoint() {
  const p = tlx.point, c = p && p.id === tlx.clip && clipById(p.id), line = c?.keys?.gain?.filter(x => x[0] !== p.at); tlx.point = null;
  if (!c || line?.length === c.keys?.gain?.length) return false;
  change(c.id, x => { x.keys = withLine(x.keys, "gain", line); if (!x.keys) delete x.keys; }); return true;
}
// A title over the frame, at `at` on an overlay track (one is made when there is none).
export const addTitle = async (at = audio.currentTime, track, text = "Title") => { const made = await act({ do: "add", what: { text }, at: ax(at), track }); if (made) showClip(made[0]); };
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
// `how`: "insert" (what follows makes room) or "overwrite" (what is there gives way).
// A file of the project, a piece of one, or one of the library. `part`: its picture or its sound alone.
export const asFile = ({ part, ...f }) => ({
  ...(f.asset != null ? { asset: f.asset } : { file: f.file }), label: f.words || f.name, kind: part === "sound" ? "audio" : f.kind, len: f.len ?? undefined, w: f.w ?? undefined, h: f.h ?? undefined,
  sound: part !== "picture" && !!f.sound, from: f.from ?? undefined, to: f.to ?? undefined,
});
export const lasts = f => (f.to ?? f.len ?? 5) - (f.from ?? 0);
export const addImport = async (f, at = ax(audio.currentTime), track, how = "add") => { const made = await act({ do: how, what: asFile(f), at, track, ...(how === "insert" ? { voice: tlx.waits } : {}) }); if (made) tlx.clip = made[0]; };
// The voice waits `len` seconds at a second of the video; null: no more.
export const setWait = (at, len) => doSeq({ do: "wait", at, len });
/* ---- a picture and its sound ---- */
// Let go of, or joined again: what is picked, or the clip in hand with its other half.
export function toggleLink() {
  const c = clipById(tlx.clip), ids = picked(); if (!c) return;
  if (halves(c).length) return doSeq({ do: "link", ids: [c.id], on: false }).then(() => { tlx.sel = [c.id]; });
  return doSeq({ do: "link", ids, on: true });
}
export const lead = (id, seconds) => doSeq({ do: "lead", id, sound: seconds }); // its sound so much before its picture
export const inStep = (id, slip) => doSeq({ do: "step", id, slip });
export const aimed = t => !t.lock && (t.aim ?? t.id !== "a3"); // as `Track::aimed` in ac-render
export function aim(id, alone) { // the light of a track, or of `voice`; alone: only that one
  const s = copy(), on = id === "voice" ? s.voice_aim ?? true : aimed(s.tracks.find(t => t.id === id));
  if (alone) { s.voice_aim = id === "voice"; for (const t of s.tracks) t.aim = t.id === id; }
  else if (id === "voice") s.voice_aim = !on; else s.tracks.find(t => t.id === id).aim = !on;
  if (s.voice_aim) delete s.voice_aim;
  return saveSeq(s, "Changed the lights");
}
/* ---- how it plays ---- */
// What is seen now stands still for two seconds, and your voice waits for it if you asked that.
export const freeze = async id => { const made = await doSeq({ do: "freeze", id, at: ax(audio.currentTime) + 1 / (app.Q.seq.fps || 30), len: 2, voice: tlx.waits }); hold(made?.slice(0, 1)); };
export const rejoin = (ids = []) => doSeq({ do: "rejoin", ids }); // the cuts before these clips, or all where a file goes on
// What can be given from one clip to another: its name and its fields, as `SOME` in ac-render.
export const SOME = {
  place: ["Place and size", ["place", "rotate", "tilt", "flip_x", "flip_y", "fit"]], crop: ["What is cut off", ["crop"]], colours: ["Colours", ["grade", "opacity"]], speed: ["Speed", ["speed", "tape"]],
  sound: ["Sound", ["gain", "pan", "duck", "ducking", "pitch", "chain"]], fades: ["Fades", ["fade_in", "fade_out"]], movement: ["Movement", ["move", "keys", "anim_in", "anim_out"]], transitions: ["Transitions", ["into", "out"]],
};
export const rest = ({ kind, on, off, ...c }) => c; // a copied clip without what only the clipboard says
// Another file in a clip's place, with all else as it is.
export const replaceFile = (id, f, how = {}) => doSeq({ do: "replace", id, ...(f.asset != null ? { asset: f.asset } : { file: f.file }), label: f.words || f.name, sound: !!f.sound, ...how });
/* ---- markers ---- */
export const PAINT = { yellow: "var(--marigold)", blue: "var(--sky)", green: "var(--moss)", pink: "var(--rose)" }; // their colours, by the names the file has
export const markers = () => app.Q?.seq.markers ?? [];
// Where one stands, in seconds of the video; null: on a part of its clip that does not show.
export function markerAt(m) {
  if (!m.clip) return ax(m.at);
  const c = clipById(m.clip), at = c && ax(c.start) + shownAt(c, m.at);
  return c && at > ax(c.start) - 0.01 && at < ax(c.end) + 0.01 ? at : null;
}
export const byTime = () => markers().map(m => ({ m, at: markerAt(m) })).filter(x => x.at != null).sort((a, b) => a.at - b.at);
export const setMarker = (id, change) => doSeq({ do: "marker", id, ...change });
export const dropMarker = id => doSeq({ do: "unmark", ids: [id] });
export function toMarker(way) { // the next one (1) or the last one (-1)
  const now = ax(audio.currentTime), all = byTime(), x = way > 0 ? all.find(x => x.at > now + 0.02) : all.findLast(x => x.at < now - 0.05);
  if (x) seekTo(recAt(x.at)); return !!x;
}
// The clips that come on at the playhead or later: of a track (the one in hand), or with true of all that are not locked.
export function pickAhead(on) {
  const all = on === true, t = (!all && on) || (trackOf(clipById(tlx.clip))?.id ?? scenesTrack()), now = ax(audio.currentTime), open = new Set(app.Q.seq.tracks.filter(x => !x.lock && (all || x.id === t)).map(x => x.id));
  const first = app.Q.seq.clips.filter(c => open.has(c.track) && ax(c.start) > now - 0.02);
  const groups = new Set(first.map(c => c.group).filter(Boolean)), locked = new Set(app.Q.seq.tracks.filter(x => x.lock).map(x => x.id)); // a group is picked whole
  const ids = app.Q.seq.clips.filter(c => first.includes(c) || (groups.has(c.group) && !locked.has(c.track))).map(c => c.id);
  if (!ids.length) return toast("No clip comes on after the playhead here.");
  tlx.sel = ids; tlx.clip = ids.at(-1); ui.join = "";
}
export const hearClip = id => { toast("Listening to it. Its words join the transcript."); start("api/clip/hear", { id }); };
export const canHear = c => ["audio", "video"].includes(media(c)?.kind);
export const group = on => doSeq({ do: "group", ids: picked(), on }); // the clips in hand, picked and moved as one from here on
// Cut to a part of its source: left, right, top and bottom are what is cut away, 0 to 1.
// A boxed one keeps what stays where it was.
export const setCrop = (id, sides, how = saveSeq) => (how === saveSeq ? doSeq : tryDo)({ do: "crop", id, ...sides });
// Cut in two at the playhead: what follows plays on from where it was.
// A caption the playhead is not in is split in the middle.
export const split = (id = tlx.clip) => {
  const c = id && clipById(id); if (!c) return;
  const now = ax(audio.currentTime), a = ax(c.start), b = ax(c.end), away = trackOf(c)?.kind === "words" && (now < a + 0.05 || now > b - 0.05);
  return act({ do: "split", ids: [id], at: away ? (a + b) / 2 : now });
};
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
