// The line of what goes down when you speak: the core's own test has the same numbers.
import test from "node:test";
import assert from "node:assert/strict";
import { duckLine, spoken } from "./duck.js";
import { value } from "../seq/keys.js";

test("it is down before the first word and up after a pause", () => {
  const l = duckLine([[3, 3.4], [3.9, 5], [8, 9]]), at = t => value(l, t);
  assert.deepEqual([at(2), at(2.75), at(3), at(3.65), at(5), at(5.8), at(7.75)], [0, -6, -6, -6, -6, 0, -6]);
  assert.deepEqual(duckLine([]), []);
});
test("only words that are heard count, where the video has them", () => {
  const P = { muted: [[20, 21]], plan: [{ start: 0, end: 10, speed: 1 }, { start: 15, end: 30, speed: 1 }], chunks: [{ noise: false, s: 1, e: 2, w: [] }, { noise: false, s: 11, e: 17, w: [["a", 11, 12], ["b", 16, 17]] }, { noise: false, s: 20, e: 21, w: [] }, { noise: true, s: 25, e: 26, w: [] }] };
  assert.deepEqual(spoken(P), [[1, 2], [11, 12]]);
});
