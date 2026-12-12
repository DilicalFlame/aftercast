// node src/tilt.test.mjs
import assert from "node:assert";
import { warp, corners } from "./tilt.js";

const src = { width: 40, height: 20, data: new Uint8ClampedArray(40 * 20 * 4).fill(255) };
const flat = warp(src, 0, 0);
assert.deepEqual([flat.width, flat.height, flat.data[3], flat.data.at(-1)], [40, 20, 255, 255]);
// Turned about the upright axis, the right side goes away: shorter than the left.
const [tl, tr, br, bl] = corners(400, 200, 0, 30).at;
assert.ok(br[1] - tr[1] < bl[1] - tl[1] && tr[0] < 200);
// About the level axis, the top goes away.
const c = corners(400, 200, 30, 0).at;
assert.ok(c[1][0] - c[0][0] < c[2][0] - c[3][0]);
console.log("ok");
