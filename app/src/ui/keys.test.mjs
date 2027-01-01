import assert from "node:assert/strict";
import { test } from "node:test";
import { named, pressed } from "./keys.js";

const press = (key, more = {}) => pressed({ key, ...more });
test("a press has the name the table gives it", () => {
  assert.deepEqual(press(" "), ["space"]);
  assert.deepEqual(press("X", { shiftKey: true }), ["shift+x", "x"]);
  assert.deepEqual(press("Z", { shiftKey: true, ctrlKey: true }), ["ctrl+shift+z", "ctrl+z"]);
  assert.deepEqual(press("+", { shiftKey: true }), ["+"]);
  assert.deepEqual(press("ArrowLeft", { shiftKey: true }), ["shift+arrowleft"]);
  assert.deepEqual(press("म", { code: "KeyC" }), ["c"]);
  assert.deepEqual(press("Shift", { shiftKey: true }), []);
});
test("and reads in words", () => {
  assert.equal(named("ctrl+shift+z"), "Ctrl Shift Z");
  assert.equal(named("ctrl++"), "Ctrl +");
  assert.equal(named("arrowleft"), "Left");
});
