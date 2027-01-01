import test from "node:test";
import assert from "node:assert/strict";
import { shifter } from "./pitch.js";

test("a tone is heard as many times higher as asked", () => {
  for (const ratio of [0.5, 1.5, 2]) {
    const way = shifter(48000); let turns = 0, last = 0;
    for (let i = 0; i < 48000 * 2; i++) { const y = way(Math.sin((2 * Math.PI * 440 * i) / 48000), ratio); if (i > 48000) { if (last < 0 && y >= 0) turns++; } last = y; }
    assert.ok(Math.abs(turns - 440 * ratio) < 440 * ratio * 0.04, `${ratio}: ${turns}`);
  }
});
