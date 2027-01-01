// Values between points: the same table the core's test reads.
import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { put, thin, value, withLine } from "./keys.js";

test("a value goes through its points as in the export", () => {
  for (const { points, at } of JSON.parse(readFileSync(new URL("./keys.cases.json", import.meta.url)))) for (const [t, v] of at) assert.ok(Math.abs(value(points, t) - v) < 1e-6, `${t}: ${value(points, t)}, ${v}`);
  assert.equal(value([], 1), undefined);
});
test("a point is put, or the one there is changed", () => {
  const p = put(put([], 2, -6), 1, 0); assert.deepEqual(p, [[1, 0], [2, -6]]);
  assert.deepEqual(put(p, 2.02, -9), [[1, 0], [2, -9]]); assert.deepEqual(p[1], [2, -6]);
  assert.equal(withLine({ gain: p }, "gain", []), undefined);
});
test("few points say what many did", () => {
  const all = Array.from({ length: 200 }, (_, i) => [i / 60, i < 60 ? 0 : i < 120 ? -(i - 60) / 5 : -12]), few = thin(all, 0.2);
  assert.ok(few.length <= 4); for (const [t, v] of all) assert.ok(Math.abs(value(few, t) - v) <= 0.2);
});
