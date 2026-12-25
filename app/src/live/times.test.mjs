import test from "node:test";
import assert from "node:assert/strict";
import { recorded, when, plan, written } from "./times.js";
const T = s => new Date(Date.UTC(2026, 0, 1) + s * 1000).toISOString();
test("a moment in the recording leaves the pauses out", () => {
  const files = [{ start: T(0), stop: T(100), pauses: [{ from: T(20), to: T(50) }] }, { start: T(200) }];
  assert.equal(recorded(files, T(10)), 10);
  assert.equal(recorded(files, T(30)), 20); // while paused: where it stopped
  assert.equal(recorded(files, T(60)), 30);
  assert.equal(when(files[0], 30), T(60));
  assert.equal(when(files[0], 10), T(10));
  assert.equal(recorded(files, T(210)), 80);
  assert.equal(recorded(files, T(150)), null);
  assert.equal(recorded([], T(1)), null);
});
test("a plan is read and written", () => {
  const text = "# mine\n1. Intro (2 min)\n- Why a parser\n";
  assert.deepEqual(plan(text), [{ title: "Intro", min: 2 }, { title: "Why a parser", min: 0 }]);
  assert.equal(written(plan(text)), "Intro (2 min)\nWhy a parser\n");
});
