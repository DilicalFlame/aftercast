// The state every part of the page reads, what the page says to its owner, and the one way to
// the server.
import { timecode } from "../../lib/time.js";
import { SvelteSet } from "svelte/reactivity";
import { audio } from "../player.js";

export const q = (s, el = document) => el.querySelector(s);
export const qa = (s, el = document) => [...el.querySelectorAll(s)];
export const esc = s => String(s).replace(/[&<>"]/g, c => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" }[c]));
export const clock = (t, d = 1) => { t = +Math.max(0, t).toFixed(d); const m = Math.floor(t / 60); return m + ":" + (t % 60).toFixed(d).padStart(d ? 3 + d : 2, "0"); };
export const secs = t => (t >= 60 ? clock(t, 0) : t.toFixed(1) + " s");
// A moment of the video as the owner wants times: seconds, or frames too.
export const fps = () => app.Q?.seq.fps || 30;
export const timeOf = (t, d = 1) => (app.S?.timecode ? timecode(t, fps()) : clock(t, d));
/* ---- the letters of the lines: kept on this computer ---- */
export const FONTS = [ // Hindi typefaces: the name, then its files and their weights
  ["Anek Devanagari", {}], // the app's own
  ["Mukta", { "Mukta-Regular": 400, "Mukta-SemiBold": 600 }],
  ["Hind", { "Hind-Regular": 400, "Hind-SemiBold": 600 }],
  ["Noto Sans Devanagari", { NotoSansDevanagari: "100 900" }],
  ["Tiro Devanagari Hindi", { "TiroDevanagariHindi-Regular": 400 }],
  ["Nirmala UI", {}], // the one Windows has
];
for (const [name, files] of FONTS) for (const [file, weight] of Object.entries(files)) // fetched when first drawn
  document.fonts.add(new FontFace(name, `url(font/${file}.woff2)`, { weight: String(weight), unicodeRange: "U+0900-097F, U+1CD0-1CFF, U+200C-200D, U+25CC, U+A8E0-A8FF" }));
