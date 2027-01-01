// The project's files as the page has them (`/api/media`), and what is done with one: looked
// at with its own in and out, put in, named in pieces, said something about.
import { api, app, audio, ax, doSeq, fail, seekTo, setPick, toast, ui } from "./core.svelte.js";
import { aimed, asFile, choose, clipById, rate, recAt, scenesTrack, tlx } from "./seq.svelte.js";

export const shelf = $state({ files: [], folders: [], ready: false });
const take = got => { Object.assign(shelf, got, { ready: true }); return got; };
export const loadFiles = () => api("api/media").then(take, fail);
export const lostOnes = () => shelf.files.filter(f => f.lost);
export const say = (keys, set) => api("api/media/set", { keys: [keys].flat(), set }).then(take, fail);
export const setFolders = (folders, renamed) => api("api/media/folders", { folders, renamed }).then(take, fail);
// How a file is read changes what every clip of it plays.
export const readAs = async (key, read) => { await say(key, { read: Object.keys(read).length ? read : null }); app.Q = await api("api/seq").catch(() => app.Q); };
export const urlOf = f => `media/file?key=${encodeURIComponent(f.key)}`;
export const faceOf = (f, at) => `media/face?key=${encodeURIComponent(f.key)}${at == null ? "" : "&at=" + at.toFixed(2)}`;
export const keyOf = c => (c.asset != null ? "a" + c.asset : c.file);
export const clipsOf = f => (app.Q?.seq.clips ?? []).filter(c => keyOf(c) === f.key).sort((a, b) => a.start - b.start);
export function goTo(f) { // where it is used: the next place after the playhead, round and round
  const all = clipsOf(f), c = all.find(c => c.start > audio.currentTime + 0.02) ?? all[0]; if (!c) return;
  choose(c.id); seekTo(c.start);
}
/* ---- the viewer ---- */
const marks = new Map(); // in and out of each file looked at, while the page is open
export function look(f, at) {
  const kept = marks.get(f.key) ?? { from: null, to: null };
  ui.viewer = { f, ...(f.from != null ? { from: f.from, to: f.to } : kept), at: at ?? f.from ?? kept.from ?? 0, front: true }; audio.pause();
}
export function setMarks(from, to) { const v = ui.viewer; if (from != null && to != null && to <= from) from = null; Object.assign(v, { from, to }); marks.set(v.f.key, { from, to }); }
export async function lookAt(c) { // the file of a clip, with the clip's part of it marked
  if (!shelf.ready) await loadFiles();
  const f = shelf.files.find(f => f.key === keyOf(c)); if (!f) return;
  look({ ...f, from: c.from || 0, to: (c.from || 0) + (ax(c.end) - ax(c.start)) * rate(c) });
}
export const lookAtAsset = id => api("api/media/one?key=a" + id).then(f => look(f), fail); // one of the library
const MARKED = (x, y) => x != null && y != null;
// What is in the viewer, put in by its marks and those of the timeline (`fit` in ac-render), or
// at the playhead. With all four marks `speed` has to be said: none asks.
export async function put(push, { part, speed } = {}) {
  const v = ui.viewer; if (!v) return;
  const pick = ui.pick ?? (ui.half ? [ui.half.end === 0 ? ui.half.at : null, ui.half.end === 1 ? ui.half.at : null] : null);
  let [from, to] = pick ? pick.map(t => (t == null ? null : ax(t))) : [ax(audio.currentTime), null];
  if (MARKED(v.from, v.to) && MARKED(from, to) && Math.abs(v.to - v.from - (to - from)) > 0.02 && speed == null) return (ui.fitting = { push, part });
  const scene = scenesTrack(), t = app.Q.seq.tracks.find(t => t.id === scene), track = part !== "sound" && v.f.kind !== "audio" && t && aimed(t) ? scene : undefined;
  const made = await doSeq({ do: "fit", what: asFile({ ...v.f, from: v.from ?? undefined, to: v.to ?? undefined, part }), from, to, track, speed: !!speed, push, voice: push && tlx.waits });
  if (!made?.length) return;
  tlx.clip = made[0]; tlx.sel = made; setPick(null);
  seekTo(recAt(ax(clipById(made[0]).end))); toast("It is in the video."); loadFiles();
}
// A piece of a file with a name of its own: from in to out.
export function makePiece() {
  const v = ui.viewer, f = v?.f; if (!f) return;
  const from = v.from ?? 0, to = v.to ?? f.len; if (!(to - from > 0.02)) return toast("Mark where the piece begins and ends first.");
  const own = pieces(f.key), id = "p" + (Math.max(0, ...own.map(p => +p.id.slice(1) || 0)) + 1);
  return say(f.key, { pieces: [...own, { id, words: `${f.name.replace(/\.\w+$/, "")} ${own.length + 1}`, from, to }] }).then(() => toast("It stands under its file."));
}
export const pieces = key => shelf.files.find(x => x.key === key)?.pieces ?? [];
export const setPieces = (key, list) => say(key, { pieces: list.length ? list : null });
