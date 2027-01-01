import test from "node:test";
import assert from "node:assert/strict";
import { shown } from "./found.js";

const file = (name, more) => ({ key: "imports/" + name, name, at: 1, len: 2, stars: 0, colour: "", folder: "", note: "", pieces: [], ...more });
test("files are found, put in order, and their pieces stand under them", () => {
  const all = [file("b10.mp4", { len: 9, at: 5 }), file("b9.mp4", { stars: 4, pieces: [{ id: "p1", words: "A wave", from: 1, to: 2 }] }), file("a.wav", { folder: "Sounds", note: "rain" })];
  const names = want => shown(all, want).map(f => f.words ?? f.name);
  assert.deepEqual(names({}), ["a.wav", "b9.mp4", "A wave", "b10.mp4"]);
  assert.deepEqual(names({ words: "wave" }), ["b9.mp4", "A wave"]); assert.deepEqual(names({ words: "rain" }), ["a.wav"]);
  assert.deepEqual(names({ by: "length" })[0], "b10.mp4"); assert.deepEqual(names({ stars: 3 }), ["b9.mp4", "A wave"]); assert.deepEqual(names({ folder: "Sounds" }), ["a.wav"]);
  const used = new Map([["imports/b10.mp4", 2]]); assert.deepEqual(names({ unused: true, used }), ["a.wav", "b9.mp4", "A wave"]); assert.equal(names({ by: "use", used })[0], "b10.mp4");
});
