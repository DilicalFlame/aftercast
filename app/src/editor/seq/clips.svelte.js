// The timeline as it stands: its clips and tracks, where each lies, and which are in hand.
import { app, saveSeq, toEdit, ui } from "../core.svelte.js";

export const tlx = $state({
  clip: null, // the clip in hand, by id
  try: null, // { id, asset }: a replacement tried in a clip's place, not kept yet
  sel: [], // every clip picked (Ctrl or Shift click adds), the one in hand among them
  carried: null, // a file dragged from Add, over the timeline or on its way: { file, kind, len, name, sound }
  held: null, // what is dragged on the timeline: see `said` in timeline/Drag.js
  mode: "live", // the picture: drawn live, or the rendered preview
  moves: "", // whether moves of the mixer are kept as points while it plays: see WAYS in audio/record.js
  point: null, // a point of a line that is in hand: { id, at }
  fit: null, // the song that was pulled to another length, or fitted to one: { id, to, nth }, see timeline/Fit.svelte
  raw: false, // the voice is heard as it was recorded, while that is held
  solo: [], // the strips of the mixer that alone are heard; never saved
  waits: localStorage.getItem("waits") === "on", // the voice waits for what is put in
  snap: localStorage.getItem("snap") !== "off", // what is dragged lines up with what is near
  tight: localStorage.getItem("snap") === "tight", // and what is moved leaves no gap
});
export const setWaits = on => { tlx.waits = on; localStorage.setItem("waits", on ? "on" : "off"); };
export const setMode = m => { tlx.mode = m; };
export const setSnap = (on, tight = false) => { tlx.snap = on; tlx.tight = on && tight; localStorage.setItem("snap", on ? (tight ? "tight" : "on") : "off"); };
export const magnet = () => setSnap(!tlx.tight, tlx.snap && !tlx.tight); // nothing moves, lines up, holds together, and round again
/* ---- levels, in decibels to the eye, as gains in the file ---- */
export const dB = g => (g > 0.001 ? Math.round(20 * Math.log10(g) * 10) / 10 : -60);
export const gainOf = d => (d <= -59.9 ? 0 : +Math.pow(10, d / 20).toFixed(4));
export function setVoice(d, how = saveSeq) { const s = copy(); s.voice = gainOf(d); if (s.voice === 1) delete s.voice; how(s); }
// A value on its way under a dragger: the page hears and shows it, nothing is kept yet. (The
// rendered preview is of the old value, so the monitor goes live.)
export function trySeq(seq) { app.Q = { ...app.Q, seq, preview: { ...app.Q.preview, stale: true } }; }
export const live = set => ({ ontry: v => set(v, trySeq), onchange: v => set(v, saveSeq) }); // for a Num
/* ---- the timeline as it stands ---- */
export const seq = () => app.Q?.seq;
export const clipsOn = id => (app.Q?.seq.clips ?? []).filter(c => c.track === id);
// The clip that stands right beside one on its track, at its start or its end.
export const beside = (c, side) => { const [x, near] = side === "start" ? [toEdit(c.start), o => toEdit(o.end)] : [toEdit(c.end), o => toEdit(o.start)]; return clipsOn(c.track).find(o => o.id !== c.id && Math.abs(near(o) - x) < 0.05); };
/* ---- time inside a clip: as `source_at` and `shown_at` in ac-render ---- */
export const runs = c => ["video", "audio"].includes(media(c)?.kind);
export const rate = c => Math.min(10, Math.max(0.1, c.speed ?? 1));
export const sourceAt = (c, t) => (c.from || 0) + t * rate(c); // the second of its source that plays `t` seconds after it comes on
// The second of the file itself, and how fast it runs: one read at other pictures a second (Read it as) has another clock.
const pace = c => media(c)?.read?.pace ?? 1;
export const fileAt = (c, second) => (media(c)?.from || 0) + second * pace(c);
export const fileRate = c => rate(c) * pace(c);
export const shownAt = (c, second) => (second - (c.from || 0)) / rate(c);
// The cuts one file goes on through, by the clip after each (`through` in ac-render).
const look = ({ id, label, start, end, from, into, out, group, link, scene, anim_in, anim_out, cross, fade_in, fade_out, keys, ...c }) => JSON.stringify(Object.entries(c).sort(([a], [b]) => (a < b ? -1 : 1)));
export function through() {
  const near = (a, b) => Math.abs(a - b) < 0.004, out = new Set();
  for (const t of app.Q?.seq.tracks ?? []) {
    const l = clipsOn(t.id).map(c => ({ c, a: toEdit(c.start), b: toEdit(c.end) })).sort((p, r) => p.a - r.a);
    l.forEach(({ c: r, a }, i) => {
      if (r.into || !runs(r)) return;
      const p = l.slice(0, i).findLast(p => near(p.b, a) && near(sourceAt(p.c, p.b - p.a), r.from || 0)); if (!p) return;
      const k = p.c.keys ?? {}, n = r.keys ?? {}, on = (v, w) => v.length === w?.length && v.every((x, j) => near(x[0] - (p.b - p.a), w[j][0]) && x[1] === w[j][1] && x[2] === w[j][2]);
      if (look(p.c) === look(r) && Object.keys(k).join() === Object.keys(n).join() && Object.keys(k).every(v => on(k[v], n[v]))) out.add(r.id);
    });
  }
  return out;
}
/* ---- a picture and its sound ---- */
// The other half of a piece of footage: one with the same link, or from before there were
// links, one of its group and file beside it (`halves` in ac-render).
export function halves(c) {
  const near = (a, b) => Math.abs(a - b) < 0.05;
  return (app.Q?.seq.clips ?? []).filter(o => o.id !== c.id && (c.link || o.link ? c.link === o.link : !!c.group && o.group === c.group && o.track !== c.track && o.asset === c.asset && o.file === c.file && near(toEdit(o.start), toEdit(c.start)) && near(toEdit(o.end), toEdit(c.end)) && near(o.from || 0, c.from || 0)));
}
const kindOf = c => trackOf(c)?.kind;
export const soundOf = c => (kindOf(c) === "audio" ? c : halves(c).find(o => kindOf(o) === "audio"));
// How many seconds its sound is late (below 0: early), when it is a frame or more.
export function adrift(c) {
  const all = [c, ...halves(c)], s = all.find(o => kindOf(o) === "audio"), v = all.find(o => kindOf(o) === "video" && s && o.asset === s.asset && o.file === s.file);
  if (!s || !v) return 0;
  const at = o => toEdit(o.start) - ((o.from || 0) - (s.from || 0)) / rate(s), by = at(s) - at(v);
  return Math.abs(by) * (app.Q.seq.fps || 30) > 0.6 ? by : 0;
}
// Where the sounds of a track cross: the later one, from `a` to `b` of the video.
export function crossings(track) {
  const l = lanes(track).sort((p, r) => p.a - r.a), out = [];
  for (const x of l) for (const y of l) if (x.a < y.a && x.b > y.a + 0.005 && x.b < y.b) out.push({ c: y.c, a: y.a, b: x.b });
  return out;
}
export const clipById = id => app.Q?.seq.clips.find(c => c.id === id);
export const trackOf = c => app.Q?.seq.tracks.find(t => t.id === c.track);
export const media = c => app.Q?.media[c.id];
// What a clip plays. The address says which, so a replaced clip (or one put back) is loaded anew.
// A library file by its own address: a clip swapped a moment ago is not saved yet, and the
// server would still give the old picture.
export const clipUrl = c => c.asset != null ? `asset/file/${c.asset}` : `media/clip/${encodeURIComponent(c.id)}?v=${encodeURIComponent(c.file ?? "")}`;
export const heardUrl = c => media(c)?.read?.sound == null ? clipUrl(c) : `media/heard?key=${encodeURIComponent(c.asset != null ? "a" + c.asset : c.file)}&n=${media(c).read.sound}`; // another of its sound tracks
export const scenesTrack = () => [...(app.Q?.seq.tracks ?? [])].reverse().find(t => t.kind === "video" && !t.off)?.id;
export const copy = () => JSON.parse(JSON.stringify(app.Q.seq));
export const newId = p => p + Date.now().toString(36) + Math.floor(Math.random() * 36).toString(36);
// A track's clips at the edit's seconds, each with its lane: one that overlaps others goes
// in the first lane free of them, in the order they are listed, and a higher lane lies in
// front. As the render has it (`lanes` in seq.rs).
export function lanes(track, sec = toEdit) {
  const taken = [];
  return clipsOn(track).map(c => {
    const a = sec(c.start), b = sec(c.end);
    let lane = taken.findIndex(l => l.every(([x, y]) => b <= x + 0.01 || a >= y - 0.01));
    if (lane < 0) lane = taken.push([]) - 1;
    taken[lane].push([a, b]);
    return { c, a, b, lane };
  });
}
// The lowest lane in order: on the scenes track, the scenes one after another.
export const laid = (track, sec = toEdit) => lanes(track, sec).filter(x => !x.lane && x.b - x.a > 0.02).sort((p, r) => p.a - r.a);
/* ---- changing it ---- */
// The clips picked: those added with Ctrl or Shift, else the one in hand.
// (A selection holds while the clip in hand is in it: a clip made or split is in hand alone.)
export const picked = () => (tlx.sel.includes(tlx.clip) ? tlx.sel : tlx.clip ? [tlx.clip] : []).filter(id => clipById(id));
export function choose(id, more) {
  ui.join = ""; if (!id) ui.moving = false;
  const own = id && clipById(id), g = own?.group, all = g ? app.Q.seq.clips.filter(c => c.group === g).map(c => c.id) : id ? [id] : [];
  if (own) for (const o of halves(own)) if (!all.includes(o.id)) all.push(o.id);
  if (!more) { tlx.clip = id; tlx.sel = all; return; }
  const have = picked();
  tlx.sel = have.includes(id) ? have.filter(x => !all.includes(x)) : [...have, ...all.filter(x => !have.includes(x))];
  tlx.clip = tlx.sel.at(-1) ?? null;
}
export const nameOf = c => (c.text ? c.text.split("\n")[0] : c.label || (media(c)?.name ?? c.id).split("/").pop());
