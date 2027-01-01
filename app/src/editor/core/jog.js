// K held: L and J go by one frame when tapped, and at a quarter of the speed while held.
import { audio } from "../player.js";
import { play, shuttle, stepFrame, stopBacking, toggle } from "./playback.js";
import { ui } from "./state.svelte.js";

const SLOW = 0.25, HOLD = 220; // ms before a tap is a hold
let k = "", key = "", used = false, wait = 0, fast = 1; // the keys that are down, by their place; what the speed was

export function holdK(e) { // pressed: it stops at once; it plays when it is let go, if nothing came of it
  if (!e?.code) return toggle();
  if (e.repeat) return;
  k = e.code; used = !audio.paused || ui.shuttle < 0;
  if (used) { stopBacking(); audio.pause(); }
}
export function jog(way, e) { // whether K was held with it
  if (!k || !e?.code) return false;
  if (e.repeat) return true;
  used = true; key = e.code; clearTimeout(wait); stepFrame(way);
  wait = setTimeout(() => {
    if (way < 0) return shuttle(-SLOW); // a player has no backwards: in silence
    fast = ui.rate; ui.rate = SLOW; play();
  }, HOLD);
  return true;
}
function still() {
  clearTimeout(wait); key = ""; stopBacking();
  if (ui.rate === SLOW && !audio.paused) { audio.pause(); ui.rate = fast; }
}
function up(e) {
  if (key && (e.code === key || e.code === k)) still();
  if (e.code !== k) return;
  k = ""; if (!used) play();
}
addEventListener("keyup", up);
addEventListener("blur", () => { if (key) still(); k = ""; });
