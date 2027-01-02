// What each action does in the Video part of the editor, and where the page is: the keys, the
// menus and Ctrl K all come here (`actions.toml` has their names).
import { tick } from "svelte";
import { can, placed } from "../ui/actions.svelte.js";
import { fillScreen } from "../ui/Full.svelte";
import { app, audio, ax, cutLines, holdK, jog, lineAt, mark, openPanel, panelShown, pickDo, pickOn, play, q, reveal, reviewDo, scriptRows, seekTo, select, setHalf, setMode, setPick, show, shuttle, stepBack, stepFrame, toEdge, toggle, total, ui, un, view, zoom } from "./core.svelte.js";
import { put as putFile } from "./files.svelte.js";
import { closePop } from "./pop.js";
import { beatsMenu, overMusic } from "./seq/music.svelte.js";
import { unpoint, cutsOf, waysMenu, freeze, media, rejoin, runs, through, addClip, addTitle, addTrack, canPaste, choose, closeGaps, laid, pickAhead, toMarker, toggleLink, lead, soundOf, halves, byTime, scenesTrack, slip, trimHere, clipById, copyClips, copyPart, duplicate, group, order, pasteClip, pick, picked, removeClip, magnet, soundOnly, split, swap, tlx, toggleKey } from "./seq.svelte.js";

// Where the page is, the closest first. A stretch chosen comes before a clip in hand.
placed(() => {
  if (ui.view === "motion") return ["motion"];
  if (ui.view === "videos") return ["shorts"];
  if (ui.view !== "edit" || !app.P?.ready) return ["elsewhere"];
  return [ui.cut && "cut", ui.viewer?.front && !ui.cut && "viewer", pickOn() && "pick", !pickOn() && picked().length && "clip", panelShown("review") && "check", panelShown("words") && "words", "video"].filter(Boolean);
});

const now = () => audio.currentTime;
const by = d => seekTo(un(Math.max(0, Math.min(total(), ax(now()) + d))));
const here = () => app.P.chunks[(ui.sel || lineAt(now())) - 1];
function line(d) {
  const P = app.P, shown = new Set(scriptRows(P).filter(r => r.c).map(r => r.c.n)), list = P.chunks.filter(c => shown.has(c.n));
  const i = list.findIndex(c => c.n === (ui.sel || lineAt(now()))), c = list[Math.max(0, Math.min(list.length - 1, i + d))];
  if (c) { select(c.n, true); reveal(c.n); }
}
function look(d) { // through what Check found
  const P = app.P; if (!P.items.length) return;
  openPanel("review"); ui.compare = true; ui.review = Math.max(0, Math.min(P.items.length - 1, ui.review + d)); reviewDo("show", P.items[ui.review]);
  tick().then(() => q("aside .at")?.scrollIntoView({ block: "nearest" }));
}
const found = what => { const it = app.P.items[ui.review]; reviewDo(what === "play" ? "play" : it?.kind === "mark" ? "show" : what === "keep" ? "skip" : it?.kind === "slow" ? "split" : "cut", it); };
const unpicked = () => !String(getSelection()); // words chosen in the page are copied as words
// The clip after the cut nearest to the playhead, on the track in hand or that of the pictures.
function cutAt() {
  const l = laid(clip()?.track ?? scenesTrack()), t = ax(now());
  return l.filter((x, i) => i && Math.abs(x.a - l[i - 1].b) < 0.05).sort((p, r) => Math.abs(p.a - t) - Math.abs(r.a - t))[0]?.c.id ?? "";
}
const heardAt = () => { const id = cutAt(), c = id && clipById(id); return c && soundOf(c) ? id : ""; }; // that cut, when the clip after it has a sound
const clip = () => clipById(tlx.clip), hand = () => !pickOn() && picked().length > 0;
const free = sound => app.Q?.seq.tracks.filter(t => t.kind === (sound ? "audio" : "video") && !t.lock && t.id !== "a1") ?? [];
const put = sound => () => pick(sound, a => { const t = sound ? free(true).at(-1) : free(false).at(-1); if (t) addClip(t.id, now(), a); });

