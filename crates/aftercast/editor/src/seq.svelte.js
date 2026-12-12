// The timeline over the edit, as the page works it: which clip is in hand, the clips at a
// moment, moving, trimming, splitting and adding them, and the boxes and menus for that.
// Clips keep recording seconds (they stay with their words through cuts); the page draws
// and plays them at the edit's own seconds.
import { tick } from "svelte";
import { app, ui, api, fail, toast, start, audio, ax, un, toEdit, clock, esc, saveSeq, sendAsk, openPanel, canAsk, q } from "./core.svelte.js";
import { float, closePop, menu } from "./pop.js";

export const tlx = $state({
  clip: null, // the clip in hand, by id
  mode: localStorage.getItem("monitor") || "auto", // the monitor: auto, live, rendered
  height: +localStorage.getItem("tlh") || 300, // the timeline's height
});
export const setHeight = h => { tlx.height = Math.round(Math.max(170, Math.min(innerHeight - 260, h))); localStorage.setItem("tlh", tlx.height); };
export const setMode = m => { tlx.mode = m; localStorage.setItem("monitor", m); };

/* ---- transitions and moves, as the render makes them ---- */
const LEN = { whip: 0.3, push: 0.6, cover: 0.6, reveal: 0.6, wipe: 0.5, zoom: 0.5, flash: 0.4, dip: 0.6, iris: 0.6, blur: 0.5, slice: 0.5, dissolve: 0.6 };
export function trans(name) { // { kind, dir, d } or null for a cut
  if (!name) return null;
  const [k, l] = name.trim().split(/\s+/), [kind, dir] = k.split("-");
  if (!(kind in LEN)) return null;
  return { name: k, kind, dir: dir || "", d: Math.max(0.05, Math.min(3, parseFloat(l) || LEN[kind])) };
}
export const MOVES = ["none", "in", "out", "left", "right", "up", "down"];
export const ZOOM = 0.12;
// The view over a picture `p` (0 to 1) through its time on screen: CSS for the picture.
export function moved(m, p) {
  const Z = 1 + ZOOM, c = (0.5 - p) * (1 - 1 / Z) * 100;
  switch (m) {
    case "in": return `scale(${1 + ZOOM * p})`;
    case "out": return `scale(${1 + ZOOM * (1 - p)})`;
    case "left": return `scale(${Z}) translateX(${-c}%)`;
    case "right": return `scale(${Z}) translateX(${c}%)`;
    case "up": return `scale(${Z}) translateY(${-c}%)`;
    case "down": return `scale(${Z}) translateY(${c}%)`;
    default: return "";
  }
}

/* ---- the timeline as it stands ---- */
export const seq = () => app.Q?.seq;
export const clipsOn = id => (app.Q?.seq.clips ?? []).filter(c => c.track === id);
export const clipById = id => app.Q?.seq.clips.find(c => c.id === id);
export const trackOf = c => app.Q?.seq.tracks.find(t => t.id === c.track);
export const media = c => app.Q?.media[c.id];
export const scenesTrack = () => [...(app.Q?.seq.tracks ?? [])].reverse().find(t => t.kind === "video" && !t.off)?.id;
export const copy = () => JSON.parse(JSON.stringify(app.Q.seq));
const newId = p => p + Date.now().toString(36) + Math.floor(Math.random() * 36).toString(36);
// The clips of a track at the edit's seconds, the way the render lays them: one after another.
export function laid(track, sec = toEdit) {
  const list = clipsOn(track).map(c => ({ c, a: sec(c.start), b: sec(c.end) })).filter(x => x.b - x.a > 0.02).sort((p, r) => p.a - r.a);
  let at = 0; for (const x of list) { x.a = Math.max(x.a, at); at = Math.max(at, x.b); }
  return list.filter(x => x.b > x.a);
}

