// The menus of a clip and of a track.
import { keyOf } from "../../ui/actions.svelte.js";
import { app, audio, ax, doSeq, mark, seekTo, ui } from "../core.svelte.js";
import { menu } from "../pop.js";
import { addClip, addTitle, addTrack, canHear, canPaste, change, closeGaps, copyClips, duplicate, freeze, hearClip, inStep, lead, pasteClip, pickAhead, rejoin, removeClip, showClip, replaceFile, setTrack, split, toggleLink } from "./change.js";
import { adrift, beside, choose, clipById, halves, laid, media, picked, rate, runs, soundOf, through, scenesTrack, trackOf } from "./clips.svelte.js";
import { beatsMenu, bus, busOf, kindOf, overMusic, song } from "./music.svelte.js";
import { pick, swap } from "./library.js";
import { MOVED, MOVES, WAYS, wayOf } from "./looks.js";
import { toggleKey } from "./overlay.js";

/* ---- menus ---- */
export function clipMenu(e, c) {
  if (!picked().includes(c.id)) choose(c.id);
  const n = picked().length;
  if (trackOf(c)?.kind === "words") return [
    ["Play from its start", () => { audio.currentTime = c.start; audio.play(); }], "-",
    ["Split here", () => split(c.id), keyOf("clip-split")],
    n > 1 ? ["Make one of them", () => doSeq({ do: "join", ids: picked() })] : ["Join with the next", () => doSeq({ do: "join", ids: [c.id] })],
    c.line && ["Back to the line", () => doSeq({ do: "to-line", ids: picked() })], "-",
    [n > 1 ? `Remove all ${n}` : "Remove", () => removeClip(), keyOf("clip-remove")],
  ];
  const k = trackOf(c)?.kind, scene = trackOf(c)?.id === scenesTrack(), set = f => () => change(c.id, f);
  
  return [
    ["Play from its start", () => { audio.currentTime = c.start; audio.play(); }],
    !c.text && !c.style && ["Swap it", () => swap(c)], "-",
    scene && [`Comes in: ${wayOf(c.into)}`, () => { choose(c.id); ui.join = c.id; }],
    k === "video" && overMusic() && ["On the beat", () => beatsMenu(e), keyOf("on-beats")],
    k === "audio" && song(c.id) && ["Fit it to a length", () => showClip(c.id)],
    scene && cutsOf().length > 1 && ["At every cut here", () => waysMenu(e), keyOf("ways")],
    k === "video" && [`Moves: ${MOVED[c.move ?? "none"]}`, () => menu(e, MOVES.map(m => [MOVED[m], set(x => { x.move = m === "none" ? undefined : m; }), null, (c.move ?? "none") === m]))],
    k === "video" && [c.fit === "contain" ? "Fill the frame" : "Show it whole", set(x => { x.fit = x.fit === "contain" ? undefined : "contain"; })],
    k === "audio" && [c.duck ? "Stay as loud when you speak" : "Go down when you speak", set(x => { x.duck = !x.duck; })],
    k === "audio" && [c.loop ? "Play once" : "Start again at its end", set(x => { x.loop = !x.loop; })],
    k === "video" && !scene && ["A movement point here", () => toggleKey(c), keyOf("clip-key")], "-",
    halves(c).length ? ["Let its sound go", toggleLink, keyOf("link")] : n > 1 && ["Join picture and sound", toggleLink, keyOf("link")],
    !!adrift(c) && ["Move its sound into step", () => inStep(c.id, false)], !!adrift(c) && ["Slip its sound into step", () => inStep(c.id, true)],
    ["Split here", () => split(c.id), keyOf("clip-split")],
    ["A marker on it here", () => mark(Math.max(c.start, Math.min(c.end, audio.currentTime)), { clip: c.id })],
    canHear(c) && ["Add its words to the lines", () => hearClip(c.id)],
    ["Copy", () => copyClips(), keyOf("copy")],
    ["Duplicate", () => duplicate(c.id), keyOf("duplicate")],
    ["Save to the library", () => import("../elements.svelte.js").then(m => m.saveFavorite())],
    runs(c) && [`Speed: ${Math.round(rate(c) * 100)}%`, () => (ui.pace = true), keyOf("speed")],
    media(c)?.kind === "video" && ["Freeze here", () => freeze(c.id), keyOf("freeze")],
    media(c)?.kind === "video" && ["Find the cuts in it", () => (ui.scenes = c.id)],
    (c.asset != null || c.file) && !c.file?.startsWith("elements/") && ["Look at its file", () => import("../files.svelte.js").then(m => m.lookAt(c))],
    canPaste() && ["Paste some of it", () => (ui.some = true), keyOf("paste-some")], "-",
    [n > 1 ? `Remove all ${n}` : "Remove", () => removeClip(), keyOf("clip-remove")],
    ["Remove and close the gap", () => removeClip(picked(), true), keyOf("clip-remove-close")],
  ];
}
// Many cuts at once: the clips picked that have one right before them.
export const cutsOf = () => picked().filter(id => { const c = clipById(id); return c?.track === scenesTrack() && beside(c, "start"); });
export function waysMenu(e = null) {
  const ids = cutsOf(), at = e ?? spotOf(ids[0]); if (!ids.length) return;
  const go = into => () => doSeq({ do: "ways", ids, into: [into].flat() }), T = app.Q.transitions, kinds = [...new Set(T.map(n => n.split("-")[0]))].filter(k => WAYS[k]);
  menu(at, kinds.map(k => { const all = T.filter(n => n.split("-")[0] === k); return [WAYS[k], all.length < 2 ? go(all[0]) : () => menu(at, [["Mixed", go(all)], "-", ...all.map(n => [FROM[n.split("-")[1]], go(n)])])]; }));
}
const FROM = { left: "To the left", right: "To the right", up: "Upwards", down: "Downwards" };
const spotOf = id => { const r = document.querySelector(`[data-id="${id}"]`)?.getBoundingClientRect(); return { type: "contextmenu", clientX: r?.left ?? innerWidth / 2, clientY: r?.top ?? innerHeight / 2 }; };
// A file dropped on a clip with Alt: what it takes its place as.
export const replaceMenu = (c, f) => [
  f.from ? ["From where it is marked", () => replaceFile(c.id, f, { from: f.from })] : ["From its start", () => replaceFile(c.id, f)],
  f.len && ["From there, slower if it is short", () => replaceFile(c.id, f, { from: f.from ?? 0, slow: true })],
  f.sound && soundOf(c) && ["Where it sounds the same", () => replaceFile(c.id, f, { by_sound: true })],
];
export const cutMenu = id => [ // of a cut: the clip that comes after it
  ["Open the cut", () => { ui.cut = id; }, keyOf("open-cut")], "-",
  ["Voice first", () => lead(id, 0.5), keyOf("voice-first")], ["Picture first", () => lead(id, -0.5), keyOf("picture-first")], ["Both at once", () => lead(id, 0)], "-",
  through().has(id) && ["Join them again", () => rejoin([id])], through().size > 1 && ["Join all of these", () => rejoin()],
];
const groupsFor = t => app.Q.seq.tracks.filter(b => b.kind === "bus" || (b.kind === "audio" && b.id !== t.id && !b.to)).map(b => [b.kind === "bus" ? b.name : `With ${b.name}`, () => bus(t.id, b.id)]);
export function laneMenu(e, track, at) {
  const t = app.Q.seq.tracks.find(x => x.id === track), l = laid(track), here = ax(at);
  const gap = l.some(x => x.a > here) && !l.some(x => x.a <= here && x.b > here) ? here : null, spaced = !t.lock && l.some((x, i) => x.a - (l[i - 1]?.b ?? 0) > 0.01);
  if (t.kind === "words") return [
    ["Write a caption here", () => addTitle(at, track, "Caption")], "-",
    [t.off ? "Show it" : "Hide it", () => setTrack(track, { off: !t.off })], [t.lock ? "Unlock it" : "Lock it", () => setTrack(track, { lock: !t.lock })], "-",
    ["One more language", () => doSeq({ do: "captions", another: true })], ["From the words again", () => doSeq({ do: "captions", off: true })],
  ];
  return [
    [t.kind === "audio" ? "Add a sound here" : "Add a picture here", () => pick(t.kind === "audio", a => addClip(track, at, a), { at })],
    t.kind === "video" && ["Add a title here", () => addTitle(at, t.id === scenesTrack() ? undefined : track)],
    !t.lock && ["Pick everything from here on", () => { seekTo(at); choose(null); pickAhead(track); }],
    canPaste() && ["Paste here", () => pasteClip(ax(at)), keyOf("paste")],
    "-", gap != null && ["Close this gap", () => closeGaps(track, gap)], spaced && ["Close all gaps on this track", () => closeGaps(track)],
    "-", [t.off ? (t.kind === "audio" ? "Sound back on" : "Show it") : t.kind === "audio" ? "Silence it" : "Hide it", () => setTrack(track, { off: !t.off })],
    t.kind === "audio" && !busOf(t) && ["In a group", () => menu({ type: "contextmenu", clientX: e.clientX, clientY: e.clientY }, [["A new group", () => bus(track)], ...groupsFor(t)])],
    busOf(t) && [`Out of ${busOf(t).name}`, () => bus(track, undefined, true)],
    [t.lock ? "Unlock it" : "Lock it", () => setTrack(track, { lock: !t.lock })],
    ["One more row of pictures", () => addTrack("video")], ["One more row of sound", () => addTrack("audio")],
  ];
}