export const parts = { // the parts of the editor, from each of them
  "open-prepare": [() => show("prepare"), () => ui.view !== "prepare"], "open-video": [() => show("edit"), () => app.P?.ready && ui.view !== "edit"],
  "open-shorts": [() => show("videos"), () => app.P?.ready && app.P.videos && ui.view !== "videos"], "open-motion": [() => show("motion"), () => ui.view !== "motion"],
  export: [() => { show("edit"); openPanel("export"); }, () => app.P?.ready],
};
can("video", {
  play: toggle, "play-toggle": holdK, faster: e => jog(1, e) || shuttle(1), backwards: e => jog(-1, e) || shuttle(-1), "type-time": () => (ui.going = true), "frame-back": () => stepFrame(-1), "frame-on": () => stepFrame(1),
  "second-back": () => by(-1), "second-on": () => by(1), "five-back": () => by(-5), "five-on": () => by(5),
  "edge-back": () => toEdge(-1), "edge-on": () => toEdge(1), "line-back": () => line(-1), "line-on": () => line(1), "to-start": () => seekTo(un(0)), "to-end": () => seekTo(un(total())),
  "fill-screen": [fillScreen, () => !soundOnly()],
  "play-line": [() => { const c = app.P.chunks[ui.sel - 1]; if (c) seekTo(c.s); play(); }, e => !e?.target?.closest?.("button")], // Enter still presses a button
  original: () => setMode(!ui.original), mark: () => mark(),
  "from-here": () => setHalf(0), "to-here": () => setHalf(1), lift: [() => pickDo("lift"), pickOn], extract: [() => pickDo("extract"), pickOn], "marks-forget": [() => setPick(null), () => ui.pick || ui.half],
  "marker-on": [() => toMarker(1), () => byTime().length], "marker-back": [() => toMarker(-1), () => byTime().length], "marker-note": [() => { const t = ax(now()), x = byTime().sort((a, b) => Math.abs(a.at - t) - Math.abs(b.at - t))[0]; ui.note = x.m.id; }, () => byTime().length], markers: () => openPanel("markers"),
  link: [toggleLink, () => hand() && clip() && (halves(clip()).length || picked().length > 1)], "voice-first": [() => lead(heardAt(), 0.5), () => heardAt()], "picture-first": [() => lead(heardAt(), -0.5), () => heardAt()],
  speed: [() => (ui.pace = true), () => hand() && picked().some(id => runs(clipById(id)))], freeze: [() => freeze(clip().id), () => hand() && clip() && clip().track && media(clip())?.kind === "video"], rejoin: [() => rejoin(), () => through().size],
  "put-in": [() => putFile(true), () => ui.viewer], "put-over": [() => putFile(false), () => ui.viewer],
  "paste-some": [() => (ui.some = true), () => hand() && canPaste()],
  "pick-ahead": [() => pickAhead(), () => app.Q?.seq.clips.length], "pick-ahead-all": [() => pickAhead(true), () => app.Q?.seq.clips.length],
  "line-cut": [() => { const c = here(); cutLines(c.n, c.n, c.cut); }, () => here() && !here().noise], "line-write": [() => { const n = here().n; ui.sel = n; ui.rewrite = n; }, here],
  "pick-cut": [() => pickDo("cut"), pickOn], "pick-mute": [() => pickDo("mute"), pickOn], "pick-preview": [() => pickDo("preview"), pickOn], "pick-loop": [() => pickDo("loop"), pickOn], "pick-zoom": [() => pickDo("zoom"), pickOn],
  "trim-start": [() => trimHere(true), () => !pickOn()], "trim-end": [() => trimHere(false), () => !pickOn()], "slip-back": [() => slip(-1), () => hand() && clip()], "slip-on": [() => slip(1), () => hand() && clip()],
  "open-cut": [() => { ui.cut = cutAt(); }, () => cutAt()], "close-gaps": [() => closeGaps(clip().track), () => hand() && clip()],
  "let-go": () => { if (hand()) choose(null); else pickDo("clear"); closePop(); },
  "on-beats": [() => beatsMenu(), () => hand() && overMusic()],
  "record-voice": () => (ui.recording = true),
  ways: [() => waysMenu(), () => hand() && cutsOf().length], "clip-split": [() => split(), hand], "clip-remove": [() => unpoint() || removeClip(picked(), tlx.tight), hand], "clip-remove-close": [() => removeClip(picked(), true), hand], "clip-key": [() => toggleKey(clip()), () => hand() && clip()],
  copy: [() => (pickOn() ? copyPart() : copyClips()), () => unpicked() && (pickOn() || hand())], paste: [() => pasteClip(), canPaste], duplicate: [() => duplicate(), hand],
  group: [() => group(true), () => hand() && picked().length > 1], ungroup: [() => group(false), () => hand() && picked().some(id => clipById(id)?.group)],
  swap: [() => swap(clip()), () => hand() && clip() && !clip().text && !clip().style], front: [() => order(true), hand], back: [() => order(false), hand],
  title: () => addTitle(), picture: [put(false), () => free(false).length], sound: [put(true), () => free(true).length], "track-video": () => addTrack("video"), "track-sound": () => addTrack("audio"),
  snap: magnet, mixer: () => (ui.mixer = !ui.mixer), closer: () => zoom(0.5), further: () => zoom(2), "see-all": () => view(0, Infinity),
  undo: () => stepBack(false), redo: () => stepBack(true),
  "check-next": [() => look(1), () => app.P.items.length], "check-back": [() => look(-1), () => app.P.items.length], "check-cut": [() => found("cut"), () => app.P.items.length], "check-keep": [() => found("keep"), () => app.P.items.length], "check-play": [() => found("play"), () => app.P.items.length],
  steps: () => openPanel("history"), "find-words": () => { openPanel("words"); ui.finding = true; },
  ...parts,
});
