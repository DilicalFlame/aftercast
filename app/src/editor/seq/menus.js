// The menus and the keys of a clip.
import { app, audio, ax, ui } from "../core.svelte.js";
import { menu } from "../pop.js";
import { addClip, addTitle, addTrack, canHear, canPaste, change, copyClips, duplicate, hearClip, pasteClip, removeClip, reverseClip, setTrack, split } from "./change.js";
import { choose, clipById, media, picked, scenesTrack, tlx, trackOf } from "./clips.svelte.js";
import { pick, swap } from "./library.js";
import { MOVED, MOVES, wayOf } from "./looks.js";
import { toggleKey } from "./overlay.js";

/* ---- menus ---- */
export function clipMenu(e, c) {
  if (!picked().includes(c.id)) choose(c.id);
  const n = picked().length;
  const k = trackOf(c)?.kind, scene = trackOf(c)?.id === scenesTrack(), set = f => () => change(c.id, f);
  
  return [
    ["Play from its start", () => { audio.currentTime = c.start; audio.play(); }],
    !c.text && !c.style && ["Swap it", () => swap(c)], "-",
    scene && [`Comes in: ${wayOf(c.into)}`, () => { choose(c.id); ui.join = c.id; }],
    k === "video" && [`Moves: ${MOVED[c.move ?? "none"]}`, () => menu(e, MOVES.map(m => [MOVED[m], set(x => { x.move = m === "none" ? undefined : m; }), null, (c.move ?? "none") === m]))],
    k === "video" && [c.fit === "contain" ? "Fill the frame" : "Show it whole", set(x => { x.fit = x.fit === "contain" ? undefined : "contain"; })],
    k === "audio" && [c.duck ? "Stay as loud when you speak" : "Go down when you speak", set(x => { x.duck = !x.duck; })],
    k === "audio" && [c.loop ? "Play once" : "Start again at its end", set(x => { x.loop = !x.loop; })],
    k === "video" && !scene && ["A movement point here", () => toggleKey(c), "G"], "-",
    ["Split here", () => split(c.id), "B"],
    canHear(c) && ["Add its words to the lines", () => hearClip(c.id)],
    ["Copy", () => copyClips(), "Ctrl C"],
    ["Duplicate", () => duplicate(c.id)],
    ["Save to the library", () => import("../elements.svelte.js").then(m => m.saveFavorite())],
    ["video", "audio"].includes(media(c)?.kind) && [c.unreversed ? "Play it forwards" : "Play it backwards", () => reverseClip(c.id)], "-",
    [n > 1 ? `Remove all ${n}` : "Remove", () => removeClip(), "Del"],
    ["Remove and close the gap", () => removeClip(picked(), true), "Shift Del"],
  ];
}
export function laneMenu(e, track, at) {
  const t = app.Q.seq.tracks.find(x => x.id === track);
  return [
    [t.kind === "audio" ? "Add a sound here" : "Add a picture here", () => pick(t.kind === "audio", a => addClip(track, at, a), { at })],
    t.kind === "video" && ["Add a title here", () => addTitle(at, t.id === scenesTrack() ? undefined : track)],
    canPaste() && ["Paste here", () => pasteClip(ax(at)), "Ctrl V"],
    "-", [t.off ? (t.kind === "audio" ? "Sound back on" : "Show it") : t.kind === "audio" ? "Silence it" : "Hide it", () => setTrack(track, { off: !t.off })],
    [t.lock ? "Unlock it" : "Lock it", () => setTrack(track, { lock: !t.lock })],
    ["One more row of pictures", () => addTrack("video")], ["One more row of sound", () => addTrack("audio")],
  ];
}
export function clipKey(e) { // the keys for the clip in hand; true when one was used
  const k = e.key.toLowerCase();
  if (!picked().length) return false;
  if (k === "delete" || k === "backspace") removeClip(picked(), e.shiftKey);
  else if (k === "b") split();
  else if (k === "g" && clipById(tlx.clip)) toggleKey(clipById(tlx.clip));
  else if (k === "escape") { tlx.clip = null; tlx.sel = []; }
  else return false;
  return true;
}
