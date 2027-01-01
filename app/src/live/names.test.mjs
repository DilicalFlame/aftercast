import assert from "node:assert/strict";
import test from "node:test";
import { fileName, screenName } from "./names.js";

test("a picture's file has a name Windows takes", () => {
  assert.equal(fileName('A/B: "C"?', new Date(2027, 0, 2, 3, 4, 5)), "A B C 2027-01-02 03.04.05.png");
  assert.match(fileName("//"), /^Picture /);
});
test("a screen has its own name, or its number", () => {
  assert.equal(screenName({ name: "BenQ GW2790Q(1)" }, 1), "BenQ GW2790Q");
  assert.equal(screenName({ name: "\\\\.\\DISPLAY1(0)" }, 0), "Screen 1");
});
