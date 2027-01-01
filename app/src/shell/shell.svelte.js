// The tabs and what is over them. A place is opened with go("editor/<project>"), by the page,
// by a link or by the command line alike.
import { KINDS, read, tabOf } from "./places.js";

function kept(name) { try { return JSON.parse(localStorage[name]); } catch { return null; } }
const HOME = { id: "home", place: "home", title: "Home" };
// What goes on now is not begun again by opening the app.
const again = () => ((kept("look2")?.back || localStorage.back) && kept("tabs")?.filter(t => t.id !== "home" && !["live", "record", "rehearse", "player"].includes(t.id))) || [];

class Shell {
  tabs = $state([HOME, ...again()]);
  at = $state("home");
  said = $state.raw(null); // { text, bad }
  over = $state.raw(null); // what is over the page: { kind, ... }
  opened = $state.raw(kept("opened") ?? []); // the tabs one was on, the last first
  changes = $state(0); // goes up when a project or a series was made, named or deleted
  look = $state(kept("look2") ?? { theme: "graphite" }); // { theme, still, plain, back }
}
export const shell = new Shell();
delete localStorage.back; // said once, by an update

export function go(place, { behind = false } = {}) {
  const { kind, q } = read(place);
  if (kind === "new" || kind === "search") { shell.over = { kind, ...q }; return; }
  const id = tabOf(place);
  let tab = shell.tabs.find(t => t.id === id);
  if (!tab) {
    const [title, icon] = KINDS[kind];
    shell.tabs.push({ id, place, title, icon });
  } else tab.place = place;
  if (!behind) shell.at = id;
}
export function seen(id) { // kept for the list under the plus
  if (id === "home" || shell.opened[0] === id) return;
  shell.opened = [id, ...shell.opened.filter(o => o !== id)].slice(0, 100);
  localStorage.opened = JSON.stringify(shell.opened);
}
export function close(id) {
  const i = shell.tabs.findIndex(t => t.id === id);
  if (i <= 0) return; // Home stays
  shell.tabs.splice(i, 1);
  if (shell.at === id) shell.at = shell.tabs[Math.min(i, shell.tabs.length - 1)].id;
}
// Every tab of a project that is not there any more under that name.
export function closeProject(name) { for (const t of [...shell.tabs]) if ([`editor/${name}`, `session/${name}`].includes(t.id.split("?")[0])) close(t.id); }
// The tabs beside this one: all others, or only those after it.
export function closeOthers(id, after = false) {
  const i = shell.tabs.findIndex(t => t.id === id), keep = (t, n) => n === 0 || t.id === id || (after && n < i);
  shell.tabs = shell.tabs.filter(keep);
  if (!shell.tabs.some(t => t.id === shell.at)) shell.at = id;
}
export function step(by) {
  const n = shell.tabs.length, i = shell.tabs.findIndex(t => t.id === shell.at);
  shell.at = shell.tabs[(i + by + n) % n].id;
}
export const name = (id, title, icon) => { const t = shell.tabs.find(t => t.id === id); if (t && title) t.title = title; if (t && icon) t.icon = icon; };

let timer;
export function say(text, bad = false) {
  shell.said = { text, bad }; clearTimeout(timer); timer = setTimeout(() => (shell.said = null), bad ? 9000 : 3500);
}
export const changed = () => { shell.changes++; };
export const fail = e => say(e.message || String(e), true);

// How the app looks and opens, kept on this computer: see public/look.js.
export function tune(some) { Object.assign(shell.look, some); localStorage.look2 = JSON.stringify(shell.look); window.look(); }
export const theme = name => tune({ theme: name });
