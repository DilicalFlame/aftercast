// The strips of the mixer: the voice, every sound track, and the whole. What a strip is set to
// is the track's own value, so the mixer and the timeline show one thing.
import { app, saveSeq } from "../core.svelte.js";
import { copy, tlx } from "../seq/clips.svelte.js";
import { setTrack } from "../seq/change.js";

const NAMES = { Overlays: "Titles", Scenes: "Pictures", "Voice +": "Added voice" }; // as they are first called
export const called = t => NAMES[t.name] ?? t.name;
export function strips(seq = app.Q?.seq) {
  if (!seq) return [];
  const icon = t => (/music/i.test(t.name) ? "music" : "vol");
  return [
    { id: "voice", name: "Voice", icon: "mic", gain: seq.voice ?? 1, pan: seq.voice_pan ?? 0, off: !!seq.voice_off, chain: seq.voice_chain ?? [] },
    ...seq.tracks.filter(t => t.kind === "audio").map(t => ({ id: t.id, name: called(t), icon: icon(t), gain: t.gain ?? 1, pan: t.pan ?? 0, off: !!t.off, chain: t.chain ?? [] })),
    { id: "whole", name: "All of it", icon: "out", gain: seq.whole?.gain ?? 1, pan: 0, off: false, chain: seq.whole?.chain ?? [], whole: true },
  ];
}
const PLAIN = { gain: 1, pan: 0, off: false }, tidy = (k, v) => (v === PLAIN[k] || (Array.isArray(v) && !v.length) ? undefined : v);
// Sets values of a strip. What is as it was recorded is not written.
export function setStrip(id, patch, how = saveSeq) {
  const set = Object.fromEntries(Object.entries(patch).map(([k, v]) => [k, tidy(k, v)]));
  if (id !== "voice" && id !== "whole") return setTrack(id, "off" in set ? { ...set, off: !!set.off } : set, how);
  const s = copy();
  if (id === "voice") for (const [k, v] of Object.entries(set)) s[{ gain: "voice", pan: "voice_pan", off: "voice_off", chain: "voice_chain" }[k]] = v;
  else { const w = { ...s.whole, ...set }; for (const k in w) if (w[k] === undefined) delete w[k]; s.whole = Object.keys(w).length ? w : undefined; }
  how(s);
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
