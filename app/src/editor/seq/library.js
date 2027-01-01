// The storyboard filled, and a picture or a sound chosen from the library.
import { api, app, audio, canAsk, openPanel, sendAsk, start, toast, ui } from "../core.svelte.js";
import { replaceAsset } from "./change.js";
import { media, tlx, trackOf } from "./clips.svelte.js";

/* ---- the storyboard ---- */
export function planBoard() {
  if (!canAsk()) return toast("Claude Code was not found on this computer.", true);
  const voice = !app.P.picture;
  sendAsk(voice
    ? "Plan the storyboard and soundboard for this recording and fill the timeline: a picture for every thought, moving transitions, a few sounds and a music bed."
    : "Add cutaways, memes, overlays and sounds where they make this video better to watch, and fill the timeline. The speaker stays on screen most of the time.", { board: true });
  openPanel("assistant");
}
export const fill = again => start("api/board/fill", { again: !!again });
export const preview = () => start("api/seq/render", { draft: true });
export const exportVideo = () => start("api/seq/render", { draft: false });
/* ---- choosing from the library: a page of its own (Swap.svelte) ---- */
let all = null; // the library, by id, once asked for
export const forgetLibrary = () => (all = null); // something was put in it
export async function library() { if (!all) { const got = await api("api/assets"); all = new Map(got.assets.map(a => [a.id, a])); } return all; }
// `done` is told what was chosen; `first` are the words looked for at once, `at` the second it is for.
export const pick = (sounds, done, { first = "", at = audio.currentTime } = {}) => (ui.swap = { sounds, done, first, at });
export const swap = c => (ui.swap = { clip: c.id, sounds: trackOf(c)?.kind === "audio", done: a => replaceAsset(c.id, a), first: "", at: c.start });
// What the words find: sounds by their names, pictures by what is in them.
export async function findIn(words, sounds) {
  const lib = await library();
  if (!words.trim()) { // the project's own, the newest first
    const mine = new Set(app.Q?.branches ?? []), all = [...lib.values()].filter(a => (sounds ? a.kind === "audio" : a.kind !== "audio"));
    const own = all.filter(a => [...mine].some(b => a.branch === b || a.branch.startsWith(b + "/")));
    return (own.length ? own : all).slice(-90).reverse();
  }
  if (!sounds) return (await api("api/assets/find?q=" + encodeURIComponent(words))).ids.slice(0, 90).map(id => lib.get(id)).filter(a => a && a.kind !== "audio");
  const ws = words.toLowerCase().split(/\s+/);
  return [...lib.values()].filter(a => a.kind === "audio").map(a => [a, ws.filter(w => `${a.title} ${a.caption} ${a.tags} ${a.branch}`.toLowerCase().includes(w)).length]).filter(x => x[1]).sort((p, r) => r[1] - p[1]).slice(0, 60).map(x => x[0]);
}
// What could stand in for a clip, many of them: pictures that look like it and that match its
// words (or `words` typed), sounds named like it. Those of the project's branches come first.
// `got` hears the list each time it grows: what looks like it is there at once, the words'
// matches later (their model loads first).
export async function alternatives(c, words = "", got = () => {}) {
  const lib = await library(), m = media(c), sound = m?.kind === "audio" || trackOf(c)?.kind === "audio";
  const said = words.trim() || c.label || lib.get(c.asset)?.caption || lib.get(c.asset)?.title || "";
  if (sound) {
    const ws = said.toLowerCase().split(/[^\p{L}\p{N}]+/u).filter(w => w.length > 2);
    const scored = [...lib.values()].filter(a => a.kind === "audio" && a.id !== c.asset)
      .map(a => [a, ws.filter(w => `${a.title} ${a.caption} ${a.tags} ${a.branch}`.toLowerCase().includes(w)).length]);
    const hit = scored.filter(x => x[1]).sort((p, r) => r[1] - p[1]).map(x => x[0]);
    const out = (hit.length ? hit : scored.map(x => x[0])).slice(0, 80); got(out); return out;
  }
  const ask = q => api("api/assets/find?" + q).then(r => r.ids, () => []);
  let like = [], said2 = [];
  // Taken in turns from the two lists: what looks like it, what its words say.
  const merge = () => {
    const seen = new Set([c.asset]), out = [];
    for (let i = 0; out.length < 96 && (i < like.length || i < said2.length); i++)
      for (const id of [like[i], said2[i]]) if (id != null && !seen.has(id) && lib.get(id) && lib.get(id).kind !== "audio") { seen.add(id); out.push(lib.get(id)); }
    got(out); return out;
  };
  const a = c.asset && !words.trim() ? ask("like=" + c.asset).then(l => { like = l; merge(); }) : null;
  const b = said ? ask("q=" + encodeURIComponent(said)).then(l => { said2 = l; merge(); }) : null;
  await Promise.all([a, b]);
  return merge();
}
// A replacement tried before it is kept: the monitor shows it in the clip's place, a sound plays.
let tryPlayer = null;
export function tryAsset(c, a) {
  tlx.try = a ? { id: c.id, asset: a } : null;
  if (tryPlayer) { tryPlayer.pause(); tryPlayer = null; }
  if (!a) return;
  if (a.kind === "audio") { tryPlayer = new Audio("asset/file/" + a.id); tryPlayer.currentTime = a.start || 0; tryPlayer.volume = Math.min(1, (c.gain ?? 1)); tryPlayer.play().catch(() => {}); return; }
  if (audio.currentTime < c.start || audio.currentTime >= c.end) audio.currentTime = c.start + Math.min(0.6, (c.end - c.start) / 2); // the monitor at the clip
}
export function keepTry() { const t = tlx.try; if (!t) return; replaceAsset(t.id, t.asset); tryAsset(null, null); }