/* ---- changing it ---- */
// A clip put down over others on its track takes their place there, as an editor overwrites:
// what it covers goes, what it overlaps is trimmed, what lies around it is cut in two.
export function settle(s, id) {
  const c = s.clips.find(x => x.id === id); if (!c) return s;
  const a = toEdit(c.start), b = toEdit(c.end), out = [];
  const moves = x => ["video", "audio"].includes(media(x)?.kind);
  for (const x of s.clips) {
    const xa = toEdit(x.start), xb = toEdit(x.end);
    if (x === c || x.track !== c.track || xb <= a + 0.01 || xa >= b - 0.01) { out.push(x); continue; }
    if (xa >= a - 0.01 && xb <= b + 0.01) continue;
    if (xa < a && xb > b) {
      const y = { ...x, id: newId("c"), start: c.end, into: null, scene: null };
      if (moves(x)) y.from = +((x.from || 0) + (b - xa)).toFixed(3);
      x.end = c.start; x.out = null; out.push(x, y); continue;
    }
    if (xa < a) { x.end = c.start; out.push(x); continue; }
    if (moves(x)) x.from = +((x.from || 0) + (b - xa)).toFixed(3);
    x.start = c.end; out.push(x);
  }
  s.clips = out; return s;
}
export function change(id, fn) { const s = copy(), c = s.clips.find(x => x.id === id); if (!c) return; fn(c, s); return saveSeq(s); }
export function removeClip(id = tlx.clip) {
  if (!id) return; const s = copy(); s.clips = s.clips.filter(c => c.id !== id);
  if (tlx.clip === id) tlx.clip = null; saveSeq(s);
}
export function duplicate(id = tlx.clip) {
  const s = copy(), c = s.clips.find(x => x.id === id); if (!c) return;
  const len = toEdit(c.end) - toEdit(c.start), d = { ...c, id: newId("c"), start: un(ax(c.end)), end: un(ax(c.end) + len), into: null, scene: null };
  s.clips.push(d); tlx.clip = d.id; saveSeq(s);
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
export function replaceAsset(id, a) { change(id, c => { c.asset = a.id; delete c.file; c.from = 0; c.label = (a.caption || a.title || c.label || "").slice(0, 80); }); }
export function setTrack(id, change) { const s = copy(), t = s.tracks.find(x => x.id === id); if (!t) return; Object.assign(t, change); saveSeq(s); }
export function addTrack(kind) {
  const s = copy(), n = s.tracks.filter(t => t.kind === kind).length + (kind === "audio" ? 2 : 1), id = (kind === "audio" ? "a" : "v") + n;
  if (s.tracks.some(t => t.id === id)) return;
  const t = { id, kind, name: kind === "audio" ? "Sounds " + n : "Overlays " + n };
  if (kind === "video") s.tracks.unshift(t); else s.tracks.push(t);
  saveSeq(s);
}

/* ---- the storyboard ---- */
export function planBoard() {
  if (!canAsk()) return toast("Claude Code was not found on this computer.", true);
  const voice = !app.P.picture;
  sendAsk(voice
    ? "Plan the storyboard and soundboard for this recording and fill the timeline: a picture for every thought, moving transitions, a few sounds and a music bed."
    : "Add cutaways, memes, overlays and sounds where they make this video better to watch, and fill the timeline. The speaker stays on screen most of the time.", { board: true });
  openPanel("assistant");
}
export const fill = again => start("/api/board/fill", { again: !!again });
export const preview = () => start("/api/seq/render", { draft: true });
export const exportVideo = () => start("/api/seq/render", { draft: false });

/* ---- the asset picker: pictures by likeness, sounds by their words ---- */
let all = null; // the library, by id, once asked for
async function library() { if (!all) { const got = await api("/api/assets"); all = new Map(got.assets.map(a => [a.id, a])); } return all; }
export async function pick(e, sounds, done) {
  const el = float(`<input id="pickq" placeholder="${sounds ? "Sounds: whoosh, rain, piano" : "What is in the picture"}" autocomplete="off"><div class="found"></div>`, "picker", () => [e.clientX - 160, e.clientY - 330]);
  const box = el.querySelector(".found"), input = el.querySelector("input");
  input.focus();
  let n = 0;
  const show = list => {
    box.innerHTML = list.length ? list.map(a => sounds
      ? `<button data-id="${a.id}" class="snd" title="${esc(a.title || "")}"><b>${esc((a.title || a.caption || "a" + a.id).slice(0, 60))}</b><small>${esc(a.branch)} · ${a.len ? a.len.toFixed(1) + " s" : ""}</small></button>`
      : `<button data-id="${a.id}" title="${esc(a.caption || a.title || "")}"><img loading="lazy" src="/asset/thumb/${a.id}" alt=""><small>${a.kind}${a.len ? " " + a.len.toFixed(0) + "s" : ""}</small></button>`).join("")
      : `<small class="none">Nothing found.</small>`;
  };
  const find = async () => {
    const qy = input.value.trim(), me = ++n; if (!qy) return;
    box.innerHTML = `<small class="none">Looking…</small>`;
    try {
      const lib = await library(); let list;
      if (sounds) {
        const words = qy.toLowerCase().split(/\s+/);
        list = [...lib.values()].filter(a => a.kind === "audio").map(a => [a, words.filter(w => `${a.title} ${a.caption} ${a.tags} ${a.branch}`.toLowerCase().includes(w)).length]).filter(x => x[1]).sort((p, r) => r[1] - p[1]).slice(0, 40).map(x => x[0]);
      } else list = (await api("/api/assets/find?q=" + encodeURIComponent(qy))).ids.slice(0, 48).map(id => lib.get(id)).filter(Boolean);
      if (me === n) show(list);
    } catch (err) { fail(err); }
  };
  let timer; input.addEventListener("input", () => { clearTimeout(timer); timer = setTimeout(find, sounds ? 150 : 450); });
  input.addEventListener("keydown", ev => { if (ev.key === "Escape") closePop(); if (ev.key === "Enter") find(); });
  box.addEventListener("click", async ev => { const b = ev.target.closest("button[data-id]"); if (!b) return; const a = (await library()).get(+b.dataset.id); closePop(); done(a); });
}

/* ---- menus ---- */
export function clipMenu(e, c) {
  tlx.clip = c.id;
  const k = trackOf(c)?.kind, scene = trackOf(c)?.id === scenesTrack(), set = f => () => change(c.id, f);
  const tr = c.into ? trans(c.into)?.name ?? "cut" : "cut";
  return [
    ["Play from its start", () => { audio.currentTime = c.start; audio.play(); }],
    ["Replace…", () => pick(e, k === "audio", a => replaceAsset(c.id, a))], "-",
    scene && [`Transition in: ${tr}`, () => menu(e, app.Q.transitions.map(n => [n, set(x => { x.into = n === "cut" ? null : n; })]))],
    k === "video" && [`Move: ${c.move || "none"}`, () => menu(e, MOVES.map(m => [m, set(x => { x.move = m === "none" ? undefined : m; })]))],
    k === "video" && [c.fit === "contain" ? "Fill the frame" : "Show it whole", set(x => { x.fit = x.fit === "contain" ? undefined : "contain"; })],
    k === "audio" && [c.duck ? "Do not duck under the voice" : "Duck under the voice", set(x => { x.duck = !x.duck; })],
    k === "audio" && [c.loop ? "Play once" : "Loop", set(x => { x.loop = !x.loop; })], "-",
    ["Split at the playhead", () => split(c.id), "B"],
    ["Duplicate", () => duplicate(c.id)],
    ["Settings", () => openPanel("clip")],
    ["Delete", () => removeClip(c.id), "Del"],
  ];
}
export function laneMenu(e, track, at) {
  const t = app.Q.seq.tracks.find(x => x.id === track);
  return [
    [t.kind === "audio" ? "Add a sound here…" : "Add a picture here…", () => pick(e, t.kind === "audio", a => addClip(track, at, a))],
    "-", [t.off ? (t.kind === "audio" ? "Unmute the track" : "Show the track") : t.kind === "audio" ? "Mute the track" : "Hide the track", () => setTrack(track, { off: !t.off })],
    [t.lock ? "Unlock the track" : "Lock the track", () => setTrack(track, { lock: !t.lock })],
    ["Add a video track", () => addTrack("video")], ["Add a sound track", () => addTrack("audio")],
  ];
}
export function clipKey(e) { // the keys for the clip in hand; true when one was used
  const k = e.key.toLowerCase();
  if (!tlx.clip || !clipById(tlx.clip)) return false;
  if (k === "delete" || k === "backspace") removeClip();
  else if (k === "b") split();
  else if (k === "escape") tlx.clip = null;
  else return false;
  return true;
}
export const showClip = id => { tlx.clip = id; openPanel("clip"); tick().then(() => q("#clippanel")?.scrollIntoView({ block: "nearest" })); };
export { clock };
