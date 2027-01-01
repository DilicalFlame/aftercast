import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { rank } from "./rank.js";

// The real table, read just well enough.
const text = readFileSync(new URL("../../../crates/ac-core/defaults/actions.toml", import.meta.url), "utf8");
const actions = text.split("[[action]]").slice(1).map(t => Object.fromEntries([...t.matchAll(/^(\w+) = "(.*)"$/gm)].map(m => [m[1], m[2]])));
test("words find the action that is meant", () => {
  for (const [q, id] of [["cut in two", "clip-split"], ["export", "export"], ["slip", "slip-back"], ["undo", "undo"], ["zoom fit", "see-all"], ["razor", "clip-split"], ["full screen", "fill-screen"]])
    assert.equal(rank(actions, q)[0]?.id, id, q);
  assert.deepEqual(rank(actions, "qqq"), []);
});
