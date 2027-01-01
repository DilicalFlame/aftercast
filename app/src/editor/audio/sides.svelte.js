// Whether one side of a sound is silent: asked once for each, and only when it is looked at.
import { api, app } from "../core.svelte.js";
const known = $state({}), asked = new Set();
// The side that has all of it, or null: of a clip, or "" for the recording.
export function onlySide(clip) {
  const key = app.P?.name + " " + clip;
  if (!asked.has(key)) { asked.add(key); api("api/sides" + (clip ? "?id=" + encodeURIComponent(clip) : "")).then(r => (known[key] = r.only), () => {}); }
  return known[key] ?? null;
}
