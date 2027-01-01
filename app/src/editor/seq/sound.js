// A player of a sound or a picture, kept in step with the playhead.
import { ui } from "../core.svelte.js";

// `t`: the second of it that is due, and how fast it plays.
export function sync(el, t, playing, speed = 1) {
  if (el.readyState < 1) return;
  speed *= ui.rate || 1; // the speed the video is watched at
  if (Math.abs(el.playbackRate - speed) > 0.001) el.playbackRate = Math.min(16, Math.max(0.0625, speed));
  if (playing) { if (el.paused) { el.currentTime = Math.max(0, t); el.play().catch(() => {}); } else if (Math.abs(el.currentTime - t) > 0.3 * Math.max(1, speed)) el.currentTime = Math.max(0, t); }
  else { if (!el.paused) el.pause(); if (Math.abs(el.currentTime - t) > 0.04 && !el.seeking) el.currentTime = Math.max(0, t); }
}
