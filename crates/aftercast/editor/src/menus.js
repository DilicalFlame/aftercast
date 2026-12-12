// The menus and boxes over the page, and the keys: what can be done with the thing under the
// pointer or at the playhead.
import { mount, unmount, flushSync, tick } from "svelte";
import { shuttle, stepFrame, toEdge,
  openPanel, panelShown,
  app, ui, nr, unfolded, audio, q, esc, api, fail, toast, change, stepBack, start, stop, show,
  overlap, inside, lineAt, total, ax, un, view, zoom, showTime, select, reveal, cutLines, scriptRows,
  typingIn, letGo, askAbout, apply, loadSeq, videoFrom, reviewDo, mark, setPick, pickOn, pickDo, seekTo, play, playSpan, toggle, setMode, openProject,
} from "./core.svelte.js";
import { float, pop, menu, closePop } from "./pop.js";
import { wavePoint } from "./wave.js";
import { group, clipCtrl, clipKey, copyPart, pasteClip, canPaste } from "./seq.svelte.js";
import Palette from "./Palette.svelte";
import { lib } from "./library.js";
import Look from "./Look.svelte";
import NewProject from "./NewProject.svelte";

const mountPop = (Part, props, cls, where) =>
  float("", cls, where, el => { const part = mount(Part, { target: el, props }); flushSync(); return () => unmount(part); });

export async function palette(pick = false) { // pick: only to choose the series the list shows
  try { app.H = await api("/api/projects"); } catch (e) { return fail(e); }
  mountPop(Palette, { pick }, "palette", box => [(innerWidth - box.offsetWidth) / 2, 76]);
  q("#palq").focus();
}
export function lookBox() {
  const r = q("#look").getBoundingClientRect();
  mountPop(Look, {}, "look", el => [r.right - el.offsetWidth, r.bottom + 8]);
}
async function newBox(series) { // from inside a project: the form in a box under the button; its series is the open project's unless one is given
  const r = q("#newhere").getBoundingClientRect();
  try { app.H = await api("/api/projects"); } catch (e) { return fail(e); }
  const pick = series ?? app.H.projects.find(p => p.name === app.P.name)?.series;
  const el = mountPop(NewProject, { pick, boxed: true }, "form", () => [r.left, r.bottom + 8]);
  el.addEventListener("keydown", e => { if (e.key === "Escape") closePop(); });
  q("#ntitle", el).focus();
}
export function newProject(series) { // wherever the page is
  if (app.P?.open !== false) return newBox(series);
  if (series) ui.series = series;
  ui.adding = true; tick().then(() => q("#newform #ntitle")?.focus());
}

export function hearItems([a, b]) { // a stretch heard again: as set up, or by another model for this once
  const S = app.S, go = (model, online) => () => start("/api/hear", { range: [a, b], ...(model ? { model, online } : {}) });
  const where = on => (on ? "Groq" : "this computer");
  const others = [...S.models.map(m => [m, false]), ...(S.keys.length ? S.online_models.map(m => [m, true]) : [])].filter(([m, on]) => !(m === S.model && on === S.online));
  return [[`As set up: ${S.model}, ${where(S.online)}`, go()], "-", ...others.map(([m, on]) => [`${m}, ${where(on)}`, go(m, on)])];
}
export function pausePop(btn) {
  const P = app.P, gap = btn.dataset.gap.split(",").map(Number), max = P.pauses.max_s ?? 0.6, speed = P.pauses.speed ?? 4;
  const own = P.pauses.own.find(o => o.at >= gap[0] && o.at < gap[1]);
  const cur = !own ? "rest" : own.max_s == null ? "keep" : own.speed ? "fast" : own.max_s === 0 ? "drop" : "short";
  const row = (v, text) => `<button data-v="${v}" aria-current="${v === cur}">${text}</button>`;
  pop(btn, row("rest", "Like the rest") + row("keep", "Keep as recorded") + row("short", "Shorten to " + max + " s") + row("fast", "Speed up " + speed + "x") + row("drop", "Remove"), v => {
    change("/api/pause", { gap, clear: v === "rest", max_s: v === "keep" ? null : v === "drop" ? 0 : max, speed: v === "fast" ? speed : null });
  });
}

