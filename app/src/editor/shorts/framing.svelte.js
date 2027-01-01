// How a short is framed: the window that is kept of a wide picture, or layers placed in an
// upright frame, and what dragging them does.
import { app } from "../core.svelte.js";
import { lim, r3, pts, withPts, paintUp } from "../layers.js";
import { filled, fills, firstLayers, placed, whole } from "./frame.js";

export const W = 540, H = 960; // the upright frame as it is drawn here

export class Framing {
  #short; #play; #animating;
  cv = $state(); // what the upright frame is drawn on
  work = $state(null); // the layers while one is dragged
  ly = $state(0); kp = $state(0); // the layer in hand, and the point of its movement
  #peek = null; // how far through the stretch the middle shows, while a point is dragged
  drag = $state(null); // the window while it is dragged
  // animating: whether the panel below is the one that moves the picture.
  constructor(short, play, animating) { this.#short = short; this.#play = play; this.#animating = animating; play.paint = () => this.#paint(); }

  get #item() { return this.#short.sel?.item; }
  get #size() { const v = this.#play.vid; return [v.videoWidth || 16, v.videoHeight || 9]; }

  /* ---- upright: the window that is kept of a wide picture ---- */
  up = $derived(app.V?.picture && !this.#item?.vertical?.off ? this.#item?.vertical : null); // a framing switched off is kept in the file
  moves = $derived(!!this.up && !this.up.fit); // a part of the picture, or layers: what can move
  win = $derived((9 / 16 / (app.V?.aspect ?? 16 / 9)) * 100);
  left = $derived((100 - this.win) * (this.drag ?? this.up?.x ?? 0.5));
  slide(e) { const r = e.currentTarget.parentElement.getBoundingClientRect(), w = this.win / 100; this.drag = Math.max(0, Math.min(1, ((e.clientX - r.left) / r.width - w / 2) / (1 - w))); }
  slid() { if (this.drag != null) this.setUp({ x: +this.drag.toFixed(3) }).then(() => (this.drag = null)); }
  pan(e) { // the picture dragged in the upright view: the window goes the other way
    if (!this.moves) return this.#play.toggle();
    const el = e.currentTarget, box = el.getBoundingClientRect(), x0 = e.clientX, { win } = this, from = this.left / (100 - win);
    el.setPointerCapture(e.pointerId);
    el.onpointermove = ev => { if (this.drag != null || Math.abs(ev.clientX - x0) > 3) this.drag = Math.max(0, Math.min(1, from - ((ev.clientX - x0) / box.width) * (win / (100 - win)))); };
    el.onpointerup = () => { el.onpointermove = el.onpointerup = null; if (this.drag == null) this.#play.toggle(); else this.slid(); };
  }
  setUp(change) { return this.#short.save({ vertical: { ...this.up, ...change } }); }
  // What the buttons over the picture choose: a part of it, all of it, layers, or as wide as it is.
  choose(way) {
    const v = this.#item.vertical ?? { x: 0.5 }, on = { ...v, off: undefined, fit: undefined, plain: v.layers?.length ? true : undefined };
    if (way === "part") { if (!this.up || !this.single || this.up.fit) this.#short.save({ vertical: on }); }
    else if (way === "all") this.#short.save({ vertical: { ...on, fit: true } });
    else if (way === "wide") { if (this.up) this.#short.save({ vertical: { ...v, off: true } }); }
    else if (!this.layers || this.single) this.#short.save({ vertical: { ...on, plain: undefined, layers: v.layers?.length > 1 ? v.layers : firstLayers(app.V.aspect ?? 16 / 9) } });
  }

  /* ---- layer by layer ---- */
  #own = $derived(!this.#play.free && !this.up?.plain && !!this.#item?.ranges[this.#play.cur]?.layers?.length); // this stretch has its own layers
  layers = $derived(!this.up || this.up.plain ? null : this.work ?? (this.#own ? this.#item.ranges[this.#play.cur].layers : this.up.layers?.length ? this.up.layers : null));
  // A layer shows in every stretch, or only in those picked for it: they name it in their `with`.
  here(l) { return this.#own || this.#play.free || !l.picked || !!this.#item.ranges[this.#play.cur]?.with?.includes(l.id); }
  mine = $derived((this.layers ?? []).filter(l => this.here(l))); // the layers in this stretch: what is said of the frame is said of them
  /* "A part" of the picture moves too: one layer that fills the frame. Until its first key it is
     only the window; the key makes it a layer, of this stretch alone. */
  single = $derived(!!this.layers && this.mine.length === 1 && whole(this.mine[0]));
  layered = $derived(!!this.layers && !this.single);
  shot = $derived(this.layers ? this.mine : [{ name: "screen", from: { x: +(this.left / 100).toFixed(3), y: 0, w: +(this.win / 100).toFixed(3), h: 1 }, to: { x: 0, y: 0, w: 1, h: 1 } }]);

  keep = list => (this.#own ? this.#short.setRange(this.#play.cur, { layers: list }) : this.setUp({ layers: list }));
  merged(list) { return this.layers ? this.layers.map(l => { const i = this.mine.indexOf(l); return i < 0 ? l : list[i]; }) : list; }
  keepShot(list) {
    if (this.layered) return this.keep(this.merged(list));
    const only = this.#item.ranges.length > 1 && !this.up.plain;
    return only ? this.#short.setRange(this.#play.cur, { layers: list }) : this.setUp({ plain: undefined, layers: list });
  }
  setLayer(k, change) { return this.keep(this.layers.map((l, i) => (i === k ? { ...l, ...change } : l))); }
  #refill(list) { return fills(this.layers) ? filled(list, this.#size) : list; } // a frame that was full stays full
  addLayer = () => { this.ly = this.layers.length; this.keep(this.#refill([...this.layers, { name: "part", from: { x: 0.3, y: 0.3, w: 0.4, h: 0.4 }, to: { x: 0.1, y: 0.35, w: 0.8, h: 0.3 } }])); };
  dropLayer(k) { this.keep(this.#refill(this.layers.filter((_, i) => i !== k))); }
  fillFrame = () => this.keep(this.merged(filled(this.mine, this.#size)));
  showIn(i) { // the chosen layer: in every stretch (null), or stretch i in or out of those it shows in
    const { up, ly } = this, l = this.layers[ly], rs = this.#item.ranges, id = l.id || Math.max(0, ...up.layers.map(x => x.id ?? 0)) + 1;
    const has = r => !!l.picked && !!r.with?.includes(id);
    let on = i == null ? null : rs.map((r, n) => (n === i ? !has(r) : has(r)));
    if (on && !on.some(Boolean)) on = null; // in none: in all again
    this.#short.save({ vertical: { ...up, layers: up.layers.map((x, k) => (k === ly ? { ...x, id: on ? id : x.id, picked: on ? true : undefined } : x)) },
      ranges: rs.map((r, n) => { const w = (r.with ?? []).filter(v => v !== id); if (on?.[n]) w.push(id); return { ...r, with: w.length ? w : undefined }; }) });
  }

  #paint() { // the upright frame as it will be, drawn from the picture
    const { cv, up } = this, { vid, sv, scrub, free, stretch } = this.#play;
    if (!cv || !up || !vid.videoWidth) return;
    const pic = scrub && sv?.readyState >= 2 ? sv : vid; // the small copy while the playhead is dragged
    const c = free ? null : stretch, p = this.#peek ?? (c ? lim((vid.currentTime - c.start) / (c.end - c.start), 0, 1) : 0);
    paintUp(cv.getContext("2d"), pic, W, H, up, this.mine.length ? this.mine : null, p, c ? (c.end - c.start) / c.speed : 0, this.drag ?? up.x ?? 0.5); // no layer in this stretch: the plain frame
  }

  // Move a cut (a point of the layer's movement, by its number) or a place ("to"), or resize it
  // by a corner. inside: the picture itself is dragged, in the upright view.
  grab(e, k, which, corner, inside) {
    e.stopPropagation(); e.preventDefault(); this.ly = k; if (which !== "to") this.kp = which;
    const el = e.currentTarget, box = el.closest(".vframe, .upframe").getBoundingClientRect();
    // A place taken in Animate is the place at the key in hand: the layer slides or grows to it.
    const base = $state.snapshot(this.layers), P0 = pts(base[k]), pi = which === "to" ? (this.#animating() ? Math.min(this.kp, P0.length - 1) : 0) : which;
    const slides = P0.some(p => JSON.stringify(p.to) !== JSON.stringify(P0[0].to));
    const r0 = { ...(which === "to" ? P0[pi].to : P0[which].r) }, x0 = e.clientX, y0 = e.clientY;
    const west = corner?.includes("w"), north = corner?.includes("n"), right = r0.x + r0.w, bottom = r0.y + r0.h;
    const full = fills(base), first = which === 0; // the first cut gives the layer its shape
    el.setPointerCapture(e.pointerId); this.work = base; this.#peek = which === "to" && !this.#animating() ? null : P0[pi].at;
    const move = ev => {
      const dx = ((ev.clientX - x0) / box.width) * (inside ? -r0.w : 1), dy = ((ev.clientY - y0) / box.height) * (inside ? -r0.h : 1);
      let r;
      if (!corner) r = { ...r0, x: lim(r0.x + dx, 0, 1 - r0.w), y: lim(r0.y + dy, 0, 1 - r0.h) };
      else if (first) { // freely
        const x = west ? lim(r0.x + dx, 0, right - 0.04) : r0.x, y = north ? lim(r0.y + dy, 0, bottom - 0.04) : r0.y;
        r = { x, y, w: west ? right - x : lim(r0.w + dx, 0.04, 1 - r0.x), h: north ? bottom - y : lim(r0.h + dy, 0.04, 1 - r0.y) };
      } else { // in its shape
        const f = lim((r0.w + (west ? -dx : dx)) / r0.w, 0.04 / r0.w, Math.min((west ? right : 1 - r0.x) / r0.w, (north ? bottom : 1 - r0.y) / r0.h));
        const w = r0.w * f, h = r0.h * f;
        r = { x: west ? right - w : r0.x, y: north ? bottom - h : r0.y, w, h };
      }
      r = { x: r3(r.x), y: r3(r.y), w: r3(r.w), h: r3(r.h) };
      const put = l => withPts(l, P0.map((p, i) => (which !== "to" ? (i === which ? { ...p, r } : p) : i === pi || (!pi && !slides) ? { ...p, to: r } : p)));
      this.work = base.map((l, i) => (i !== k ? l : first && corner ? placed(put(l), this.#size) : put(l)));
      if (full && first && corner) this.work = filled(this.work, this.#size, k); // a frame that was full stays full: the others give way
    };
    el.addEventListener("pointermove", move);
    el.addEventListener("pointerup", () => { el.removeEventListener("pointermove", move); this.#peek = null; this.keep(this.work).then(() => (this.work = null)); }, { once: true });
  }
}
