// Moves kept as few points that sound the same.
import test from "node:test";
import assert from "node:assert/strict";
import { begin, end, hand, inHand, letGo, step, write } from "./record.js";
import { value } from "../seq/keys.js";

// A hand that goes down and up over three seconds, sixty times a second.
const at = t => -6 - 6 * Math.cos((t - 10) * 2.1);
function move(way) {
  begin(way, 8); for (let i = 0; i <= 420; i++) { const t = 8 + i / 60; if (t >= 10 && t <= 13) hand("a3", "gain", at(t), () => 0); if (t > 13) letGo("a3", "gain"); step(t); }
  const [x] = end(); return write([], 0, x.parts, 0.4, x.goesBack);
}
test("one move of three seconds is few points and sounds the same", () => {
  const line = move("held"); assert.ok(line.length < 15, String(line.length));
  for (let t = 10; t <= 13; t += 0.05) assert.ok(Math.abs(value(line, t) - at(t)) < 0.5, `${t}`);
  assert.equal(value(line, 9.9), 0); assert.equal(value(line, 14), 0); // as it was, before and after
});
test("from then on it stays, over all before it was there from the start", () => {
  const on = move("on"); assert.ok(Math.abs(value(on, 15) - at(13)) < 0.3 && Math.abs(value(on, 30) - at(13)) < 0.3 && value(on, 9) === 0);
  const line = write([[8.5, -20], [9.5, -20], [40, -3]], 0, (begin("over", 8), step(8), hand("a", "gain", -1, () => 0), step(10), step(12), end()[0].parts), 0.25, false);
  assert.equal(value(line, 9), 0); assert.equal(value(line, 11), -1); assert.equal(value(line, 41), -3);
});
test("what nobody holds follows its line", () => { begin("held", 0); hand("v", "pan", 0.5, () => 0); assert.equal(inHand("v", "pan"), 0.5); letGo("v", "pan"); assert.equal(inHand("v", "pan"), undefined); end(); });
