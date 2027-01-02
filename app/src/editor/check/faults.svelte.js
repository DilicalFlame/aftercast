// What may be wrong with the video that is open, as `check.rs` finds it, and putting it right.
import { api, app, change, doSeq, fail, openPanel, seekTo, start, un } from "../core.svelte.js";
import { clipById, swap } from "../seq.svelte.js";

export const faults = $state({ all: [], watched: true, of: "" });
// Quick captions and spelling have places of their own in the app.
const OWN = ["fast", "spell"];
export const shown = () => faults.all.filter(f => !OWN.includes(f.kind));
export const serious = () => faults.all.filter(f => f.serious);

let asked = 0;
export async function lookFaults() {
  const me = ++asked;
  try { const got = await api("api/check"); if (me === asked) Object.assign(faults, { all: got.faults, watched: got.watched }); } catch { /* a project without its lines has none */ }
}
export const watch = () => start("api/check", {});
export const mean = f => api("api/check/meant", { key: f.key }).then(got => (faults.all = got.faults), fail);
export const goTo = f => seekTo(f.rec[0]);
export async function putRight(f) {
  const { fix } = f;
  if (fix.cut) await change("api/cut", { ranges: [fix.cut], why: f.words });
  else if (fix.do) await doSeq(fix.do);
  else if (fix.swap) { const c = clipById(fix.swap); if (c) swap(c); }
  else if (fix.panel) openPanel(fix.panel);
  await lookFaults();
}
