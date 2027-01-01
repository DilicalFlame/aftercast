import assert from "node:assert";
import { readFileSync, readdirSync } from "node:fs";
import { test } from "node:test";
import { PAGES, find, finer, rows } from "./pages.js";

// The keys of the list the terminal has, which the engine sends.
const dir = new URL("../../../crates/aftercast/src/settings/", import.meta.url);
const text = readdirSync(dir).map(f => readFileSync(new URL(f, dir), "utf8")).join("\n");
const set = Object.fromEntries([...text.matchAll(/"([a-z]+(?:\.[a-z_0-9]+)+)"/g)].filter(m => !m[1].endsWith(".en")).map(m => [m[1], { label: m[1] }]));

test("every setting on a page exists, and every setting is on one page", () => {
  for (const r of PAGES.flatMap(rows)) assert.ok(set[r[0]], r[0]);
  const all = new Set([...PAGES.flatMap(rows).map(r => r[0]), ...PAGES.flatMap(p => finer(p, set).map(r => r[0]))]);
  assert.deepEqual(Object.keys(set).filter(k => !all.has(k)), []);
});
test("a link finds its setting, on whichever page it is", () => {
  assert.equal(find("obs", "privacy_cut", set)[1], "obs.privacy_cut");
  assert.deepEqual([find("obs", "main", set)[0].id, find("nowhere", null, set)[0].id], ["streaming", "look"]);
});
