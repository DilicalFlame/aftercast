// What plays: the sound, the playhead, and each frame while the edit shows.
import { audio } from "../player.js";
import { paintDetail, paintPlayhead } from "../wave.js";
import { pickDo, pickOn, playing, reveal, rowOf } from "./lines.js";
import { C, app, nr, q, qa, timeOf, tl, ui } from "./state.svelte.js";
import { ax, inside, lineAt, segAt, showTime, tellPlayer, total, un, view, waits } from "./time.js";

/* ---- playback ---- */
export function seekTo(t) { audio.currentTime = Math.max(0, Math.min(t, app.P.duration)); nr.span = null; showTime(audio.currentTime); }
export function play() { nr.span = null; const i = segAt(audio.currentTime); if (!ui.original && i < 0) skipTo(~i); audio.play(); }
export function playSpan(a, b, opt = {}) { nr.span = { a, b, ...opt }; audio.currentTime = Math.max(0, a); showTime(a); audio.play(); } // a stretch, then stop
function skipTo(n) { if (n < app.P.plan.length) audio.currentTime = app.P.plan[n].start; else audio.pause(); } // the next stretch that plays
// Shuttling: `way` 1 plays on, faster at each press; -1 plays backwards, faster at each.
let backing = 0;
export function stopBacking() { cancelAnimationFrame(backing); backing = 0; ui.shuttle = 0; }
export function shuttle(way) {
  if (way > 0) {
    stopBacking();
    if (audio.paused) { ui.rate = 1; play(); } else ui.rate = ui.rate < 2 ? 2 : Math.min(4, ui.rate * 2);
    return;
  }
  const speed = way > -1 ? -way : ui.shuttle < 0 ? Math.min(8, -ui.shuttle * 2) : 1; // a part of 1: that slowly
  stopBacking(); audio.pause(); nr.span = null; ui.shuttle = -speed;
  // A player cannot run backwards: the playhead is walked back, in silence.
  let then = performance.now();
  const step = () => {
    const at = performance.now(), back = ax(audio.currentTime) - ((at - then) / 1000) * -ui.shuttle;
    then = at;
    if (!audio.seeking || back <= 0) seekTo(un(Math.max(0, back)));
    if (back <= 0) return stopBacking();
    backing = requestAnimationFrame(step);
  };
  backing = requestAnimationFrame(step);
}
export function stepFrame(n) { stopBacking(); audio.pause(); seekTo(un(Math.max(0, Math.min(total(), ax(audio.currentTime) + n / (app.Q?.seq.fps || 30))))); }
// To the next place something begins or ends (`way` 1), or the one before (-1); Infinity: to the end of it all.
export function toEdge(way) {
  stopBacking();
  const now = ax(audio.currentTime);
  const marks = [0, total(), ...(app.Q?.seq.clips ?? []).flatMap(c => [ax(c.start), ax(c.end)])].sort((a, b) => a - b);
  const to = !Number.isFinite(way) ? (way > 0 ? total() : 0) : way > 0 ? marks.find(m => m > now + 0.02) ?? total() : marks.findLast(m => m < now - 0.05) ?? 0;
  seekTo(un(to));
}
export function toggle() { if (ui.shuttle < 0) return stopBacking(); if (!audio.paused) audio.pause(); else if (pickOn()) pickDo("play"); else play(); }
export function setMode(orig) { // the waveform shows what plays: keep the playhead where it is on screen
  const t = audio.currentTime, f = (ax(t) - tl.start) / tl.span;
  ui.original = orig; tellPlayer(); nr.rev++; view(ax(t) - (f >= 0 && f <= 1 ? f : 0.3) * tl.span);
}
let drawn = "", looked = 0, was = 0; // what the last frame was drawn from, when, and where that was
export function frame() { // every frame while the edit shows
  const P = app.P; if (!P?.ready || (ui.view === "videos")) return;
  let t = audio.currentTime; const sp = nr.span;
  if (!audio.paused && !audio.seeking) {
    const w = !sp?.raw && audio.waits(t, was); // the recording got to where the voice waits
    if (w) audio.currentTime = t = w.a;
    if (sp?.hole && t >= sp.hole[0] && t < sp.hole[1]) audio.currentTime = sp.hole[1];
    else if (sp && t >= sp.b) { if (sp.loop) audio.currentTime = sp.a; else { audio.pause(); nr.span = null; } }
    else if (!ui.original && !sp?.raw) {
      let i = segAt(audio.waiting ? t : t + 0.02);
      if (i < 0) { i = ~i; skipTo(i); }
      const s = P.plan[i], want = (s && !waits(s) ? s.speed : 1) * ui.rate;
      if (Math.abs(audio.playbackRate - want) > 0.01) audio.playbackRate = want;
    } else if (Math.abs(audio.playbackRate - ui.rate) > 0.01) audio.playbackRate = ui.rate;
    audio.muted = !ui.original && !sp?.raw && inside(t, P.muted);
    // The waveform turns its page when the playhead runs off it.
    const a = ax(t);
    if (performance.now() > tl.hold && (a < tl.start || a > tl.start + tl.span * 0.97)) view(a - tl.span * 0.06);
  }
  was = t;
  // Held still, nothing below changes: then a look four times a second is enough.
  const box = q("#detail"), still = audio.paused && [t, nr.rev, tl.start, tl.span, ui.pick, ui.original, nr.wave?.top, nr.wave?.bottom, !!nr.peaks, C.text, box?.clientWidth, box?.clientHeight].join();
  if (still && still === drawn && performance.now() - looked < 250) return;
  drawn = still; looked = performance.now();
  const now = q("#now"), at = timeOf(ax(t), 0); if (now && now.textContent !== at) now.textContent = at;
  const n = lineAt(t), c = P.chunks[n - 1], here = c && t < c.e + 0.05 && !c.noise ? n : 0;
  if (here !== playing.line) {
    const was = rowOf(playing.line), row = rowOf(here);
    if (was) delete was.dataset.now;
    if (row) row.dataset.now = "";
    playing.line = here;
    if (here && !audio.paused && performance.now() - nr.scrolled > 2500) { reveal(here, true); nr.scrolled = 0; }
  }
  const row = here && rowOf(here), word = row && qa(".w", row).find(w => +w.dataset.s <= t && t < +w.dataset.e);
  if (word !== playing.word) { if (playing.word) delete playing.word.dataset.on; if (word) word.dataset.on = ""; playing.word = word; }
  paintPlayhead(t); paintDetail(t);
}
