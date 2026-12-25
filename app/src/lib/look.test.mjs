import test from "node:test";
import assert from "node:assert/strict";
import { parts } from "./look.js";

test("the words looked for are marked, and a long text is cut around them", () => {
  assert.deepEqual(parts("the borrow checker says", "borrow checker"), [["the ", false], ["borrow checker", true], [" says", false]]);
  assert.deepEqual(parts("a (b", "(b"), [["a ", false], ["(b", true]]);
  const long = parts("word ".repeat(100) + "Needle " + "word ".repeat(100), "needle kind:chat");
  assert.ok(long.some(p => p[1] && p[0] === "Needle"));
  assert.ok(long.map(p => p[0]).join("").length < 170);
  assert.deepEqual(parts("उधार की किताब", "किताब").at(-1), ["किताब", true]);
});
