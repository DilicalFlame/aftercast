import assert from "node:assert/strict";
import { test } from "node:test";
import { sum } from "./sum.js";

test("twelve sums", () => {
  for (const [text, was, is] of [["12", 0, 12], ["1920/2", 0, 960], ["+10", 5, 15], ["50%", 80, 40], ["1:04.5", 0, 64.5], ["1:00:02", 0, 3602], ["-3", 9, -3], ["*2", 4, 8], ["/4", 10, 2.5], ["2+3*4", 0, 14], ["(2+3)*4 - 1", 0, 19], ["2,5", 0, 2.5]])
    assert.equal(sum(text, was), is, text);
  assert.equal(sum("50%", 80, { percent: true }), 50);
});
test("five that are none", () => { for (const text of ["", "ten", "4/0", "3 4", "(2+1"]) assert.equal(sum(text, 1), null, text); });
