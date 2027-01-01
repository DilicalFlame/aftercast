// Dragging a clip on the timeline: to another place, or one of its ends. What comes of it is
// asked of the core on the way (`tryDo`), and kept when it is let go.
import { app, audio, ax, doSeq, tryDo, ui } from "../core.svelte.js";
import { choose, clipById, copy, media, picked, tlx, trackOf } from "../seq.svelte.js";

// `place`: seconds a pixel (`per`), the rows, where the first one is on the page (`top`), and
// who shows what is held (`hold`).
export function grabber(place) {
  return function grab(e, c) {
    if (e.button) return;
    e.stopPropagation();
    if (e.ctrlKey || e.metaKey || e.shiftKey) return choose(c.id, true);
    if (!picked().includes(c.id)) choose(c.id); else { tlx.clip = c.id; ui.join = ""; }
    if (trackOf(c)?.lock) return;
    const group = picked().filter(id => id !== c.id && !trackOf(clipById(id))?.lock); // moved along with it
    const r = e.currentTarget.getBoundingClientRect(), x0 = e.clientX;
    const what = e.clientX - r.left < 7 ? "start" : r.right - e.clientX < 7 ? "end" : "move";
    const s0 = copy(), c0 = s0.clips.find(x => x.id === c.id), a0 = ax(c0.start), b0 = ax(c0.end), kind = trackOf(c0).kind;
    const len = place.per; // seconds a pixel
    // What a clip's edges snap to: the playhead, the other clips, the lines' starts.
    const marks = [ax(audio.currentTime), ...s0.clips.filter(x => x.id !== c.id).flatMap(x => [ax(x.start), ax(x.end)]), ...app.P.chunks.filter(x => !x.cut && !x.noise).map(x => ax(x.s))];
    const snap = (t, ev) => { if (ev.altKey || !tlx.snap) return t; let best = t, d = 7 * len; for (const m of marks) if (Math.abs(m - t) < d) { d = Math.abs(m - t); best = m; } return best; };
    let to = null; // what the drag would do, asked of the core on the way
    const say = clips => tryDo((to = { do: "lay", clips }));
    const move = ev => {
      const dt = (ev.clientX - x0) * len; if (!to && Math.abs(ev.clientX - x0) < 3) return;
      place.hold({ id: c.id, what });
      const top = Math.max(0, ax(0));
      if (what === "move") {
        // The start or the end, whichever is nearer something to snap to.
        let a = a0 + dt; const da = snap(a, ev) - a, db = snap(b0 + dt, ev) - (b0 + dt);
        a = Math.max(top, a + (da && (!db || Math.abs(da) <= Math.abs(db)) ? da : db));
        // One clip alone may go across tracks of its kind; the others picked go as far as it.
        const y = ev.clientY - place.top(), row = place.rows.find(r => r.t && y >= r.top && y < r.top + r.h);
        const track = !group.length && row && row.t.kind === kind && !row.t.lock ? row.t.id : undefined;
        say([{ id: c.id, on: a, off: a + (b0 - a0), track }, ...group.map(id => { const g = s0.clips.find(y => y.id === id); return { id, on: Math.max(top, ax(g.start) + a - a0), off: ax(g.end) + a - a0 }; })]);
      } else if (what === "start") {
        const a = Math.max(top, Math.min(b0 - 0.1, snap(a0 + dt, ev))), k = media(c0)?.kind;
        say([{ id: c.id, on: a, off: b0, from: k === "video" || k === "audio" ? (c0.from || 0) + (a - a0) : undefined }]);
      } else say([{ id: c.id, on: a0, off: Math.max(a0 + 0.1, snap(b0 + dt, ev)) }]);
    };
    // Moved or drawn out past the end, a clip takes the video with it.
    const up = () => { removeEventListener("pointermove", move); place.hold(null); if (to) doSeq(to); };
    addEventListener("pointermove", move); addEventListener("pointerup", up, { once: true });
  }
}
