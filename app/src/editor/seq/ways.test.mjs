import test from "node:test";
import assert from "node:assert/strict";
import { drawn, said, trans, veil, wayIn } from "./ways.js";

test("a way in is read with its fields, and written as short as it can be", () => {
  assert.equal(trans("cut"), null); assert.equal(trans("nonsense"), null);
  const w = trans("wipe-left 0.6 at=middle soft=0.25 ease=out sound=imports/a%20b.wav");
  assert.deepEqual([w.kind, w.dir, w.d, w.ahead, w.soft, w.ease, w.sound], ["wipe", "left", 0.6, 0.5, 0.25, "out", "imports/a b.wav"]);
  assert.equal(said(w), "wipe-left 0.6 at=middle soft=0.25 ease=out sound=imports/a%20b.wav");
  for (const old of ["push-up 0.3", "dissolve", "dip 1.5", "zoom"]) assert.equal(said(trans(old)), old);
  assert.equal(said({ ...w, kind: "push", name: "push-left", sound: "" }), "push-left at=middle ease=out"); // a push has no soft edge
});
test("half way through, each stands where the export has it", () => {
  assert.equal(drawn(trans("push-left"), 0.5, true).tx, "translate(50%, 0%)"); assert.equal(drawn(trans("push-left ease=in"), 0.5, false).tx, "translate(-25%, 0%)");
  assert.match(drawn(trans("wipe-up soft=0.5"), 0.5, true).mask, /to top, #000 25%, #0000 75%/);
  assert.deepEqual([drawn(trans("dip colour=#f00"), 0.49, true).op, drawn(trans("dip colour=#f00"), 0.51, true).op], [0, 1]);
  assert.equal(veil(trans("dip colour=#f00"), 0.5).a, 1); assert.ok(Math.abs(veil(trans("dip"), 0.5).a - 0.658) < 0.01);
});
test("one that sits in the middle begins before the cut", () => {
  const row = [{ c: {}, a: 0, b: 4 }, { c: { into: "dissolve 1 at=middle" }, a: 4, b: 8 }, { c: { into: "push-left 3" }, a: 9, b: 10 }];
  const [x, y] = [wayIn(row, 1), wayIn(row, 2)];
  assert.deepEqual([x.from, x.d, x.prev], [3.5, 1, row[0]]); assert.deepEqual([y.from, y.d, y.prev], [9, 0.9, null]);
});
