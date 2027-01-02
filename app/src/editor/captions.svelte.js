// The captions of the open video as the core reads them: where each is, how quick it is to
// read, and which clip it is once they are clips of their own.
import { api, app, doSeq, esc, fail, toast, toEdit } from "./core.svelte.js";
import { clipById, seq } from "./seq.svelte.js";

export { byLine, changed } from "./captions/rules.js";

class Captions {
  all = $state.raw([]); // { id, at, end, text, seconds, pace, level, hold }
  limits = $state.raw([15, 20]); // letters a second: quick from the first on, too quick from the second
}
export const caps = new Captions();
export const SPEED = ["", "Quick to read", "Too quick to read"];

let asked = 0;
export async function loadCaptions() {
  const me = ++asked, got = await api("api/captions").catch(() => null);
  if (me === asked) { caps.all = got?.captions ?? []; if (got) caps.limits = got.limits; }
}
/* ---- captions as clips ---- */
export const wordTracks = () => seq()?.tracks.filter(t => t.kind === "words") ?? [];
export const isCaption = c => !!c && wordTracks().some(t => t.id === c.track);
export const asClips = (how = {}) => doSeq({ do: "captions", ...how });
// What a caption says: its own words, or those of its line.
export function saysOf(c) {
  if (c.text || !c.line) return c.text ?? "";
  const [a, b] = c.line;
  return (app.P?.chunks ?? []).filter(k => k.e > a && k.s < b).flatMap(k => k.w).filter(w => (w[1] + w[2]) / 2 >= a && (w[1] + w[2]) / 2 < b).map(w => w[0].trim()).join(" ");
}
// Does something to a caption, which is made a clip first when none is.
export async function withClip(cap, act) {
  let id = cap.id;
  if (!id) {
    if (!(await asClips())) return;
    id = app.Q.seq.clips.filter(isCaption).sort((p, r) => Math.abs(p.start - cap.at) - Math.abs(r.start - cap.at))[0]?.id;
  }
  const c = clipById(id); if (c) return act(c);
}
export const write = (c, text) => doSeq({ do: "set", id: c.id, set: { text: text.replace(/\s+/g, " ").trim() === saysOf({ ...c, text: "" }) ? null : text.trim() || null } });
export const halve = c => doSeq({ do: "split", ids: [c.id], at: (toEdit(c.start) + toEdit(c.end)) / 2 });
export const shorter = cap => api("api/captions/shorter", { text: cap.text, seconds: cap.seconds }).then(x => x.ways, e => { fail(e); return []; });
/* ---- words looked for in all of the project ---- */
export const KINDS = { line: "What is said", caption: "Captions", title: "Titles", marker: "Markers", name: "Names", description: "Descriptions" };
export async function replace(body, after) {
  try { const { done } = await api("api/find/replace", body); await after(); toast(`Written ${done} ${done === 1 ? "time" : "times"}: ${esc(body.to) || "nothing"}`); return done; } catch (e) { fail(e); }
}
