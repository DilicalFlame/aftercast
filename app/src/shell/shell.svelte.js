// The tabs and what is over them. A place is opened with go("editor/<project>"), by the page,
// by a link or by the command line alike.
import { KINDS, read, tabOf } from "./places.js";

class Shell {
  tabs = $state([{ id: "home", place: "home", title: "Home" }]);
  at = $state("home");
  said = $state.raw(null); // { text, bad }
  look = $state({ theme: document.documentElement.dataset.theme });
}
export const shell = new Shell();

export function go(place, { behind = false } = {}) {
  const id = tabOf(place), { kind } = read(place);
  let tab = shell.tabs.find(t => t.id === id);
  if (!tab) {
    const [title, icon] = KINDS[kind];
    shell.tabs.push({ id, place, title, icon });
  } else tab.place = place;
  if (!behind) shell.at = id;
}
export function close(id) {
  const i = shell.tabs.findIndex(t => t.id === id);
  if (i <= 0) return; // Home stays
  shell.tabs.splice(i, 1);
  if (shell.at === id) shell.at = shell.tabs[Math.min(i, shell.tabs.length - 1)].id;
}
export function step(by) {
  const n = shell.tabs.length, i = shell.tabs.findIndex(t => t.id === shell.at);
  shell.at = shell.tabs[(i + by + n) % n].id;
}
export const name = (id, title) => { const t = shell.tabs.find(t => t.id === id); if (t && title) t.title = title; };

let timer;
export function say(text, bad = false) {
  shell.said = { text, bad }; clearTimeout(timer); timer = setTimeout(() => (shell.said = null), bad ? 9000 : 3500);
}
export const fail = e => say(e.message || String(e), true);

export function theme(name) {
  shell.look.theme = document.documentElement.dataset.theme = name;
  localStorage.look2 = JSON.stringify(shell.look);
}
