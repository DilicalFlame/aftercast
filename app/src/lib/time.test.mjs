import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { clock, count, day, cap, readTime, timecode } from "./time.js";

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

// The core reads and writes the same table (`ac-core/src/time.rs`).
test("frames are written and read as in the table", () => {
  const exact = fps => (Number.isInteger(fps) ? fps : (Math.round(fps) * 1000) / 1001);
  for (const { fps, frame, says } of JSON.parse(readFileSync(new URL("../../../fixtures/times.json", import.meta.url))).times) {
    assert.equal(timecode(frame / exact(fps), fps), says);
    assert.equal(Math.round(readTime(says, fps) * exact(fps)), frame, says);
  }
  for (const fps of [23.976, 25, 29.97, 60]) for (let n = 0; n < 7200 * exact(fps); n += 7) if (Math.round(readTime(timecode(n / exact(fps), fps), fps) * exact(fps)) !== n) assert.fail(`${n} at ${fps}`);
  const read = t => readTime(t, 30, 10);
  assert.deepEqual(["1:02.5", "1:00:00", "+12", "-1:00"].map(read), [62.5, 3600, 10.4, 0]);
  for (const bad of ["", "ten", "1:2:3:4:5", "0:0:0:30", "1:-2"]) assert.equal(read(bad), null, bad);
});
