import assert from "node:assert/strict";
import { test } from "node:test";
import { byLine, changed, isStrong, moved, strongWith } from "./rules.js";

test("a line has the quickest of its captions", () => {
  const lines = [{ n: 1, s: 0 }, { n: 2, s: 10 }, { n: 3, s: 20 }];
  const got = byLine(lines, [{ at: 0.1, level: 1 }, { at: 4, level: 2 }, { at: 12, level: 0 }, { at: 20, level: 1 }]);
  assert.deepEqual([...got].map(([n, c]) => [n, c.level]), [[1, 2], [3, 1]]);
});

test("a caption is changed when its words or its time are others than the line's", () => {
  const c = { start: 1, end: 3, line: [1, 3] };
  assert.equal(changed(c), false);
  assert.equal(changed({ ...c, end: 3.4 }), true);
  assert.equal(changed({ ...c, text: "Mine" }), true);
  assert.equal(changed({ start: 1, end: 2, line: [1, 1.3] }), false, "a short one stays a second");
});

test("the word said moves as the export has it", () => {
  assert.equal(moved("bounce", 0.07, null, 1), "transform:scale(1.260)");
  assert.equal(moved("bounce", 2, null, 1), "transform:scale(1.080)");
  assert.equal(moved("bounce", 2, 0.1, 1), "");
  assert.equal(moved("slide", 0.06, null, 1), "--on:0.500");
  assert.equal(moved("slide", 1, 0.06, 1), "--on:0.500");
  assert.equal(moved("sweep", 0.5, null, 1), "--on:0.500");
});

test("a word is strong whatever stands around it", () => {
  assert.ok(isStrong(["rust"], "Rust,"));
  assert.deepEqual(strongWith(["rust"], "Rust!"), []);
  assert.deepEqual(strongWith([], "\u201cGo\u201d"), ["go"]);
});
