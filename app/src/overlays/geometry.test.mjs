import assert from "node:assert/strict";
import test from "node:test";
import { align, crop, flip, frameBox, itemBox, resize, spread, toFrame, toItem } from "./geometry.js";

const near = (a, b, by = 0.6) => { for (const k of Object.keys(b)) assert.ok(Math.abs(a[k] - b[k]) < by, `${k}: ${a[k]} is not ${b[k]}`); };
const frame = { x: 350, y: 756, width: 1220, height: 280, size: 150, rotate: 20 };
const camera = { x: 1300, y: 700, scale_x: -0.3, scale_y: 0.3, rotation: 30, alignment: 5, bounds: false, source_w: 1920, source_h: 1080, crop: [100, 0, 40, 20], width: -576, height: 324 };
const corner = (b, x, y) => { const c = Math.cos(b.r * Math.PI / 180), s = Math.sin(b.r * Math.PI / 180), dx = x * b.w / 2, dy = y * b.h / 2; return { x: b.cx + dx * c - dy * s, y: b.cy + dx * s + dy * c }; };

test("a layer read and put back is where it was", () => {
  const same = toFrame(frame, frameBox(frame));
  assert.deepEqual({ ...frame }, { x: same.x, y: same.y, width: same.width, height: same.height, size: same.size, rotate: same.rotate });
  near(toItem(camera, itemBox(camera, 2 / 3), 2 / 3), { x: 1300, y: 700, scale_x: -0.3, scale_y: 0.3, rotation: 30 }, 0.11);
});
test("the corner across from a pulled one stays", () => {
  for (const b of [frameBox(frame), itemBox(camera)]) for (const even of [true, false]) near(corner(resize(b, 1, 1, 70, 20, even), -1, -1), corner(b, -1, -1));
});
test("mirroring and cutting leave the rest where it is", () => {
  near(itemBox({ ...camera, ...flip(camera, true) }), itemBox(camera));
  const cut = { ...camera, ...crop(camera, -1, 0, 60, 0) };
  assert.ok(cut.crop[1] > 0 && cut.crop[0] === 100); // mirrored: what is left is its right
  near(corner(itemBox(cut), 1, 1), corner(itemBox(camera), 1, 1));
});
test("several are lined up and spread evenly", () => {
  const b = (cx, w) => ({ cx, cy: 10, w, h: 10, r: 0 });
  assert.deepEqual(align([b(100, 40), b(300, 80)], "left").map(x => x.cx), [100, 120]);
  assert.deepEqual(align([b(100, 40)], "right")[0].cx, 1900);
  assert.deepEqual(spread([b(0, 20), b(30, 20), b(100, 20)], true).map(x => x.cx), [0, 50, 100]);
});
