import test from "node:test";
import assert from "node:assert/strict";
import { clock, count, day, cap } from "./time.js";

test("lengths, days and counts read as the app writes them", () => {
  assert.equal(clock(567), "9:27");
  assert.equal(clock(5050), "1:24:10");
  assert.equal(clock(3599.6), "1:00:00");
  const now = new Date(2026, 11, 26, 1);
  assert.equal(day(new Date(2026, 11, 26, 0, 5), now), "today");
  assert.equal(day(new Date(2026, 11, 25, 23, 50), now), "yesterday");
  assert.equal(day(new Date(2026, 11, 22), now), "Tuesday");
  assert.equal(day(new Date(2026, 11, 9), now), "9 December");
  assert.equal(day(new Date(2025, 11, 9), now), "9 December 2025");
  assert.equal(cap(count(4, "thing") + " to check"), "Four things to check");
  assert.equal(count(1, "short"), "one short");
  assert.equal(count(12, "short"), "12 shorts");
});
