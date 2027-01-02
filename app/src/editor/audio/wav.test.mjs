import test from "node:test";
import assert from "node:assert/strict";
import { late, wav } from "./wav.js";

const RATE = 48000, TIMES = [0.5, 1, 1.5, 2, 2.5];
test("how late the microphone is, is found in its clicks", () => {
  const x = new Float32Array(RATE * 3.5).map(() => (Math.random() - 0.5) * 0.004);
  for (const t of TIMES) for (let i = 0; i < 200; i++) x[Math.round((t + 0.137) * RATE) + i] += 0.2 * Math.sin(i) * Math.exp(-i / 60);
  assert.ok(Math.abs(late(x, RATE, TIMES) - 0.137) < 0.002, String(late(x, RATE, TIMES)));
  assert.equal(late(new Float32Array(RATE * 3), RATE, TIMES), null);
});
test("a file holds the seconds that were asked for", async () => {
  const b = new DataView(await wav([new Float32Array(1000).fill(0.5), new Float32Array(1000).fill(-0.5)], 1000, 0.9, 1.5).arrayBuffer());
  assert.equal(b.byteLength, 44 + 600 * 2); assert.equal(b.getInt16(44 + 99 * 2, true), 16384); assert.equal(b.getInt16(44 + 100 * 2, true), -16383);
});
