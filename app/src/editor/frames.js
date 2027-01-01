// What follows the playhead: every part asks here to be run before each frame, all of them in
// one turn. A part that gives back true has something playing of its own.
//
// With nothing playing and nobody at the mouse or the keys, a look now and then is enough; the
// first touch brings every frame back. While the project's tab is not the one shown, none.
import { untrack } from "svelte";
import { audio } from "./player.js";

const REST = 120, AFTER = 1500; // ms: between two looks at rest, and from the last touch to that
const parts = new Set();
let at = 0, frame = 0, rest = 0, seen = true, touched = performance.now();
function turn() {
  frame = rest = 0;
  const t = audio.currentTime;
  let busy = !audio.paused || t !== at; // moved by something else: played backwards, sought
  at = t;
  for (const part of parts) if (part() === true) busy = true;
  next(busy || performance.now() - touched < AFTER);
}
function next(now) {
  if (!seen || !parts.size || frame) return;
  if (now) { clearTimeout(rest); rest = 0; frame = requestAnimationFrame(turn); }
  else rest ||= setTimeout(turn, REST);
}
const touch = () => { touched = performance.now(); next(true); };
if (globalThis.addEventListener) for (const e of ["pointermove", "pointerdown", "pointerup", "keydown", "wheel", "resize", "dragover"]) addEventListener(e, touch, { capture: true, passive: true });

// Runs `part` now and before every frame; gives back what ends it.
export function everyFrame(part) {
  parts.add(part); untrack(part); touch();
  return () => parts.delete(part);
}
export function inSight(on) {
  seen = on;
  if (on) touch();
}
