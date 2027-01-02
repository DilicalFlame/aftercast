// The takes of the voice on the page: which are made, how much of each is heard, and making one.
import { app, api, fail, follow, nr, saveSeq } from "../core.svelte.js";
import { copy, tlx } from "../seq/clips.svelte.js";
import { shares } from "./takes.js";

export const TAKES = [
  ["clean", "Voice alone", "Hum, music and noise taken out of the recording"],
  ["dry", "Less echo", "The echo of the room taken out"],
  ["studio", "Studio", "As if it was recorded in a studio: noise and room gone. Made on this computer"],
];
export const made = name => !!app.P?.sound?.made.includes(name);
export const muchOf = name => app.Q?.seq.voice_mix?.[name] ?? (name === "clean" && app.P?.sound?.clean ? 1 : 0);
export function setMuch(name, v, how = saveSeq) {
  const s = copy(), mix = { ...s.voice_mix, [name]: v }; if (name !== "clean" && !v) delete mix[name];
  if (Object.keys(mix).length) s.voice_mix = mix; else delete s.voice_mix; how(s);
}
// What of the voice plays now, for the graph.
export function voiceNow(at) {
  const order = nr.playing; if (!order) return { at, raw: tlx.raw };
  return { at, raw: tlx.raw, much: tlx.raw ? order.map(n => +(n === "recorded")) : shares(app.Q?.seq.voice_mix, order, app.P.sound.clean) };
}
// Makes a take, and then it is heard. Comes back with the model it needs when that is not here
// and nobody said it may be fetched.
export async function make(name, fetch = false) {
  try {
    const got = await api("api/take", { name, fetch }); if (got.needs) return got.needs;
    await follow(got); if (made(name) && !muchOf(name)) setMuch(name, name === "studio" ? 0.85 : 1); // a breath of the room keeps a voice its own
  } catch (e) { fail(e); }
}
