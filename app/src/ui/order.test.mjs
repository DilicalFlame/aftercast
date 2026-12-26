import test from "node:test";
import assert from "node:assert/strict";
import { sorted } from "./order.js";

test("tabs stand as they were put, new ones beside their neighbour", () => {
  const tabs = "abcd".split("").map(id => ({ id })), ids = kept => sorted(tabs, kept).map(t => t.id).join("");
  assert.equal(ids([]), "abcd");
  assert.equal(ids(["d", "a", "b", "c"]), "dabc");
  assert.equal(ids(["c", "gone", "a", "d"]), "cabd");
});
