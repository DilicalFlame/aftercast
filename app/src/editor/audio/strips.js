// The strips of the mixer: the voice, every sound track, and the whole. What a strip is set to
// is the track's own value, so the mixer and the timeline show one thing.
import { app, audio, saveSeq, toEdit } from "../core.svelte.js";
import { copy, dB, gainOf, tlx, trySeq } from "../seq/clips.svelte.js";
import { put, value, withLine } from "../seq/keys.js";
import * as record from "./record.js";

const NAMES = { Overlays: "Titles", Scenes: "Pictures", "Voice +": "Added voice" }; // as they are first called
export const called = t => NAMES[t.name] ?? t.name;
export function strips(seq = app.Q?.seq) {
  if (!seq) return [];
  const icon = t => (/music/i.test(t.name) ? "music" : "vol");
  return [
    { id: "voice", name: "Voice", icon: "mic", gain: seq.voice ?? 1, pan: seq.voice_pan ?? 0, off: !!seq.voice_off, chain: seq.voice_chain ?? [], keys: seq.voice_keys },
    ...seq.tracks.filter(t => t.kind === "audio").map(t => ({ id: t.id, name: called(t), icon: icon(t), gain: t.gain ?? 1, pan: t.pan ?? 0, off: !!t.off, chain: t.chain ?? [], keys: t.keys, to: seq.tracks.find(b => b.id === t.to && b.kind === "bus")?.name })),
    ...seq.tracks.filter(t => t.kind === "bus").map(t => ({ id: t.id, name: t.name, icon: "folder", gain: t.gain ?? 1, pan: t.pan ?? 0, off: !!t.off, chain: t.chain ?? [], keys: t.keys, bus: true })),
    { id: "whole", name: "All of it", icon: "out", gain: seq.whole?.gain ?? 1, pan: 0, off: false, chain: seq.whole?.chain ?? [], keys: seq.whole?.keys, whole: true },
  ];
}
const PLAIN = { gain: 1, pan: 0, off: false }, tidy = (k, v) => (v === PLAIN[k] || (Array.isArray(v) && !v.length) ? undefined : v);
// Sets values of a strip. What is as it was recorded is not written.
export function setStrip(id, patch, how = saveSeq, of = app.Q.seq) {
  const set = Object.fromEntries(Object.entries(patch).map(([k, v]) => [k, tidy(k, v)]));
  const s = JSON.parse(JSON.stringify(of));
  if (id !== "voice" && id !== "whole") { const t = s.tracks.find(x => x.id === id); if (!t) return; Object.assign(t, set, "off" in set ? { off: !!set.off } : {}); return how(s); }
  if (id === "voice") for (const [k, v] of Object.entries(set)) s[{ gain: "voice", pan: "voice_pan", off: "voice_off", chain: "voice_chain", keys: "voice_keys" }[k]] = v;
  else { const w = { ...s.whole, ...set }; for (const k in w) if (w[k] === undefined) delete w[k]; s.whole = Object.keys(w).length ? w : undefined; }
  how(s);
}
/* ---- a strip that moves: its points stand at seconds of the recording, its level in dB ---- */
const find = id => strips().find(s => s.id === id);
let drawn = new WeakMap(), plan = null; // its points in the video's own seconds, as long as neither changes
function along(points) {
  if (plan !== app.P.plan) { plan = app.P.plan; drawn = new WeakMap(); }
  let l = drawn.get(points); if (!l) drawn.set(points, (l = points.map(p => [toEdit(p[0]), p[1], p[2]]))); return l;
}
// What a strip's `gain` or `pan` is at second `t` of the recording, under the hand or along its
// points; undefined where it stands still.
export function levelAt(id, name, t) {
  const hand = record.inHand(id, name), points = hand === undefined ? find(id)?.keys?.[name] : null, v = hand ?? (points ? value(along(points), toEdit(t)) : undefined);
  return v === undefined || name === "pan" ? v : gainOf(v);
}
// A strip's slider is moved to `v` (its level in dB). While moves are kept it is one of them;
// where the strip moves already, it is the point at the playhead; else its plain value.
export function slide(id, name, v, done) {
  const s = find(id), t = audio.currentTime, points = s.keys?.[name];
  if (record.taking() && !audio.paused) { record.hand(id, name, v, at => value(points, at) ?? (name === "gain" ? dB(s.gain) : s.pan)); if (done) record.letGo(id, name); return; }
  const how = done ? saveSeq : trySeq;
  if (points) return setStrip(id, { keys: withLine(s.keys, name, put(points, t, v, 0.15)) }, how);
  setStrip(id, { [name]: name === "gain" ? gainOf(v) : v }, how);
}
// What was moved while it played, written as points: one step for all of it.
export function keepMoves(takes) {
  if (!takes.length) return; let seq = app.Q.seq;
  for (const x of takes) {
    const s = strips(seq).find(s => s.id === x.id); if (!s) continue;
    setStrip(x.id, { keys: withLine(s.keys, x.name, record.write(s.keys?.[x.name], x.name === "gain" ? dB(s.gain) : s.pan, x.parts, x.name === "gain" ? 0.4 : 0.03, x.goesBack)) }, next => (seq = next), seq);
  }
  saveSeq(seq, "Moved the levels");
}
/* ---- the steps of a chain ---- */
export const stepOf = (chain, name) => chain?.find(s => s.name === name);
// The chain with a step set: its values, or nothing of it, or only on and off.
export function withStep(chain = [], name, values, on = true) {
  const rest = chain.filter(s => s.name !== name); if (!values || !Object.keys(values).length) return rest;
  return [...rest, { name, ...(on ? {} : { on: false }), values }];
}
// Only what is picked is heard; with Ctrl another beside it. Nothing of it is saved.
export const solo = (id, more) => { const was = tlx.solo.includes(id); tlx.solo = more ? (was ? tlx.solo.filter(x => x !== id) : [...tlx.solo, id]) : was && tlx.solo.length === 1 ? [] : [id]; };