/* ---- spelling ---- */
export function spellDo(what, f, to) {
  if (what === "check") {
    if (ui.checking) return;
    ui.checking = true;
    return change("/api/spell/check", {}).finally(() => (ui.checking = false));
  }
  if (what === "unskip") return change("/api/spell", { unskip: true });
  if (!f) return;
  ui.spell = f.id;
  if (what === "fix") return change("/api/spell", { s: f.s, to });
  if (what === "back") return change("/api/spell", { s: f.s });
  if (what === "skip") return change("/api/spell", { skip: f.word });
  const c = app.P.chunks[f.n - 1];
  select(f.n); reveal(f.n, true); spellAt(f);
  if (what === "play") playSpan(c.s, c.e); else seekTo(f.s);
}
function spellAt(f) { ui.spell = f.id; tick().then(() => q(".card.at")?.scrollIntoView({ block: "nearest" })); } // the word in the lines and its card, shown as the one at hand
export function spellPop(w, f) { // a word with a squiggle: what it may be, or right as it is
  if (!f) return;
  const r = w.getBoundingClientRect(), fixes = f.fixes.filter(x => x !== f.to);
  const el = float(`${fixes.map(x => `<button data-fix="${esc(x)}"><span>${esc(x)}</span>${x === f.full ? "<kbd>whole recording</kbd>" : ""}</button>`).join("")}
    <input type="text" placeholder="Something else" aria-label="Another correction" value="${esc(f.to || "")}"><hr>
    ${f.to ? `<button data-do="back"><span>Put back ${esc(f.word)}</span></button>` : `<button data-do="skip"><span>Skip ${esc(f.word)}</span></button>`}`,
    "menu spell", el => [r.left, r.bottom + el.offsetHeight + 8 > innerHeight ? r.top - el.offsetHeight - 6 : r.bottom + 6]);
  el.addEventListener("click", e => { const b = e.target.closest("button"); if (b) { closePop(); b.dataset.fix ? spellDo("fix", f, b.dataset.fix) : spellDo(b.dataset.do, f); } });
  el.addEventListener("keydown", e => {
    if (e.key === "Escape") return closePop();
    if (e.key !== "Enter" || !e.target.matches("input")) return;
    const to = e.target.value.trim(); closePop();
    if (to) change("/api/spell", { s: f.s, to });
  });
  spellAt(f);
}

