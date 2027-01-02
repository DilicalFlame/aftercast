// What was heard of the sounds on the timeline: what kind each is, and where its beats are. And
// what is done with that: a song made to fit, pictures put on the beats.
import { app, api, ax, doSeq } from "../core.svelte.js";
import { menu } from "../pop.js";
import { change, lasts } from "./change.js";
import { clipById, picked, rate, shownAt, tlx, trackOf } from "./clips.svelte.js";

export const KINDS = [["voice", "Voice"], ["music", "Music"], ["effect", "Effect"], ["room", "Room"]];
// By file: what was heard, or null when it could not be. Asked for one after the other.
const known = $state({});
const asked = new Set(); let last = Promise.resolve();
const fileOf = c => (c.asset != null ? "a" + c.asset : c.file);
export const isSound = c => !!c && trackOf(c)?.kind === "audio" && !!fileOf(c);
export function heardOf(c) {
  const key = c && fileOf(c); if (!key || !isSound(c)) return null;
  if (!asked.has(key)) { asked.add(key); last = last.then(() => api("api/heard?id=" + encodeURIComponent(c.id))).then(h => (known[key] = h), () => (known[key] = null)); }
  return known[key];
}
// What it is: as you said, or as it sounds. Less than half sure is no guess.
export const kindOf = c => c?.sound ?? (heardOf(c)?.sure >= 0.5 ? heardOf(c).kind : null);
// Music goes down when you speak, and a voice does not; the rest stays as it was set.
export const setKind = (id, kind) => change(id, c => { c.sound = kind; if (kind === "music") c.duck = true; else if (kind === "voice") delete c.duck; });
const musical = c => heardOf(c)?.beats.length > 3 && [null, "music"].includes(kindOf(c));
// The beats a clip plays, { at, bar }, in seconds of the video.
export function beatsOf(c) {
  if (!isSound(c) || lasts({ from: ax(c.start), to: ax(c.end) }) < 1 || !musical(c)) return [];
  const h = heardOf(c), a = ax(c.start), b = ax(c.end), out = [];
  for (let n = 0; n < 500; n++) {
    const from = a + shownAt(c, h.length * n); if (from >= b || (n && !c.loop) || h.length < 0.5) break;
    h.beats.forEach((t, i) => { const at = from + t / rate(c); if (at >= a - 0.001 && at < b) out.push({ at, bar: i >= h.first && (i - h.first) % h.meter === 0 }); });
  }
  return out;
}
// The clips that play one song with this one, in order (`song` in ac-render); none: no music.
export function song(id) {
  const c = clipById(id); if (!c || !musical(c)) return null;
  return app.Q.seq.clips.filter(o => o.id === id || (c.group && o.group === c.group && o.track === c.track && o.asset === c.asset && o.file === c.file)).sort((p, r) => p.start - r.start);
}
export const songLong = id => { const all = song(id); return all && ax(all.at(-1).end) - ax(all[0].start); };
// Cut where it goes on alike, so that it ends with its own ending after so many seconds.
export async function fitSong(id, length, nth = 0) {
  const first = song(id)?.[0].id ?? id, made = await doSeq({ do: "song", id: first, length, nth });
  if (made) { tlx.clip = first; tlx.sel = song(first)?.map(c => c.id) ?? [first]; tlx.fit = { id: first, to: length, nth }; }
  return !!made;
}
/* ---- pictures on the beats ---- */
export const pictures = () => picked().filter(id => trackOf(clipById(id))?.kind === "video");
export const overMusic = () => pictures().length > 0 && app.Q.seq.clips.some(c => beatsOf(c).length);
const on = every => () => doSeq({ do: "beats", ids: pictures(), every });
const spot = () => { const r = document.querySelector(`[data-id="${pictures()[0]}"]`)?.getBoundingClientRect(); return { type: "contextmenu", clientX: r?.left ?? innerWidth / 2, clientY: r?.top ?? innerHeight / 2 }; };
export const beatsMenu = (e = spot()) => menu(e, [["A picture at every beat", on("beat")], ["At every second beat", on("second")], ["At every bar", on("bar")]]);
/* ---- sounds in groups ---- */
export const bus = (ids, to, off = false) => doSeq({ do: "bus", ids: [].concat(ids), to, off });
export const busOf = t => app.Q?.seq.tracks.find(b => b.kind === "bus" && b.id === t?.to);
