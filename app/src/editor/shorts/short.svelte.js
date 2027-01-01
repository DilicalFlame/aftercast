// The short that is open, and what can be changed of it. Each change is kept at once.
import { app, ui, toast, keepVideo } from "../core.svelte.js";

export const MIN = 0.3; // a stretch shorter than this is not worth keeping
export const span = c => (c.end - c.start) / c.speed;

export class Short {
  items = $derived((app.V?.items ?? []).filter(x => x.item.kind !== "full")); // the whole one has a page of its own
  sel = $derived(this.items.find(x => x.item.id === ui.video) ?? null);
  chosen = $state([]); // those picked on the board
  join = $state(null); // the stretch before the join that is open

  get cuts() { return this.sel?.cuts ?? []; }
  before(i) { return this.cuts.slice(0, i).reduce((s, c) => s + span(c), 0); }

  save = change => keepVideo({ ...this.sel.item, ...change });
  setRange = (i, change) => this.save({ ranges: this.sel.item.ranges.map((r, n) => (n === i ? { ...r, ...change } : r)) });
  addRange(t) { return this.save({ ranges: [...this.sel.item.ranges, { start: +t.toFixed(2), end: +Math.min(t + 10, app.V.duration).toFixed(2), speed: 1 }] }); }

  async fresh(t) { // a new one, from that second of the recording
    this.#open(await keepVideo({ id: "", kind: "short", vertical: { x: 0.5 }, title: "Untitled", slug: "", ranges: [{ start: +t.toFixed(2), end: +Math.min(t + 30, app.V.duration).toFixed(2), speed: 1 }], keys_overlay: true, captions: true }));
  }
  async copy() { // a copy of the full video is a work of its own
    this.#open(await keepVideo({ ...this.sel.item, id: "", slug: "", title: this.sel.item.title + " copy" }));
  }
  #open(got) { if (got) { ui.video = got.items[got.items.length - 1].item.id; ui.board = false; } }

  split(i, at) { // the stretch at the playhead becomes two
    const t = +at.toFixed(2), r = this.sel.item.ranges[i];
    if (!r || t - r.start < MIN || r.end - t < MIN) return;
    this.save({ ranges: this.sel.item.ranges.flatMap((x, n) => (n === i ? [{ ...x, end: t }, { ...x, start: t }] : [x])) });
  }

  /* ---- words chosen, from when to when in the recording: [a, b] ---- */
  #recut(part) { // every stretch through `part`, which gives the pieces of it that stay
    const out = this.sel.item.ranges.flatMap(r => part(r).map(([a, b]) => ({ ...r, start: +a.toFixed(2), end: +b.toFixed(2), exact_start: a === r.start ? r.exact_start : undefined, exact_end: b === r.end ? r.exact_end : undefined })).filter(x => x.end - x.start >= MIN));
    if (!out.length) return toast("That would leave nothing of the video.", true);
    this.save({ ranges: out });
    return out;
  }
  cutOut([a, b]) { // and the join it leaves is opened, to be trimmed by ear
    const out = this.#recut(r => (b <= r.start || a >= r.end ? [[r.start, r.end]] : [[r.start, a], [b, r.end]]));
    const i = out?.findIndex((r, n) => Math.abs(r.end - a) < 0.011 && out[n + 1] && Math.abs(out[n + 1].start - b) < 0.011) ?? -1;
    this.join = i >= 0 ? i : null;
    return !!out;
  }
  keepOnly([a, b]) { return !!this.#recut(r => [[Math.max(r.start, a), Math.min(r.end, b)]]); }
  putBack([a, b]) { // in the video again: the stretches they touch become one with them
    let piece = { start: a, end: b, speed: 1 }, rest = this.sel.item.ranges, at = -1;
    for (let again = true; again;) { // until no stretch touches it
      again = false;
      rest = rest.filter((r, i) => {
        if (r.start > piece.end + 0.05 || r.end < piece.start - 0.05) return true;
        piece = { ...(at < 0 ? r : piece), start: Math.min(r.start, piece.start), end: Math.max(r.end, piece.end), // an edge set by ear stays so where it is still the edge
          exact_start: r.start <= piece.start ? r.exact_start : piece.exact_start, exact_end: r.end >= piece.end ? r.exact_end : piece.exact_end };
        if (at < 0) at = i;
        return !(again = true);
      });
    }
    if (at < 0) { at = rest.findIndex(r => r.start > piece.start); if (at < 0) at = rest.length; } // on its own: where it falls in time
    this.join = null;
    this.save({ ranges: [...rest.slice(0, at), { ...piece, start: +piece.start.toFixed(2), end: +piece.end.toFixed(2) }, ...rest.slice(at)] });
  }

  /* ---- a join, close up: the two edges of a cut ---- */
  joint = $derived.by(() => {
    const join = this.join, cs = this.sel?.cuts, rs = this.sel?.item.ranges; if (join == null || !cs?.[join + 1] || cs[join + 1].start < cs[join].end - 0.001) return null;
    const a = cs[join].end, b = cs[join + 1].start;
    const joins = cs.slice(0, -1).map((c, i) => ({ i, a: c.end, b: cs[i + 1].start, lo: rs[i].start + MIN, hi: rs[i + 1].end - MIN })).filter(j => j.b - j.a > 0.005); // every cut between two stretches that follow each other in the recording
    return { a, b, hand: join, joins, kept: cs.map(c => [c.start, c.end]), said: rs.map(r => [r.start, r.end]), lo: rs[join].start + MIN, hi: rs[join + 1].end - MIN, words: app.P.chunks.filter(c => !c.noise && c.e > a - 120 && c.s < b + 120).flatMap(c => c.w ?? []) };
  });
  joinOf(t) { return this.sel.item.ranges.findIndex((r, n, all) => all[n + 1] && r.end <= t + 0.011 && all[n + 1].start >= t - 0.011); } // the join a cut-out moment lies in
  async trimJoin(a, b, i) { // the edges as they were dragged: kept as they are. Whether one moved
    const was = this.joint.joins.find(j => j.i === i); // only the edge that was moved is set by ear
    this.join = i;
    if (a === was.a && b === was.b) return false; // only taken in hand
    await this.save({ ranges: this.sel.item.ranges.map((r, n) => (n === i && a !== was.a ? { ...r, end: a, exact_end: true } : n === i + 1 && b !== was.b ? { ...r, start: b, exact_start: true } : r)) });
    return true;
  }
}