/* ---- right click: what can be done with the thing under the pointer ---- */
function pickMenu() {
  return [["Play", () => pickDo("play"), "Space"], ["Loop", () => pickDo("loop"), "L"], ["Hear the join", () => pickDo("preview"), "V"], "-",
    ["Copy", copyPart, "Ctrl C"], canPaste() && ["Paste at the playhead", () => pasteClip(), "Ctrl V"], ["Cut", () => pickDo("cut"), "Del"], ["Silence", () => pickDo("mute"), "Q"], overlap(...ui.pick, app.P.removed) >= 0.05 && ["Restore", () => pickDo("restore")], "-",
    ["Hear it again", () => menu(nr.pointer, hearItems(ui.pick))], app.A?.claude && ["Ask Claude about it", () => askAbout(...ui.pick)],
    ["Make a video of it", () => videoFrom(...ui.pick)], "-",
    ["Zoom to it", () => pickDo("zoom"), "E"], ["Clear", () => pickDo("clear"), "Esc"]];
}
function inputMenu(el) {
  const some = el.selectionStart !== el.selectionEnd && el.type !== "password", run = c => { el.focus(); document.execCommand(c); };
  const paste = text => {
    el.focus();
    if (el.type === "number") el.value = text.trim(); else el.setRangeText(text, el.selectionStart, el.selectionEnd, "end");
    for (const type of ["input", "change"]) el.dispatchEvent(new Event(type, { bubbles: true }));
  };
  return [some && ["Cut", () => run("cut"), "Ctrl X"], some && ["Copy", () => run("copy"), "Ctrl C"],
    ["Paste", () => navigator.clipboard.readText().then(paste, fail), "Ctrl V"], ["Select all", () => { el.focus(); el.select(); }, "Ctrl A"]];
}
export function menuFor(e) {
  const P = app.P, t = e.target, copy = text => navigator.clipboard.writeText(text).then(() => toast("Copied."), fail);
  if (t.matches("input[type=text], input[type=password], input[type=number], textarea")) return inputMenu(t);
  if (t.closest("#pill")) return [["Stop", stop]];
  if (t.closest("#library")) return lib.menu?.(t) ?? null;
  const proj = t.closest("[data-open]");
  if (proj) {
    const name = proj.dataset.open, gone = () => api("/api/projects/delete", { name }).then(h => { app.H = h; toast("Deleted."); }, fail);
    return [["Open", () => openProject(name)], "-", ["Delete", () => menu(nr.pointer, [[`Delete ${name} and all its files${app.H.projects.find(p => p.name === name)?.stream ? ", the recording too" : ""}`, gone], ["Keep it", () => {}]])]];
  }
  if (!P?.ready || ui.view !== "edit") return null;
  if (t.closest("#export")) return [["Export", () => start("/api/export")], P.out.exists && ["Play the exported file", () => open("/media/out")], ["Copy its path", () => copy(P.out.path)]];
  const gap = t.closest("[data-gap]"); if (gap) { pausePop(gap); return null; }
  const range = (a, b, kind, why) => change("/api/cut", { ranges: [[a, b]], kind, why });
  const from = s => () => { seekTo(s); play(); };
  const line = t.closest(".line"), run = t.closest(".run"), card = t.closest(".card[data-i]"), row = t.closest(".item");
  if (line) {
    const c = P.chunks[+line.dataset.n - 1], w = t.closest(".w"), s = w ? +w.dataset.s : c.s, e2 = w ? +w.dataset.e : c.e;
    if (w && "pk" in w.dataset) return pickMenu();
    select(c.n);
    if (c.cut) return [["Play this line", () => playSpan(c.s, c.e, { raw: true })], ["Restore the line", () => cutLines(c.n, c.n, true), "X"], "-", ["Copy the text", () => copy(c.t)]];
    const inner = w && c.w.length > 1 && s > c.s + 0.01;
    return [["Play from here", from(s)], ["Play this line", () => playSpan(c.s, c.e)], "-",
      ["Rewrite the line", () => (ui.rewrite = c.n), "F2"],
      ["Cut the line", () => cutLines(c.n, c.n, false), "X"],
      w && c.w.length > 1 && ["Cut this word", () => range(s, e2, "cut", "cut")],
      inner && ["Cut the line up to here", () => range(c.s, s, "cut", "false start")],
      inner && ["Cut the line from here on", () => range(s, c.e, "cut", "cut")],
      w && ["Silence this word", () => range(s, e2, "mute", "silence")], "-",
      ["Select the line", () => { setPick(c.s, c.e); showTime(c.s); }],
      ["Split at its short pauses", () => start("/api/split", { chunk: c.n })],
      ["Hear this line again", () => menu(nr.pointer, hearItems([c.s, c.e]))],
      app.A?.claude && ["Ask Claude about this line", () => askAbout(c.s, c.e)],
      ["Make a video of this line", () => videoFrom(c.s, c.e)],
      ["Mark here", () => mark(s), "M"], "-",
      ["Copy the text", () => copy(c.t)]];
  }
  if (run) {
    const a = +run.dataset.first, b = +run.dataset.last;
    return [["Restore", () => cutLines(a, b, true)], [unfolded.has(a) ? "Fold" : "Unfold", () => (unfolded.has(a) ? unfolded.delete(a) : unfolded.add(a))]];
  }
  if (card) {
    const it = P.items[(ui.review = +card.dataset.i)], go = what => () => reviewDo(what, it);
    return [["Play", go("play"), "P"], ...(it.kind === "mark" ? [["Remove", go("remove")]] : [["Skip", go("skip"), "S"], it.kind === "slow" ? ["Split", go("split"), "C"] : ["Cut", go("cut"), "C"]]), "-", ["Show in the transcript", go("show")]];
  }
  if (row?.querySelector("[data-undo]")) {
    const id = +row.querySelector("[data-undo]").dataset.undo, seek = +row.querySelector("[data-seek]").dataset.seek;
    return [["Undo this", () => change("/api/undo", { id })], ["Go to it", () => { seekTo(seek); reveal(lineAt(seek) || 1, true); }]];
  }
  if (t.id === "overview") {
    const r = t.getBoundingClientRect(), s = ((e.clientX - r.left) / r.width) * P.duration;
    return [["Play from here", from(s)], ["Mark here", () => mark(s), "M"], "-", ["Show all of it below", () => view(0, Infinity), "0"]];
  }
  if (t.id === "detail") {
    const p = wavePoint(e), s = p.s;
    if (pickOn() && s >= ui.pick[0] && s <= ui.pick[1]) return pickMenu();
    const n = lineAt(s), c = P.chunks[n - 1], on = c && s < c.e;
    const gone = ui.original && P.removed.find(r => s >= r[0] && s < r[1]), quiet = P.ops.find(o => o.mute && inside(s, o.ranges));
    return [["Play from here", from(s)],
      [on ? "Select the line" : "Select the pause", () => (on ? setPick(c.s, c.e) : setPick(c ? c.e : 0, P.chunks[n] ? P.chunks[n].s : P.duration))],
      ["Mark here", () => mark(s), "M"],
      gone && ["Restore this cut", () => range(gone[0], gone[1], "restore", "restore")],
      quiet && ["Sound back on here", () => change("/api/undo", { id: quiet.id })], "-",
      ["Zoom in", () => zoom(0.5, p.x / p.w), "+"], ["Zoom out", () => zoom(2, p.x / p.w), "-"], ["Show all", () => view(0, Infinity), "0"]];
  }
  return null;
}