export const LETTERS = { font: "Anek Devanagari", size: 17 };
export const letters = $state({ ...LETTERS });
try { Object.assign(letters, JSON.parse(localStorage.getItem("letters"))); } catch {}
export function setLetters(change) {
  Object.assign(letters, change); localStorage.setItem("letters", JSON.stringify(letters));
  const s = document.documentElement.style;
  s.setProperty("--hindi", JSON.stringify(letters.font)); s.setProperty("--script-size", letters.size + "px");
}
export const C = {}; // the theme's colours, for the canvases
export function paintLook() {
  for (const k of ["ink", "page", "panel", "raised", "hover", "line", "text", "dim", "faint", "marigold", "marigold-text", "red", "sky", "sky-text", "moss-text", "ui", "accent", "blue", "amber", "violet", "teal", "green", "bg", "sans", "mono"])
    C[k] = getComputedStyle(document.documentElement).getPropertyValue("--" + k).trim();
  nr.rev++;
}
new MutationObserver(paintLook).observe(document.documentElement, { attributeFilter: ["data-theme"] });
/* ---- state ---- */
// What the server sent, each replaced whole when it changes: project, settings, assistant,
// projects, job.
class Store {
  P = $state.raw(null); S = $state.raw(null); A = $state.raw(null);
  V = $state.raw(null); // the videos cut from the recording
  Prompts = $state.raw([]); // the prompts kept for Claude
  Pub = $state.raw(null); // what the stream shows on YouTube: chapters, description
  Q = $state.raw(null); // the timeline over the edit, the storyboard, what each clip plays
  job = $state.raw(null); claude = $state.raw(null); // the work that runs, and Claude's beside it
  toast = $state.raw(null);
}
export const app = new Store();
export const ui = $state({
  view: "edit", sel: 0, original: false, rate: 1, pick: null, half: null, loop: false, review: 0, spell: -1, checking: false, fixed: false, // fixed: the words already put right are listed
  folder: null, draft: "", pasted: [], fresh: false, steps: -1, noScope: false, // the open project; the talk with Claude
  playing: false,
  pace: false, // the box for how fast a clip plays
  viewer: null, // the file looked at over the picture: { f, from, to, at, front }; front: the keys are its own
  fitting: null, // four marks are set: what is to give way is asked
  reading: "", // the file that is to be read in another way
  scenes: "", // the clip whose cuts are looked for
  missing: false, // files of the timeline are not where they were
  some: false, // the list of what to paste of a copied clip
  going: false, // the time under the picture is typed
  note: "", // the marker whose words are written
  pen: null, // the points of an outline being drawn on the canvas, with how: { points, smooth }
  shuttle: 0, // below 0: playing backwards, at that speed
  video: null, // the video open in Videos
  safe: localStorage.getItem("safe") !== "off", // what a phone's app leaves free is shown over an upright video
  board: true, // Videos shows all of them on the board, not one
  film: new URLSearchParams(location.search).get("t") ?? "full", // the video open in Edit, "full" for the whole
  model: "sonnet", // which Claude is asked: Sonnet whenever the page opens
  scrub: false, // the small copy of the picture, for looking through it fast, is there
  pic: "", // the picture to look at: "" not asked yet, ok, making (its copy), none (sound only)
  moving: false, // the picture in hand is moved about on the canvas
  cut: "", // the clip after the cut that is opened, large
  finding: false, // the box that finds words in all of the project
  recording: false, // your voice is to be recorded to the video
  strip: "", // the strip of the mixer whose sound is shown at the right
  mixer: false, // the mixer, in the timeline's place
  join: "", // the clip whose way in is being chosen
  without: false, // the recording is not where it was, and is edited without it
  swap: null, // a picture or a sound is being chosen: { clip, sounds, done, first, at }
  rev: 0, // goes up when the sound's shape was read again
  exported: "", // the kind of the export that has just ended
  compare: false, // what Check found is shown close up
  carry: false, // Videos goes on playing from where Edit was
  rewrite: 0, // the line being written again by hand
});
export const unfolded = new SvelteSet(); // cut runs shown line by line, by their first line
export const skipped = new SvelteSet(); // finds of Review passed over
// What nothing draws from: `rev` grows whenever what the waveforms show has changed.
export const nr = { rev: 0, span: null, scrolled: 0, peaks: null, sound: "", plays: "", playing: null, pointer: { clientX: 0, clientY: 0 }, wave: null, picked: () => [] }; // picked: the clips in hand; wave: the voice's band on the timeline, {top, bottom} in pixels
export const tl = { start: 0, span: 30, hold: 0, set: false }; // seconds of the waveform's axis; hold: no page turns before this
audio.onchange = () => (ui.playing = !audio.paused);
export const KIND = {
  mark: ["Your marks", "green", "mark"], retake: ["Said twice", "amber", "said twice"], false_start: ["False starts", "violet", "false start"],
  cue: ["Cue words", "teal", "cue"], mumble: ["Mumbled", "teal", "mumble"], slow: ["Said slowly", "dim", "slow"], filler: ["Fillers", "amber", "filler"],
};
setLetters({}); paintLook();
// `body`: what is asked, or a file as it is.
export async function api(path, body) {
  const r = await fetch(path, body === undefined ? {} : {
    method: "POST", headers: { "content-type": "application/json", "x-aftercast": "1" }, body: body instanceof Blob ? body : JSON.stringify(body),
  });
  if (!r.ok) throw new Error((await r.text()) || r.statusText);
  return r.json();
}
let toastTimer;
export function toast(html, bad, ms = bad ? 9000 : 3000) {
  app.toast = { html, bad }; clearTimeout(toastTimer); toastTimer = setTimeout(() => (app.toast = null), ms);
}
export const fail = e => toast(esc(e.message || e), true);
