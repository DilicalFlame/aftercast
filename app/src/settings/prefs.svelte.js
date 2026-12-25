// The settings as the settings file has them, and changing one.
import { api } from "../lib/api.js";
import { L, tell } from "../live/live.svelte.js";
import { fail, say, tune } from "../shell/shell.svelte.js";

class Prefs {
  set = $state.raw(null); // by key: { value, default, kind, min, max, options, label, help, when }
  commands = $state.raw([]);
  places = $state.raw({}); // { file, home, sessions }
  broken = $state(""); // what is wrong with the settings file
  obs = $state.raw(null); // what /api/start/obs says
  mics = $state.raw([]);
}
export const P = new Prefs();

function take({ set, commands, ...places }) {
  P.set = set; P.commands = commands; P.places = places; P.broken = "";
  tune({ still: !set["tui.animations"].value, plain: !set["tui.name_colors"].value });
}
export const load = () => api("/api/prefs").then(take, e => { P.broken = e.message; });
export const lookObs = () => api("/api/start/obs").then(o => (P.obs = o), e => (P.obs = { error: e.message }));

async function send(path, body, when) {
  try { take(await api(path, body)); } catch (e) { fail(e); return false; }
  if (!L.stands.up) return true;
  tell("reload"); // what runs reads the file again
  if (when === "next") say("From the next time you go live or record");
  return true;
}
export const put = (key, value) => send("/api/prefs", { key, value }, P.set[key].when);
export const command = body => send("/api/prefs/command", body, "next");
