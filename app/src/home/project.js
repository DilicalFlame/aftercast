// The menu of a project, wherever it is shown.
import { api } from "../lib/api.js";
import { title } from "../lib/projects.js";
import { shell, go, fail, say, changed, close } from "../shell/shell.svelte.js";
import { menu } from "../ui/Menu.svelte";

export function open(p, behind = false) { go(p.live ? "live" : `editor/${p.name}`, { behind }); }

export function projectMenu(e, p, series, { rename, under } = {}) {
  const again = () => (changed(), null);
  const others = [...series.values()].filter(s => s.slug !== p.series && s.slug !== "rehearse");
  const move = s => api("/api/projects/move", { name: p.name, series: s.slug })
    .then(() => { close("editor/" + p.name); close("session/" + p.name); say(`Moved to ${s.name}`); again(); }, fail);
  menu(e, [
    ["Open", () => open(p), { key: "Enter" }],
    ["Open in a new tab", () => open(p, true), { key: "Ctrl Enter" }],
    ...(p.lines ? [["Export", () => go(`editor/${p.name}/export`)]] : []),
    ["What happened", () => go("session/" + p.name)],
    null,
    ...(rename ? [["Rename", rename, { key: "F2" }]] : []),
    ...(others.length ? [["Move to another series", () => menu(e, others.map(s => [s.name, () => move(s)]), { under })]] : []),
    ["Make a copy", () => { say("Making a copy"); api("/api/projects/copy", { name: p.name }).then(() => { say("Copied"); again(); }, fail); }],
    ["Show the files", () => api("/api/projects/show", { name: p.name }).catch(fail)],
    null,
    ["Delete", () => (shell.over = { kind: "delete", p, name: title(p, series), colour: series.get(p.series)?.colour }), { bad: true }],
  ], { under });
}