/* ---- keys ---- */
const KEYS = [
  ["Timeline", "Drag a clip to move it, its ends to trim; Alt: no snapping. Double click an empty track to add; right click for more"],
  ["Clips", "Ctrl or Shift click picks more; they move together"],
  ["B", "Split the clip in hand at the playhead"], ["Del", "Delete the clips picked (with no text selection)"], ["Shift Del", "Ripple delete: what follows on the track closes the gap"],
  ["G", "A keyframe at the playhead on the overlay in hand: its place and opacity change between keys"],
  ["F2", "Write the line again: fix a word, write one in"], ["Tabs", "Drag a tab to move it; right click for more"],
  ["In Video", "Space or K plays; ← → move 1 s (Shift 5 s); , and . one frame; [ and ] set the start and end of the stretch"], ["Picture", "Click it to play or pause, double click for large"],
  ["Space", "Play or pause; plays the selection"], ["Wheel", "Scroll the waveform"],
  ["↑ ↓", "Line before, line after"], ["Ctrl Wheel", "Zoom the waveform"],
  ["Enter", "Play from the line"], ["+ - 0", "Zoom in, out, show all"],
  ["X", "Cut or restore the line"], ["[ ]", "Selection starts, ends here"],
  ["← →", "Back, ahead 1 s (Shift: 5 s)"], ["Delete", "Cut the selection"],
  ["Home End", "Start, end"], ["Q", "Silence the selection"],
  ["O", "Hear the original"], ["V", "Hear the cut before making it"],
  ["M", "Mark this spot"], ["L", "Loop the selection"],
  ["J K", "Next, previous in Review"], ["E", "Zoom to the selection"],
  ["C S P", "Cut, skip, play in Review"], ["Esc", "Clear the selection"],
  ["Ctrl Z", "Undo"], ["Double click", "Select a line or a pause"],
  ["Ctrl Shift Z", "Redo"], ["Right click", "What can be done with it"],
  ["Ctrl K", "Go to a series, a project, a command"],
];
export const helpPop = () => pop(q("#help"), `<div class="keys">${KEYS.map(([k, t]) => `<kbd>${k}</kbd><span>${t}</span>`).join("")}</div>`);
export async function versionsPop(e) {
  const at = e.currentTarget;
  let got;
  try { got = await api("/api/versions"); } catch (x) { return fail(x); }
  const now = Date.now(), when = t => {
    const s = Math.round((now - t) / 1000), d = new Date(t);
    return s < 60 ? "now" : s < 3600 ? `${Math.round(s / 60)} min ago` : d.toLocaleString([], { day: "numeric", month: "short", hour: "2-digit", minute: "2-digit" });
  };
  const rows = got.versions.map(v => `<button data-v="${v.at}"${v.now ? ' aria-current="true" disabled' : ""}><span>${esc(v.what)}</span><small>${v.now ? "current" : when(v.at)}</small></button>`);
  pop(at, `<div class="versions">${rows.join("") || "<p>Nothing changed yet.</p>"}</div>`, async v => {
    if (!v) return;
    try { apply(await api("/api/versions", { at: +v })); await loadSeq(); toast("Restored. Ctrl Z takes it back.", false, 2500); } catch (x) { fail(x); }
  });
}
export function editKey(e) {
  const P = app.P;
  const beside = ui.view === "videos" && ui.board && !ui.canvas; // the preview plays: the keys are the clip's alone
  if (typingIn(e) || (ui.view !== "edit" && !ui.canvas && !beside) || !P?.ready) return;
  if (!e.ctrlKey && !e.metaKey && !pickOn() && clipKey(e)) { e.preventDefault(); return; } // the clip in hand
  const k = e.key.toLowerCase(), t = audio.currentTime;
  if (beside) { if ((e.ctrlKey || e.metaKey) && !["z", "y"].includes(k) && clipCtrl(k)) e.preventDefault(); return; }
  // On the canvas the keys are a video editor's.
  if (ui.canvas && !e.ctrlKey && !e.metaKey && !pickOn()) {
    const act = { j: () => shuttle(-1), k: toggle, l: () => shuttle(1), ",": () => stepFrame(-1), ".": () => stepFrame(1), arrowup: () => toEdge(-1), arrowdown: () => toEdge(1) }[k];
    if (act) { act(); e.preventDefault(); return letGo(e); }
  }
  const step = d => {
    const shown = new Set(scriptRows(P).filter(r => r.c).map(r => r.c.n)), list = P.chunks.filter(c => shown.has(c.n));
    const i = list.findIndex(c => c.n === (ui.sel || lineAt(t))), c = list[Math.max(0, Math.min(list.length - 1, i + d))];
    if (c) { select(c.n, true); reveal(c.n); }
  };
  const review = d => { if (!P.items.length) return; openPanel("review"); ui.review = Math.max(0, Math.min(P.items.length - 1, ui.review + d)); reviewDo("show", P.items[ui.review]); tick().then(() => q(".card.at")?.scrollIntoView({ block: "nearest" })); };
  const move = d => seekTo(un(Math.max(0, Math.min(total(), ax(t) + d * (e.shiftKey ? 5 : 1)))));
  if (e.ctrlKey || e.metaKey) {
    if (k === "z" || k === "y") { e.preventDefault(); stepBack(k === "y" || e.shiftKey); }
    else if (k === "g" && e.shiftKey) { e.preventDefault(); group(false); }
    else if (k === "c" && pickOn() && !String(getSelection())) { copyPart(); e.preventDefault(); }
    else if (k === "v" && canPaste()) { pasteClip(); e.preventDefault(); }
    else if (!pickOn() && clipCtrl(k)) e.preventDefault();
    return;
  }
  if (k === "f2") { const n = ui.sel || lineAt(t); if (n) { ui.sel = n; ui.rewrite = n; } }
  else if (k === " ") toggle();
  else if (k === "arrowdown") step(1); else if (k === "arrowup") step(-1);
  else if (k === "arrowleft") move(-1); else if (k === "arrowright") move(1);
  else if (k === "home") seekTo(un(0)); else if (k === "end") seekTo(un(total()));
  else if (k === "enter" && e.target.closest("button")) return; // Enter still presses a button
  else if (k === "enter") { const c = P.chunks[ui.sel - 1]; if (c) seekTo(c.s); play(); }
  else if (k === "x") { const c = P.chunks[(ui.sel || lineAt(t)) - 1]; if (c && !c.noise) cutLines(c.n, c.n, c.cut); }
  else if (k === "o") setMode(!ui.original);
  else if (k === "m") mark();
  else if (k === "[") setPick(t, ui.pick && ui.pick[1] > t ? ui.pick[1] : t);
  else if (k === "]") setPick(ui.pick && ui.pick[0] < t ? ui.pick[0] : t, t);
  else if (k === "delete" || k === "backspace") pickDo("cut");
  else if (k === "q") pickDo("mute"); else if (k === "v") pickDo("preview"); else if (k === "l") pickDo("loop"); else if (k === "e") pickDo("zoom");
  else if (k === "+" || k === "=") zoom(0.5); else if (k === "-") zoom(2); else if (k === "0") view(0, Infinity);
  else if (k === "j") review(1); else if (k === "k") review(-1);
  else if (k === "c" || k === "s" || k === "p") { if (panelShown("review")) { const it = P.items[ui.review]; reviewDo(k === "p" ? "play" : it?.kind === "mark" ? "show" : k === "s" ? "skip" : it?.kind === "slow" ? "split" : "cut", it); } }
  else if (k === "escape") { pickDo("clear"); closePop(); }
  else return;
  e.preventDefault(); letGo(e);
}
