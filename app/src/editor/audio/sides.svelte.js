// What a sound is like: whether one side of it is silent, and what is wrong with it. Asked once
// for each, and only when it is looked at.
import { api, app } from "../core.svelte.js";
const known = $state({}), asked = new Set();
// The side that has all of it, or null: of a clip, or "" for the recording.
export function onlySide(clip) {
  const key = app.P?.name + " " + clip;
  if (!asked.has(key)) { asked.add(key); api("api/sides" + (clip ? "?id=" + encodeURIComponent(clip) : "")).then(r => (known[key] = r.only), () => {}); }
  return known[key] ?? null;
}
// What a clip's file, or "" the recording, seems to need: { hum, clicks, crackle, ess }.
export function needsOf(clip) {
  const key = "needs " + app.P?.name + " " + clip;
  if (!asked.has(key)) { asked.add(key); api("api/needs" + (clip ? "?id=" + encodeURIComponent(clip) : "")).then(r => (known[key] = r), () => {}); }
  return known[key] ?? null;
}
