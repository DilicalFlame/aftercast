// The menus and boxes over the page, and the keys: what can be done with the thing under the
// pointer or at the playhead.
import { tick } from "svelte";
import { keyOf, onKey } from "../ui/actions.svelte.js";
import {
  app, ui, nr, unfolded, q, esc, fail, toast, change, start,
  overlap, inside, lineAt, view, zoom, showTime, select, reveal, cutLines,
  ax, typingIn, letGo, askAbout, videoFrom, reviewDo, mark, setPick, pickOn, pickDo, seekTo, play, playSpan,
} from "./core.svelte.js";
import { float, pop, menu, closePop } from "./pop.js";
import { wavePoint } from "./wave.js";
import { copyPart, pasteClip, canPaste, setWait } from "./seq.svelte.js";

export function hearItems([a, b]) { // a stretch heard again: as set up, or by another model for this once
  const S = app.S, go = (model, online) => () => start("api/hear", { range: [a, b], ...(model ? { model, online } : {}) });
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
    change("api/pause", { gap, clear: v === "rest", max_s: v === "keep" ? null : v === "drop" ? 0 : max, speed: v === "fast" ? speed : null });
  });
}

/* ---- spelling ---- */
export function spellDo(what, f, to) {
  if (what === "check") {
    if (ui.checking) return;
    ui.checking = true;
    return change("api/spell/check", {}).finally(() => (ui.checking = false));
  }
  if (what === "unskip") return change("api/spell", { unskip: true });
  if (!f) return;
  ui.spell = f.id;
  if (what === "fix") return change("api/spell", { s: f.s, to });
  if (what === "back") return change("api/spell", { s: f.s });
  if (what === "skip") return change("api/spell", { skip: f.word });
  const c = app.P.chunks[f.n - 1];
  select(f.n); reveal(f.n, true); spellAt(f);
  if (what === "play") playSpan(c.s, c.e); else seekTo(f.s);
}
function spellAt(f) { ui.spell = f.id; if (f.to) ui.fixed = true; tick().then(() => q("aside .at")?.scrollIntoView({ block: "nearest" })); } // the word in the lines and its card, shown as the one at hand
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
    if (to) change("api/spell", { s: f.s, to });
  });
  spellAt(f);
}

