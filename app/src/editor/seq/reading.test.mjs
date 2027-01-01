import test from "node:test";
import assert from "node:assert/strict";
import { shape, unturned, wrapped } from "./reading.js";

test("what is cut off a turned picture is the same part of it as it was filmed", () => {
  // A corner of the turned picture, and where that was before: turned to the right, its top left is what was at the bottom left.
  const near = (a, b) => a.forEach((v, i) => assert.ok(Math.abs(v - b[i]) < 1e-9, `${a} ${b}`));
  near(unturned([0, 0, 0.2, 0.1], 90), [0, 0.8, 0.1, 0.2]);
  near(unturned([0, 0, 0.2, 0.1], 180), [0.8, 0.9, 0.2, 0.1]);
  near(unturned([0, 0, 0.2, 0.1], 270), [0.9, 0, 0.1, 0.2]);
  const box = [0.1, 0.2, 0.3, 0.4]; near(unturned(unturned(box, 90), 270), box); near(unturned(box, 0), box);
  assert.equal(wrapped({ read: { turn: 0 } }), ""); assert.match(wrapped({ read: { turn: 90 } }), /100cqh/);
  assert.equal(shape({ w: 640, h: 360, read: { turn: 90 } }), "aspect-ratio:360 / 640;");
});
