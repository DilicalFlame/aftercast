// An upright frame made of layers, worked out: cuts from the picture, the places they take, and
// how they fill the frame together. Numbers only; `framing.svelte.js` holds what is on the screen.
import { lim, r3, pts, withPts, shaped } from "../layers.js";

export const whole = l => l.to.x === 0 && l.to.y === 0 && l.to.w === 1 && l.to.h === 1;
// A layer is cut from the picture freely and its place takes that shape; the place is
// moved and scaled. A layer that moves has a second cut, `end`, of the same shape.
// The second argument, here and below: the picture's width and height.
export const placed = (l, [vw, vh]) => { // every place of the layer in the shape of its cut
  const a = (l.from.w * vw) / (l.from.h * vh);
  const fit = t => {
    const to = { ...t }; to.h = (to.w * 1080) / (1920 * a);
    if (to.y + to.h > 1) { to.h = 1 - to.y; to.w = Math.min(1 - to.x, (to.h * 1920 * a) / 1080); to.h = (to.w * 1080) / (1920 * a); }
    return { x: r3(to.x), y: r3(to.y), w: r3(to.w), h: r3(to.h) };
  };
  return withPts(l, pts(l).map((p, i) => ({ ...p, r: i ? shaped(p.r, l.from) : l.from, to: fit(p.to) })));
};
// The layers fill the frame: each the full width, one under another, the cuts taking the
// shapes of their places. `keep`: the layer whose cut stays as it is, the others giving way.
const FRAME = 1080 / 1920;
const reshape = (r, a) => { // r as wide over high as a (in fractions of the picture), about its middle, as large as it was where that fits
  let h = Math.sqrt((r.w * r.h) / a), w = h * a;
  if (w > 1) { w = 1; h = 1 / a; } if (h > 1) { h = 1; w = a; }
  return { x: r3(lim(r.x + (r.w - w) / 2, 0, 1 - w)), y: r3(lim(r.y + (r.h - h) / 2, 0, 1 - h)), w: r3(w), h: r3(h) };
};
export function filled(list, [vw, vh], keep = list.findIndex(l => l.only)) {
  const n = list.length;
  const high = list.map(l => FRAME / ((l.from.w * vw) / (l.from.h * vh))); // how high each is at the full width
  const mine = keep >= 0 && n > 1 ? Math.min(high[keep], 1 - 0.1 * (n - 1)) : 0, rest = high.reduce((s, v, i) => s + (i === keep && mine ? 0 : v), 0);
  const hs = high.map((v, i) => (i === keep && mine ? mine : ((1 - mine) * v) / rest));
  const out = [...list]; let y = 0;
  for (const i of list.map((_, i) => i).sort((a, b) => list[a].to.y - list[b].to.y)) {
    const l = list[i], from = reshape(l.from, ((FRAME / hs[i]) * vh) / vw);
    const to = { x: 0, y: r3(y), w: 1, h: r3(Math.min(hs[i], 1 - y)) }; // and it stays there: a place that moved no longer does
    out[i] = withPts(l, pts(l).map((p, n) => ({ ...p, r: n ? shaped(p.r, from) : from, to })));
    y += hs[i];
  }
  return out;
}
export const fills = list => !!list?.length && list.every(l => l.to.w > 0.98) && Math.abs(list.reduce((s, l) => s + l.to.h, 0) - 1) < 0.03;
export function firstLayers(a) { // a: how wide the picture is over its height. The camera below, the screen above: a place to start from
  const shape = (w, h) => (w * 1080) / (h * 1920); // a place's width over its height, in pixels
  const sw = Math.min(1, shape(1, 0.65) / a), cw = Math.min(0.5, (shape(1, 0.35) * 0.35) / a);
  return [{ name: "screen", from: { x: r3((1 - sw) / 2), y: 0, w: r3(sw), h: 1 }, to: { x: 0, y: 0, w: 1, h: 0.65 } },
    { name: "camera", from: { x: r3(1 - cw), y: 0.65, w: r3(cw), h: 0.35 }, to: { x: 0, y: 0.65, w: 1, h: 0.35 } }];
}
