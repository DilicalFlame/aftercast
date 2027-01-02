// Dragging a clip on the timeline: to another place, by one of its ends, or what it shows
// under it. What comes of it is asked of the core on the way (`tryDo`), and kept when it is
// let go. Which one it is, is said by the key held when it begins.
import { app, audio, ax, doSeq, tryDo, ui } from "../core.svelte.js";
import { beatsOf, songLong } from "../seq/music.svelte.js";
import { beside, choose, clipById, copy, picked, rate, runs, sourceAt, tlx, trackOf } from "../seq.svelte.js";

const EDGE = 7; // pixels at each end of a clip that take hold of its edge

// What a press at `x` of a clip's box would do: { side, how, alone }, with the keys held. An
// edge ripples with the magnet on, Alt trims it alone, without its other half too, Ctrl rolls the cut, or
// stretches the clip when nothing is beside it, as Ctrl with Alt always does. Inside, Alt slips and Alt with Shift slides.
export function aimed(e, c, box = e.currentTarget.getBoundingClientRect()) {
  const near = Math.min(EDGE, box.width / 3);
  const side = e.clientX - box.left < near ? "start" : box.right - e.clientX < near ? "end" : null, ctrl = e.ctrlKey || e.metaKey;
  if (side && ctrl && runs(c) && (e.altKey || !beside(c, side))) return { side, how: "stretch" };
  if (side) return { side, how: ctrl && beside(c, side) ? "roll" : e.altKey || !tlx.snap ? "trim" : "ripple", alone: e.altKey };
  if (e.altKey) return e.shiftKey ? { side: "start", how: "slide" } : runs(c) ? { side: "start", how: "slip" } : { how: "move" };
  return { how: "move" };
}
export const CURSOR = { move: "grab", ripple: "col-resize", roll: "ew-resize", trim: "e-resize", slip: "ew-resize", slide: "ew-resize", stretch: "col-resize" };

// `place`: seconds a pixel (`per`), the rows, where the first one is on the page (`top`), and
// who shows what is held (`hold`).
export function grabber(place) {
  return function grab(e, c) {
    if (e.button) return;
    e.stopPropagation();
    const { side, how, alone = false } = aimed(e, c), more = (e.ctrlKey || e.metaKey || e.shiftKey) && !e.altKey;
    if (more && !["roll", "stretch"].includes(how)) return choose(c.id, true);
    if (!more) { if (!picked().includes(c.id)) choose(c.id); else { tlx.clip = c.id; ui.join = ""; } }
    if (trackOf(c)?.lock) return;
    const group = picked().filter(id => id !== c.id && !trackOf(clipById(id))?.lock); // moved along with it
    const x0 = e.clientX;
    const s0 = copy(), c0 = s0.clips.find(x => x.id === c.id), a0 = ax(c0.start), b0 = ax(c0.end), kind = trackOf(c0).kind;
    const len = place.per; // seconds a pixel
    // What a clip's edges snap to: the playhead, the other clips, the lines' starts.
    const marks = [ax(audio.currentTime), ...s0.clips.filter(x => x.id !== c.id).flatMap(x => [ax(x.start), ax(x.end)]), ...app.P.chunks.filter(x => !x.cut && !x.noise).map(x => ax(x.s)), ...s0.clips.filter(x => x.id !== c.id).flatMap(x => beatsOf(x).map(b => b.at))];
    const snap = (t, ev) => { if (ev.altKey || !tlx.snap) return t; let best = t, d = 7 * len; for (const m of marks) if (Math.abs(m - t) < d) { d = Math.abs(m - t); best = m; } return best; };
    let to = null; // what the drag would do, asked of the core on the way
    const say = what => tryDo((to = what));
    const move = ev => {
      const dt = (ev.clientX - x0) * len; if (!to && Math.abs(ev.clientX - x0) < 3) return;
      place.hold({ id: c.id, how, side, x: ev.clientX, y: ev.clientY, was: { a: a0, b: b0, from: c0.from || 0 } });
      if (how === "slip") return say({ do: "edge", id: c.id, how, side, to: Math.max(0, sourceAt(c0, -dt)) }); // the picture is pulled along under the clip
      if (how === "slide") return say({ do: "edge", id: c.id, how, side, to: Math.max(0, a0 + dt) });
      if (how !== "move") return say({ do: "edge", id: c.id, how, side, alone, to: Math.max(0, snap((side === "start" ? a0 : b0) + dt, ev)) });
      const top = Math.max(0, ax(0));
      // The start or the end, whichever is nearer something to snap to.
      let a = a0 + dt; const da = snap(a, ev) - a, db = snap(b0 + dt, ev) - (b0 + dt);
      a = Math.max(top, a + (da && (!db || Math.abs(da) <= Math.abs(db)) ? da : db));
      // Held together, one clip alone goes in front of the one whose middle it is before.
      if (tlx.tight && kind !== "words" && !group.length && !ev.altKey && row_(s0, c0)) {
        const mid = a + (b0 - a0) / 2, next = row_(s0, c0).find(o => o.id !== c.id && (ax(o.start) + ax(o.end)) / 2 > mid);
        return say({ do: "move", id: c.id, before: next?.id });
      }
      // One clip alone may go across tracks of its kind; the others picked go as far as it.
      const y = ev.clientY - place.top(), row = place.rows.find(r => r.t && y >= r.top && y < r.top + r.h);
      const track = !group.length && row && row.t.kind === kind && !row.t.lock ? row.t.id : undefined;
      say({ do: "lay", clips: [{ id: c.id, on: a, off: a + (b0 - a0), track }, ...group.map(id => { const g = s0.clips.find(y => y.id === id); return { id, on: Math.max(top, ax(g.start) + a - a0), off: ax(g.end) + a - a0 }; })] });
    };
    // Moved or drawn out past the end, a clip takes the video with it.
    const up = () => { removeEventListener("pointermove", move); place.hold(null); if (to) doSeq(to).then(() => { if (side === "end" && ["ripple", "trim"].includes(how) && songLong(c.id)) tlx.fit = { id: c.id, to: songLong(c.id) }; }); else if (more) choose(c.id, true); };
    addEventListener("pointermove", move); addEventListener("pointerup", up, { once: true });
  };
}

// The row of a clip in order, when it is the scenes' (or one where nothing lies over another).
function row_(s, c) { const l = s.clips.filter(o => o.track === c.track).sort((p, r) => p.start - r.start); return l.every((o, i) => !i || l[i - 1].end <= o.start + 0.05) ? l : null; }

// What a drag has done so far, for the label at the pointer.
const NAMES = { ripple: "", trim: "Alone", roll: "Both", slip: "Inside", slide: "Between", stretch: "" };
export function said(held) {
  const c = held && clipById(held.id); if (!c || held.how === "move") return "";
  const a = ax(c.start), b = ax(c.end), sign = d => (d > 0 ? "+" : "") + d.toFixed(2) + " s";
  const by = held.how === "slip" ? (c.from || 0) - held.was.from : held.how === "slide" ? a - held.was.a : b - a - (held.was.b - held.was.a);
  if (held.how === "stretch") return `${Math.round(rate(c) * 100)}%  ${(b - a).toFixed(2)} s long`;
  return [NAMES[held.how], sign(by), (b - a).toFixed(2) + " s long"].filter(Boolean).join("  ");
}
