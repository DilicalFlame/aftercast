import test from "node:test";
import assert from "node:assert/strict";
import { CURVES, curve } from "./curves.js";

test("two sounds cross without a dip, and every shape begins at nothing and ends at all", () => {
  for (let x = 0; x <= 1; x += 0.05) assert.ok(Math.abs(curve("even", x) ** 2 + curve("even", 1 - x) ** 2 - 1) < 1e-9);
  for (const k of Object.keys(CURVES).filter(k => k !== "none")) { assert.ok(Math.abs(curve(k, 0)) < 1e-9); assert.ok(Math.abs(curve(k, 1) - 1) < 1e-9); }
});
