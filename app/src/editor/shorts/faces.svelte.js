// What a video shows before its first export: a frame from its middle, framed as it will be.
import { app, ui } from "../core.svelte.js";
import { colours, paintUp, shownIn } from "../layers.js";

const pics = $state({});
export const isUp = it => !!it.vertical && !it.vertical.off && !!app.V?.picture;
const key = x => `${x.item.id} ${x.cuts[0]?.start} ${x.cuts[0]?.end} ${JSON.stringify([x.item.vertical, x.item.ranges[0]?.layers, x.item.grade])}`;
export const faceOf = x => pics[key(x)];
export const exported = x => `media/thumb/${x.item.id}?v=${encodeURIComponent(x.item.slug + x.length + x.state)}`;
// One frame of it, `t` seconds into stretch `i`, onto a canvas as large as it is.
export function paintFace(cv, pic, x, i, t) {
  const g = cv.getContext("2d"), it = x.item, c = x.cuts[i], len = c.end - c.start;
  if (isUp(it)) paintUp(g, pic, cv.width, cv.height, it.vertical, shownIn(it, i), Math.max(0, Math.min(1, t / len)), len / c.speed, it.vertical.x ?? 0.5);
  else { g.filter = "none"; g.drawImage(pic, 0, 0, cv.width, cv.height); }
}
export const sizeOf = x => (isUp(x.item) ? [216, 384] : [384, 216]);
// Draws those that have none yet, one after the other: what ends it.
export function drawFaces(items, src) {
  const todo = items.filter(x => !x.thumb && x.cuts.length && !pics[key(x)]); if (ui.pic !== "ok" || !src || !todo.length) return;
  const v = document.createElement("video"), c = document.createElement("canvas"); let i = 0, off = false;
  const next = () => { if (off || i >= todo.length) return v.removeAttribute("src"); const r = todo[i].cuts[0]; v.currentTime = (r.start + r.end) / 2; };
  v.muted = true; v.preload = "auto"; v.onloadeddata = next; v.src = src;
  v.onseeked = () => {
    if (off) return;
    const x = todo[i], r = x.cuts[0]; [c.width, c.height] = sizeOf(x);
    c.getContext("2d").filter = "none"; paintFace(c, v, x, 0, (r.end - r.start) / 2);
    const tint = colours(x.item.grade);
    if (tint) { const g = c.getContext("2d"); g.filter = tint; g.drawImage(c, 0, 0); }
    pics[key(x)] = c.toDataURL("image/jpeg", 0.85); i++; next();
  };
  return () => { off = true; v.removeAttribute("src"); };
}
