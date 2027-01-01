// The session that runs now, in this app or in a terminal: what it shows, and how to tell it
// something. One at a time, so all of the app looks at the same one.
import { api } from "../lib/api.js";
import { say, fail } from "../shell/shell.svelte.js";
import { recorded } from "./times.js";

class Live {
  v = $state.raw(null); // the session as the engine tells it
  stands = $state.raw({}); // { up, starting, waiting, failed }
  kind = $state(null); // what was last asked for here
  now = $state(Date.now()); // the engine's clock
  levels = $state.raw({}); // dB by input
  heard = $state(0); // when the microphone was last heard
  filmed = $state(null); // the last session OBS Virtual Camera ran in
}
export const L = new Live();

// What the engine notes is mostly on the page already: only what went wrong is said.
const WRONG = /fail|error|\bnot\b|\bno\b|nothing|cannot|could|already/i;
let ahead = 0, got = 0; // the engine's clock against ours, and when the last news came
let wake = null;
const wait = ms => new Promise(r => { wake = r; setTimeout(r, ms); });

export async function look() { L.stands = await api("/app/session"); return L.stands; }
export async function follow() { // for as long as the app is open
  setInterval(() => { if (L.v) L.now = Date.now() + ahead; }, 250);
  for (;;) {
    try {
      if ((await look()).up) {
        const v = await api("/engine/live/view?since=" + (L.v?.rev ?? ""));
        ahead = Date.parse(v.now) - Date.now(); got = Date.now(); L.now = Date.parse(v.now);
        if (v.notice && v.notice !== L.v?.notice && WRONG.test(v.notice)) say(v.notice[0].toUpperCase() + v.notice.slice(1));
        if (v.session !== L.v?.session && loud) tell("meters", { on: true });
        if (v.obs.camera) L.filmed = v.session;
        L.v = v;
        await wait(120);
        continue;
      }
      if (L.v && !over(L.v)) L.v = null;
      else if (L.v) L.v = { ...L.v, gone: true };
    } catch (e) { console.warn("session:", e); if (L.v && !over(L.v)) L.v = null; }
    await wait(L.stands.starting ? 400 : 8000);
  }
}
// A stream that is over sends its last description before its engine rests.
async function settle() {
  if (L.v?.kind !== "live" || !over(L.v) || L.v.gone) return;
  await tell("finalize");
  for (let i = 0; i < 60 && L.v && !L.v.gone; i++) await new Promise(r => setTimeout(r, 250));
}
// A session of this kind, in place of one that never began or is over.
export async function start(kind, more = {}) {
  await settle();
  L.v = null; L.kind = kind; L.stands = { starting: true };
  try { await api("/app/session", { kind, ...more }); } catch (e) { L.stands = { failed: e.message }; }
  wake?.();
}
// A session of this kind if none is there. One of another kind that only waits for a stream, or
// that did not come, gives way; one that is starting is waited for. Asked again at every look:
// it may begin to wait after the page is opened.
let asking = false;
export async function want(kind) {
  const s = L.stands;
  if (asking || L.v || s.up || (L.kind === kind && (s.starting || s.failed))) return;
  asking = true;
  try {
    if (!("up" in s)) await look(); // not known yet
    else if (!s.starting || s.waiting) await start(kind);
  } finally { asking = false; }
}
export const leave = () => start("none").then(() => (L.stands = {}));

export const tell = (cmd, more = {}) => send("/engine/api/command", { cmd, ...more });
// Told, with nothing to wait for but whether it was taken.
export const send = (path, body) => fetch(path, { method: "POST", headers: { "content-type": "application/json", "x-aftercast": "1" }, body: JSON.stringify(body) })
  .then(async r => { if (!r.ok) throw new Error((await r.text()) || r.statusText); }).catch(fail);
export const viewer = (author, text, more = {}) => send("/engine/rehearse/chat", { author, text, role: "viewer", ...more });
export const stamp = () => new Date(Date.now() + ahead).toISOString();
export const by = { by: "tui" };

