// What a sound's level is at a moment of its clip: along its own line, and down while you speak.
import { app, toEdit } from "../core.svelte.js";
import { dB, gainOf, trackOf } from "../seq/clips.svelte.js";
import { value, withLine } from "../seq/keys.js";
import { duckLine, spoken } from "./duck.js";

// A clip's `gain` or `pan`, `k` seconds into it.
export function valueAt(c, name, k) { const v = value(c.keys?.[name], k); return name === "pan" ? v ?? c.pan ?? 0 : v === undefined ? c.gain ?? 1 : gainOf(v); }
// A clip that is somebody speaking: it was said of it, or it is on the track for your voice (`speaks` in ac-render).
const speaks = c => { const t = trackOf(c); return t?.kind === "audio" && !t.off && (c.sound ? c.sound === "voice" : c.track === "a1"); };
let of = [], words = [], lines = new Map();
// The line over the whole video of what goes down as `how` says; it is made again when the words
// or the cuts change.
function under(how) {
  const P = app.P, voices = (app.Q?.seq.clips ?? []).filter(speaks).map(c => [toEdit(c.start), toEdit(c.end)]), now = [P.plan, P.chunks, P.muted, voices.join()]; if (now.some((x, i) => x !== of[i])) { of = now; words = spoken(P, voices); lines = new Map(); }
  const key = JSON.stringify(how ?? null); if (!lines.has(key)) lines.set(key, duckLine(words, how)); return lines.get(key);
}
export const duckAt = (c, t) => (c.duck && !speaks(c) ? 10 ** ((value(under(c.ducking), t) ?? 0) / 20) : 1);
// The points of it that lie in a clip, in seconds into it, with its ends.
export function ducks(c) {
  const a = toEdit(c.start), len = toEdit(c.end) - a, all = under(c.ducking), at = t => value(all, a + t) ?? 0;
  return [[0, at(0)], ...all.filter(p => p[0] > a && p[0] < a + len).map(p => [+(p[0] - a).toFixed(3), ...p.slice(1)]), [+len.toFixed(3), at(len)]];
}
// The line as it is heard, as the clip's own: it can be pulled, and no longer follows the words.
export function mine(x) {
  const down = ducks(x), own = x.keys?.gain, all = own ? [...new Set([...down, ...own].map(p => p[0]))].sort((p, q) => p - q).map(t => [t, value(down, t) + value(own, t)]) : down.map(p => [p[0], p[1] + dB(x.gain ?? 1), ...p.slice(2)]);
  x.keys = withLine(x.keys, "gain", all.map(([t, v, ...e]) => [t, +v.toFixed(3), ...e])); delete x.duck; delete x.ducking;
}
