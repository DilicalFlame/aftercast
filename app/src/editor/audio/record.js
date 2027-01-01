// Moves of a strip's level or place while it plays, kept as points.
import { thin, value } from "../seq/keys.js";

export const WAYS = [["", "Not kept"], ["held", "While you hold"], ["on", "From then on"], ["over", "Over all before"]];
const NEAR = 0.02, BACK = 0.25; // seconds: to the first move, and back to the line as it was

// The line with what was moved in it: `old` points, what it stood at without them, stretches of
// [second, value] in order, how far off few points may be, and whether it goes back after.
export function write(old, base, parts, off, goesBack) {
  let line = old ?? [];
  for (const part of parts) {
    if (!part.length) continue;
    const a = part[0][0], b = part.at(-1)[0], was = line, at = t => +(value(was, t) ?? base).toFixed(4), later = was.filter(p => p[0] > b + BACK);
    line = [...was.filter(p => p[0] < a - NEAR), ...(a > NEAR ? [[+(a - NEAR).toFixed(5), at(a - NEAR)]] : []), ...thin(part, off).map(([t, v]) => [+t.toFixed(5), +v.toFixed(4)]), ...(goesBack || later.length ? [[+(b + BACK).toFixed(5), at(b + BACK)]] : []), ...later];
  }
  return line;
}

/* ---- what is being moved now ---- */
let run = null; // { way, from, takes }: since it began to play; a take is one value of one strip
const key = (id, name) => id + " " + name;
export const taking = () => !!run;
export function begin(way, t) { run = way ? { way, from: t, takes: new Map() } : null; }
// A strip's value is moved by hand. `was`: what it stood at, by its second.
export function hand(id, name, v, was) {
  let x = run.takes.get(key(id, name)); if (!x) run.takes.set(key(id, name), (x = { id, name, parts: run.way === "over" ? [[[run.from, was(run.from)]]] : [], held: false }));
  if (!x.held && (run.way === "held" || !x.parts.length)) x.parts.push([]); x.v = v; x.held = true;
}
export function letGo(id, name) { const x = run?.takes.get(key(id, name)); if (x) x.held = false; }
// The value under the hand, or the one it was left at; undefined: it follows its line.
export function inHand(id, name) { const x = run?.takes.get(key(id, name)); return x && (x.held || run.way !== "held") ? x.v : undefined; }
export function step(t) {
  for (const x of run?.takes.values() ?? []) { if (!x.held && run.way === "held") continue; const part = x.parts.at(-1), last = part.at(-1); if (!last || t > last[0] + 0.001) { if (run.way === "over" && part.length === 1) part.push([t - 0.001, part[0][1]]); part.push([t, x.v]); } }
}
// It stopped: what was taken, to be written.
export function end() { const was = run; run = null; return was ? [...was.takes.values()].map(x => ({ ...x, goesBack: was.way === "held" })) : []; }