// Over: YouTube ended it, or OBS stopped the recording it was for.
export const over = v => !!v?.begun && (v.state.ended || (v.kind === "record" && v.state.obs_record === "stopped"));
export const recording = v => ["started", "resumed", "paused"].includes(v?.state.obs_record);
export const paused = v => v?.state.obs_record === "paused";
export const since = t => (t ? Math.max(0, (L.now - Date.parse(t)) / 1000) : 0);
// How long it has been going on: live, or in the file.
export const length = v => v.kind === "record"
  ? (v.rec_s ?? 0) + (recording(v) && !paused(v) ? Math.max(0, L.now - ahead - got) / 1000 : 0)
  : since(v.live_since);
// Where in the video a moment is, or null.
export const at = (v, t) => v.kind === "record" ? recorded(v.anchors.recordings ?? [], t)
  : v.live_since ? Math.max(0, (Date.parse(t) - Date.parse(v.live_since)) / 1000) : null;

// YouTube has it live already: aftercast was closed, or came late.
export const already = v => v.kind === "live" && v.youtube?.life === "live";

export const mic = v => v.obs.audio.find(a => a.kind.includes("input_capture"));
export const overlay = (v, name) => v.overlays.find(o => o.name === name)?.on;

// The meters: on while a page shows them.
let watching = 0, loud = 0;
export function meters() {
  if (++watching === 1 && !loud) {
    tell("meters", { on: true });
    loud = setInterval(async () => {
      if (!L.v || document.hidden) return;
      try { L.levels = await api("/engine/live/levels"); } catch { return; }
      if (!L.v) return; // it ended meanwhile
      const m = mic(L.v);
      if (m && !m.muted && (L.levels[m.name] ?? -99) > -50) L.heard = Date.now();
      take(m ? L.levels[m.name] ?? -60 : -60);
    }, 120);
  }
  // A page that takes over from this one keeps them on.
  return () => { watching--; setTimeout(() => {
    if (watching || !loud) return;
    clearInterval(loud); loud = 0;
    if (L.v && !L.v.gone) tell("meters", { on: false });
  }, 500); };
}
// How loud the voice was, second by second of the recording, for its picture.
// ponytail: only what was heard while a page was open; read the file if gaps ever matter.
export const voice = { of: "", s: [] };
function take(db) {
  const v = L.v;
  if (v?.kind !== "record" || !recording(v) || paused(v)) return;
  if (voice.of !== v.session) { voice.of = v.session; voice.s = []; }
  const i = Math.floor(length(v));
  voice.s[i] = Math.max(voice.s[i] ?? 0, Math.min(1, Math.max(0, (db + 55) / 50)));
}

// Pictures of the scenes. OBS draws one at a time, so the page opened last says which.
export const pics = $state({});
const asked = [];
export function watch(scene) {
  asked.push(scene);
  if (asked.length === 1) draw();
  return () => asked.splice(asked.indexOf(scene), 1);
}
// The scenes one after another, for a page with a small picture of each: those that miss first,
// then one now and then, as OBS makes one picture at a time, also for the big one.
export function turns(scenes) {
  let i = 0, last = 0;
  const tried = {};
  return () => {
    const all = scenes(), none = all.find(s => !pics[s] && (tried[s] ?? 0) < 3);
    if (none) { tried[none] = (tried[none] ?? 0) + 1; return none; }
    if (Date.now() - last < 2500 || !all.length) return null;
    last = Date.now();
    return all[i++ % all.length];
  };
}
async function draw() {
  while (asked.length) {
    let want = null;
    for (let i = asked.length; i-- && !want;) want = asked[i]();
    const [scene, clear] = [want].flat(); // [name, true]: what is see-through stays so
    if (scene && !document.hidden && L.v && !L.v.gone) {
      try { const r = await fetch("/engine/live/shot?scene=" + encodeURIComponent(scene) + (clear ? "&clear=true" : "")); const p = r.ok && (await r.text()); if (p) pics[scene] = p; } catch { /* the next one */ }
    }
    await new Promise(r => setTimeout(r, 300));
  }
}