/* ---- right click: what can be done with the thing under the pointer ---- */
function pickMenu() {
  return [["Play", () => pickDo("play"), keyOf("play")], ["Loop", () => pickDo("loop"), keyOf("pick-loop")], ["Hear the join", () => pickDo("preview"), keyOf("pick-preview")], "-",
    ["Copy", copyPart, keyOf("copy")], canPaste() && ["Paste at the playhead", () => pasteClip(), keyOf("paste")], ["Cut", () => pickDo("cut"), keyOf("pick-cut")], ["Silence", () => pickDo("mute"), keyOf("pick-mute")], overlap(...ui.pick, app.P.removed) >= 0.05 && ["Put back what was cut here", () => pickDo("restore")], "-",
    ["Hear it again", () => menu(nr.pointer, hearItems(ui.pick))], app.A?.claude && ["Ask Claude about it", () => askAbout(...ui.pick)],
    ["Make a short of it", () => videoFrom(...ui.pick)], "-",
    ["Zoom to it", () => pickDo("zoom"), keyOf("pick-zoom")], ["Let it go", () => pickDo("clear"), keyOf("let-go")]];
}
const TEXT = { cut: "Ctrl X", copy: "Ctrl C", paste: "Ctrl V", all: "Ctrl A" }; // Windows' own, for writing
function inputMenu(el) {
  const some = el.selectionStart !== el.selectionEnd && el.type !== "password", run = c => { el.focus(); document.execCommand(c); };
  const paste = text => {
    el.focus();
    if (el.type === "number") el.value = text.trim(); else el.setRangeText(text, el.selectionStart, el.selectionEnd, "end");
    for (const type of ["input", "change"]) el.dispatchEvent(new Event(type, { bubbles: true }));
  };
  return [some && ["Cut", () => run("cut"), TEXT.cut], some && ["Copy", () => run("copy"), TEXT.copy],
    ["Paste", () => navigator.clipboard.readText().then(paste, fail), TEXT.paste], ["Select all", () => { el.focus(); el.select(); }, TEXT.all]];
}
export function menuFor(e) {
  const P = app.P, t = e.target, copy = text => navigator.clipboard.writeText(text).then(() => toast("Copied."), fail);
  const said = String(getSelection()); // words chosen in the chat
  if (said && t.closest("#chatlog")) return [["Copy", () => copy(said), TEXT.copy]];
  if (t.matches("input[type=text], input[type=password], input[type=number], textarea")) return inputMenu(t);
  if (!P?.ready || ui.view !== "edit") return null;
  const gap = t.closest("[data-gap]"); if (gap) { pausePop(gap); return null; }
  const range = (a, b, kind, why) => change("api/cut", { ranges: [[a, b]], kind, why });
  const from = s => () => { seekTo(s); play(); };
  const line = t.closest(".line"), run = t.closest(".run"), card = t.closest("[data-i]"), row = t.closest("[data-op]");
  if (line) {
    const c = P.chunks[+line.dataset.n - 1], w = t.closest(".w"), s = w ? +w.dataset.s : c.s, e2 = w ? +w.dataset.e : c.e;
    if (w && "pk" in w.dataset) return pickMenu();
    select(c.n);
    if (c.cut) return [["Play this line", () => playSpan(c.s, c.e, { raw: true })], ["Put the line back", () => cutLines(c.n, c.n, true), keyOf("line-cut")], "-", ["Copy the text", () => copy(c.t)]];
    const inner = w && c.w.length > 1 && s > c.s + 0.01;
    return [["Play from here", from(s), keyOf("play-line")], ["Play this line", () => playSpan(c.s, c.e)], "-",
      ["Write it again", () => (ui.rewrite = c.n), keyOf("line-write")],
      ["Cut the line", () => cutLines(c.n, c.n, false), keyOf("line-cut")],
      w && c.w.length > 1 && ["Cut this word", () => range(s, e2, "cut", "cut")],
      inner && ["Cut up to here", () => range(c.s, s, "cut", "false start")],
      inner && ["Cut from here on", () => range(s, c.e, "cut", "cut")],
      w && ["Silence this word", () => range(s, e2, "mute", "silence")], "-",
      ["Select the line", () => { setPick(c.s, c.e); showTime(c.s); }],
      ["Split it at its pauses", () => start("api/split", { chunk: c.n })],
      ["Hear it again", () => menu(nr.pointer, hearItems([c.s, c.e]))],
      app.A?.claude && ["Ask Claude about this line", () => askAbout(c.s, c.e)],
      ["Make a short of this line", () => videoFrom(c.s, c.e)],
      ["Mark here", () => mark(s), keyOf("mark")], "-",
      ["Copy the words", () => copy(c.t)]];
  }
  if (run) {
    const a = +run.dataset.first, b = +run.dataset.last;
    return [["Put them back", () => cutLines(a, b, true)], [unfolded.has(a) ? "Fold" : "Unfold", () => (unfolded.has(a) ? unfolded.delete(a) : unfolded.add(a))]];
  }
  if (card) {
    const it = P.items[(ui.review = +card.dataset.i)], go = what => () => reviewDo(what, it);
    return [["Play", go("play"), keyOf("check-play")], ...(it.kind === "mark" ? [["Remove", go("remove")]] : [["Keep both", go("skip"), keyOf("check-keep")], it.kind === "slow" ? ["Split", go("split"), keyOf("check-cut")] : ["Cut", go("cut"), keyOf("check-cut")]]), "-", ["Show it", go("show")]];
  }
  if (row) {
    const id = +row.dataset.op, seek = +row.dataset.seek;
    return [["Undo this", () => change("api/undo", { id })], ["Go to it", () => { seekTo(seek); reveal(lineAt(seek) || 1, true); }]];
  }
  if (t.id === "overview") {
    const r = t.getBoundingClientRect(), s = ((e.clientX - r.left) / r.width) * P.duration;
    return [["Play from here", from(s)], ["Mark here", () => mark(s), keyOf("mark")], "-", ["Show all of it below", () => view(0, Infinity), keyOf("see-all")]];
  }
  if (t.id === "detail") {
    const p = wavePoint(e), s = p.s;
    if (pickOn() && s >= ui.pick[0] && s <= ui.pick[1]) return pickMenu();
    const n = lineAt(s), c = P.chunks[n - 1], on = c && s < c.e;
    const gone = ui.original && P.removed.find(r => s >= r[0] && s < r[1]), quiet = P.ops.find(o => o.mute && inside(s, o.ranges));
    return [["Play from here", from(s)],
      [on ? "Select the line" : "Select the pause", () => (on ? setPick(c.s, c.e) : setPick(c ? c.e : 0, P.chunks[n] ? P.chunks[n].s : P.duration))],
      ["Mark here", () => mark(s), keyOf("mark")], !ui.original && ["Make the voice wait here", () => setWait(ax(s), 2)],
      gone && ["Put this cut back", () => range(gone[0], gone[1], "restore", "restore")],
      quiet && ["Sound back on here", () => change("api/undo", { id: quiet.id })], "-",
      ["Zoom in", () => zoom(0.5, p.x / p.w), keyOf("closer")], ["Zoom out", () => zoom(2, p.x / p.w), keyOf("further")], ["Show all", () => view(0, Infinity), keyOf("see-all")]];
  }
  return null;
}

/* ---- keys ---- */
export function editKey(e) {
  if (typingIn(e) || ui.view !== "edit") return;
  const chat = getSelection().anchorNode?.parentElement?.closest("#chatlog");
  if ((e.ctrlKey || e.metaKey) && chat && String(getSelection())) return; // the words chosen in the chat
  if (onKey(e)) { e.preventDefault(); letGo(e); }
}
