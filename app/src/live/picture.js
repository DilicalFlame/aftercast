// What can be done with the picture of a scene or a source: copied, saved, and opened in a window
// of its own or on a whole screen. For the menu of wherever it shows.
import { api } from "../lib/api.js";
import { fail, say } from "../shell/shell.svelte.js";
import { tell } from "./live.svelte.js";
import { fileName, screenName } from "./names.js";

const at = of => "/engine/live/picture?of=" + encodeURIComponent(of);
async function bytes(of) {
  const r = await fetch(at(of));
  if (!r.ok) throw new Error((await r.text()) || r.statusText);
  return r.blob();
}
export async function copyPicture(of) {
  try { await navigator.clipboard.write([new ClipboardItem({ "image/png": bytes(of) })]); say("Copied. Paste it anywhere"); } catch (e) { fail(e); }
}
export async function savePicture(of) {
  try {
    const { path } = await api("/app/save", { name: fileName(of) });
    if (!path) return;
    await api("/engine/live/picture", { of, path });
    say("Saved");
  } catch (e) { fail(e); }
}

// The screens are asked for before a menu needs them: they seldom change.
let screens = [];
export const lookScreens = () => api("/engine/live/screens").then(all => (screens = all), () => {});
const project = (of, screen) => { tell("project", { of, screen }); say(screen == null ? "Opened in a window" : "Esc on that screen closes it"); };
const ways = of => [["In a window", () => project(of), { icon: "window" }], ...screens.map((s, i) => [screenName(s, i), () => project(of, s.index), { icon: "screen", key: "Whole screen" }])];

// `of` is a scene or a source. `viewers`: also what viewers see, whatever scene that is.
export function pictureMenu(of, { viewers = false } = {}) {
  lookScreens();
  return [
    ["Copy the picture", () => copyPicture(of), { icon: "copy" }],
    ["Save the picture", () => savePicture(of), { icon: "down2" }],
    ["Open it bigger", ways(of), { icon: "out" }],
    ...(viewers ? [["Open what viewers see", ways(null), { icon: "eye" }]] : []),
  ];
}
