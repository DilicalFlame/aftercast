import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { KINDS, latest, read, tabOf } from "./places.js";

test("a place opens in its tab", () => {
  assert.deepEqual(read("editor/ep2/spelling?t=8.5"), { kind: "editor", rest: ["ep2", "spelling"], q: { t: "8.5" } });
  assert.equal(tabOf("editor/ep2/spelling?t=8"), "editor/ep2");
  assert.equal(tabOf("editor/ep2/words?t=8&film=003"), "editor/ep2?film=003");
  assert.equal(tabOf("settings/obs"), "settings");
  assert.equal(tabOf("new"), "home");
});
test("what was opened last comes first", () => {
  const of = opened => latest(["a", "b", "c", "d"].map(place => ({ place })), opened).map(i => i.place).join("");
  assert.equal(of([]), "abcd");
  assert.equal(of(["c", "gone", "b"]), "cbad");
});
test("every place of links.rs is known here", () => {
  const rust = readFileSync(new URL("../../../crates/aftercast/src/links.rs", import.meta.url), "utf8");
  const table = rust.slice(rust.indexOf("PLACES: ["), rust.indexOf("];"));
  const kinds = [...table.matchAll(/^    \(?\s*"([a-z]+)[/"]/gm)].map(m => m[1]);
  assert.equal(kinds.length, 17);
  for (const kind of kinds) assert.ok(KINDS[kind], kind);
});
