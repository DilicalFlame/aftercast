// What can be done, by name: the one table of the core (`actions.toml`), the keys in force,
// and who does each. Keys are written nowhere else.
import { api } from "../lib/api.js";
import { named, pressed } from "./keys.js";

class Table { now = $state.raw({ set: "before", own: [], actions: [] }); }
const T = new Table();
const told = typeof BroadcastChannel === "undefined" ? null : new BroadcastChannel("actions"); // the editor is a page of its own
if (told) told.onmessage = e => (T.now = e.data);
const take = got => { T.now = got; return got; };
const tell = got => { told?.postMessage(got); return take(got); };
export const loadActions = () => api("/api/actions").then(take);
export const setKey = (id, keys, swap = false) => api("/api/actions/key", { id, keys, swap }).then(tell);
export const setKeys = set => api("/api/actions/set", { set }).then(tell);
export const table = () => T.now;

/* ---- who does what ---- */
const doers = new Map(); // place -> id -> [run, when]
let where = () => [];
// What an action does in a place of the page: a function, or one with what has to be true
// first. Gone again with what is returned.
export function can(place, acts) {
  const all = new Map(Object.entries(acts).map(([id, a]) => [id, [a].flat()]));
  doers.set(place, all);
  return () => { if (doers.get(place) === all) doers.delete(place); };
}
export const placed = fn => (where = fn); // the places the page is in now, the closest first
const doer = (id, at) => { for (const p of at) { const d = doers.get(p)?.get(id); if (d) return d; } };
export const able = (id, e, at = where()) => { const d = doer(id, at); return !!d && (!d[1] || !!d[1](e)); };
export function act(id, e, at = where()) { if (!able(id, e, at)) return false; doer(id, at)[0](e); return true; }

/* ---- keys ---- */
// The action a key stands for, the closest place first. Shift may be left out of a letter.
export function actionOf(e, at = where()) {
  for (const key of pressed(e)) for (const p of at) { const a = T.now.actions.find(a => a.in.includes(p) && a.keys.includes(key)); if (a) return a; }
}
export function onKey(e, at = where()) { const a = actionOf(e, at); return !!a && act(a.id, e, at); }
export const keyOf = id => { const k = T.now.actions.find(a => a.id === id)?.keys[0]; return k ? named(k) : undefined; };
export const hint = id => { const k = keyOf(id); return k ? ` (${k})` : ""; }; // for a title
// What can be done now, for Ctrl K.
export const possible = () => { const at = where(); return T.now.actions.filter(a => a.in.some(p => at.includes(p)) && able(a.id, null, at)).map(a => ({ ...a, key: a.keys[0] ? named(a.keys[0]) : "" })); };
