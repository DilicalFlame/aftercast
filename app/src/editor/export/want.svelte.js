// What is chosen in the Export panel, kept while the panel is closed, and what there is to choose from.
import { api, app, audio, ax, fail, pickOn, ui } from "../core.svelte.js";
import { clipById, tlx } from "../seq.svelte.js";
import { askOf } from "./ask.js";

const FRESH = { preset: "", size: null, fps: null, quality: null, rate: null, part: "all", tracks: false, chapters: true, about: {}, shorts: false };
export const want = $state({ ...FRESH });
export const have = $state({ presets: [], about: {}, chapters: false, cq: 23, encoder: "auto", of: "" });
export const preset = () => have.presets.find(p => p.id === want.preset);
// A change of preset begins with what it says.
export const choose = id => Object.assign(want, { preset: id, size: null, fps: null, quality: null, rate: null });

export async function look(first) { // what there is; `first` is the preset a video opens on
  const of = ui.folder + "/" + ui.film;
  try {
    const got = await api("api/exports?id=" + encodeURIComponent(ui.film));
    if (have.of !== of) Object.assign(want, structuredClone(FRESH), { preset: first });
    Object.assign(have, got, { of });
  } catch (e) { fail(e); }
}
// Where the parts are, in seconds of the video as it plays when exported.
export function places(now = audio.currentTime) {
  const c = clipById(tlx.clip);
  return { marks: pickOn() ? ui.pick.map(ax) : null, clip: c ? [ax(c.start), ax(c.end)] : null, now: ax(now) };
}
export const ask = () => askOf($state.snapshot(want), preset(), places(), $state.snapshot(have.about));
export async function by(encoder) { try { await api("/api/prefs", { key: "render.encoder", value: encoder }); have.encoder = encoder; } catch (e) { fail(e); } }
export async function keep(p) { try { const got = await api("api/exports/preset", { keep: p }); have.presets = got.presets; choose(got.id); } catch (e) { fail(e); } }
export async function drop(id) { try { have.presets = (await api("api/exports/preset", { drop: id })).presets; choose("youtube"); } catch (e) { fail(e); } }
