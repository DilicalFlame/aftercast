// The tab this project is in, and the panels at the left: which, in what order.
import { ui } from "./state.svelte.js";

/* ---- the tab this project is in ---- */
const asked = new URLSearchParams(location.search);
export const project = asked.get("p");
export const only = asked.get("t"); // the one video this tab was opened for, else null
export const tab = parent.editors?.get("editor/" + project + (only ? "?film=" + only : "")) ?? { go() {}, ready() {}, title() {}, busy() {}, key() {} };
/* ---- the panels at the left: which, in what order, how wide ---- */
export const PANELS = { add: "Add", words: "Words", review: "Check", pauses: "Pauses", spelling: "Spelling", board: "Board", layers: "Layers", markers: "Markers", chapters: "Chapters", pictures: "Pictures", assistant: "Claude", history: "History", export: "Export" };
const ALIAS = { check: "review", claude: "assistant", storyboard: "board", description: "chapters" }; // as links name them
export const dock = $state({ order: Object.keys(PANELS), hidden: [], at: "words", open: true });
try { Object.assign(dock, JSON.parse(localStorage.getItem("panels"))); } catch {}
export function setDock(change) { // every panel is there once, in the order it was put
  Object.assign(dock, change);
  const all = Object.keys(PANELS); dock.order = dock.order.filter((id, i, o) => id in PANELS && o.indexOf(id) === i);
  for (const id of all) if (!dock.order.includes(id)) { const i = dock.order.indexOf(all[all.indexOf(id) - 1]); dock.order.splice(i + 1, 0, id); } // a new one after its neighbour
  if (!(dock.at in PANELS)) dock.at = "words";
  localStorage.setItem("panels", JSON.stringify(dock));
}
setDock({});
export const panelShown = id => dock.open && dock.at === id;
export function openPanel(id) {
  id = ALIAS[id] ?? id;
  if (id === "clip") { ui.join = ""; return; } // what is in hand, at the right
  if (id in PANELS) setDock({ at: id, open: true, hidden: dock.hidden.filter(x => x !== id) });
}
export function movePanel(id, before) { // along the rail, in front of another
  if (id === before) return;
  const order = dock.order.filter(x => x !== id); order.splice(order.indexOf(before), 0, id);
  setDock({ order });
}
