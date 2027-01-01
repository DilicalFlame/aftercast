import test from "node:test";
import assert from "node:assert/strict";
import { filled, fills, firstLayers, placed, whole } from "./frame.js";

const SIZE = [1920, 1080];

test("the first layers fill the frame, and go on filling it with one more", () => {
  const two = firstLayers(16 / 9);
  assert.ok(fills(two));
  const three = filled([...two, { name: "part", from: { x: 0.3, y: 0.3, w: 0.4, h: 0.4 }, to: { x: 0.1, y: 0.35, w: 0.8, h: 0.3 } }], SIZE);
  assert.ok(fills(three));
  assert.deepEqual(three.map(l => l.name), ["screen", "camera", "part"]);
});

test("a place takes the shape of its cut and stays in the frame", () => {
  const l = placed({ from: { x: 0, y: 0, w: 0.5, h: 0.5 }, to: { x: 0, y: 0.8, w: 1, h: 0.2 } }, SIZE);
  assert.ok(l.to.y + l.to.h <= 1.001);
  assert.ok(Math.abs((l.to.w * 1080) / (l.to.h * 1920) - 16 / 9) < 0.02);
});

test("whole: the one layer that is all of the frame", () => {
  assert.ok(whole({ to: { x: 0, y: 0, w: 1, h: 1 } }));
  assert.ok(!whole({ to: { x: 0, y: 0, w: 1, h: 0.65 } }));
});
